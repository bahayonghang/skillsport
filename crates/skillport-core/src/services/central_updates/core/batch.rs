use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

use tracing::Instrument;

#[cfg(test)]
use crate::db;
use crate::db::repos::fs_db_operations_repo;
use crate::db::{DbPool, Skill, SkillUpdateState};
use crate::services::central_operation::OperationPhase;
#[cfg(test)]
use crate::services::central_operation::MANIFEST_VERSION;

use super::state_from_remote;
use crate::services::central_updates::error::CentralUpdatesError;
use crate::services::central_updates::fs::{
    CentralFs, CentralSkillWrite, CopyRefreshRequest, OperationUpdateStage,
    StageBatchProgressEvent, StageWriteProgress, StageWriteProgressReporter,
};
use crate::services::central_updates::types::{
    CentralUpdateFailurePhase, CentralUpdateItemError, RemoteSkillContent,
};

mod finalize;
mod persist;
mod recovery;
mod retry;

use finalize::{
    copy_refresh_requests, insert_update_operation, persist_update_manifest, record_update_error,
    refresh_and_finalize_copies,
};
#[cfg(test)]
use persist::central_skill_persistence_paths;
use persist::persist_updated_skill_in_transaction;

use recovery::recover_selected_pending_update_operations;
pub(crate) use recovery::{recover_pending_update_operation, recover_pending_update_operations};
pub(in crate::services::central_updates) use retry::recover_retry_update;

#[derive(Debug, Clone)]
pub(crate) struct SkillUpdatePlan {
    pub(crate) skill: Skill,
    pub(crate) remote: RemoteSkillContent,
    pub(crate) refresh_copies: bool,
    /// First GitHub-backed content upserts must observe `had_target=false`.
    /// Regular Central updates always keep this false.
    pub(crate) first_upsert: bool,
}

#[derive(Debug)]
pub(crate) struct SkillUpdateBatchOutcome {
    pub(crate) skill_id: String,
    pub(crate) result: Result<SkillUpdateState, CentralUpdateItemError>,
}

#[derive(Debug, Clone)]
pub(crate) enum BatchUpdateProgressEvent {
    Preparing {
        skill_id: String,
        index: usize,
        total: usize,
    },
    StagingLocal {
        skill_id: String,
        index: usize,
        total: usize,
    },
    StagingLocalFiles {
        completed_files: usize,
        total_files: usize,
    },
    StagingRemoteChunk {
        batch_index: usize,
        batch_total: usize,
    },
    Committing {
        skill_id: String,
        index: usize,
        total: usize,
    },
    RefreshingCopies {
        batch_index: Option<usize>,
        batch_total: Option<usize>,
        total_copies: usize,
    },
}

pub(crate) type BatchUpdateProgressObserver<'a> =
    &'a (dyn Fn(BatchUpdateProgressEvent) + Send + Sync);

pub(crate) async fn update_skills_batch(
    pool: &DbPool,
    fs: &CentralFs,
    plans: Vec<SkillUpdatePlan>,
    cancel: Option<&AtomicBool>,
) -> Vec<SkillUpdateBatchOutcome> {
    update_skills_batch_with_observer(pool, fs, plans, cancel, None, None).await
}

pub(super) async fn update_skills_batch_with_progress(
    pool: &DbPool,
    fs: &CentralFs,
    plans: Vec<SkillUpdatePlan>,
    cancel: Option<&AtomicBool>,
    progress: Option<StageWriteProgressReporter>,
) -> Vec<SkillUpdateBatchOutcome> {
    update_skills_batch_with_observer(pool, fs, plans, cancel, progress, None).await
}

pub(crate) async fn update_skills_batch_with_observer(
    pool: &DbPool,
    fs: &CentralFs,
    plans: Vec<SkillUpdatePlan>,
    cancel: Option<&AtomicBool>,
    progress: Option<StageWriteProgressReporter>,
    observer: Option<BatchUpdateProgressObserver<'_>>,
) -> Vec<SkillUpdateBatchOutcome> {
    let guard = match crate::services::central_mutation::acquire_target_mutation_guard_by_id(
        fs.target_id(),
        fs.target_kind_value(),
        "update Central skills",
        crate::services::central_mutation::DEFAULT_CENTRAL_MUTATION_TIMEOUT,
    )
    .await
    {
        Ok(guard) => guard,
        Err(error) => {
            let error = CentralUpdateItemError::new(
                CentralUpdateFailurePhase::MutationLock,
                CentralUpdatesError::CentralMutation(error.to_string()),
            );
            return plans
                .into_iter()
                .map(|plan| SkillUpdateBatchOutcome {
                    skill_id: plan.skill.id,
                    result: Err(error.clone()),
                })
                .collect();
        }
    };

    write_under_guard(pool, fs, plans, cancel, progress, observer, &guard, None).await
}

/// 定向操作已在同一把锁内按操作 ID 完成恢复；禁止再次按技能 ID 扫描。
#[allow(clippy::too_many_arguments)]
pub(crate) async fn write_under_guard(
    pool: &DbPool,
    fs: &CentralFs,
    plans: Vec<SkillUpdatePlan>,
    cancel: Option<&AtomicBool>,
    progress: Option<StageWriteProgressReporter>,
    observer: Option<BatchUpdateProgressObserver<'_>>,
    _guard: &crate::services::central_mutation::CentralMutationGuard,
    retry: Option<&[crate::services::central_updates::inventory::WriteReference]>,
) -> Vec<SkillUpdateBatchOutcome> {
    let mut results = std::iter::repeat_with(|| None)
        .take(plans.len())
        .collect::<Vec<Option<Result<SkillUpdateState, CentralUpdateItemError>>>>();
    let skill_ids = plans
        .iter()
        .map(|plan| plan.skill.id.clone())
        .collect::<Vec<_>>();
    let mut selected_skill_ids = Vec::with_capacity(skill_ids.len());
    let mut seen_plan_ids = HashSet::new();
    for (index, skill_id) in skill_ids.iter().enumerate() {
        if seen_plan_ids.insert(skill_id.clone()) {
            selected_skill_ids.push(skill_id.clone());
        } else {
            results[index] = Some(Err(CentralUpdateItemError::new(
                CentralUpdateFailurePhase::Prepare,
                CentralUpdatesError::Batch(
                    "Central update request contains a duplicate skill.".to_string(),
                ),
            )));
        }
    }
    let recovery_failures = if retry.is_some() {
        HashMap::new()
    } else {
        match recover_selected_pending_update_operations(pool, fs, &selected_skill_ids).await {
            Ok(failures) => failures,
            Err(error) => {
                let error = CentralUpdateItemError::new(CentralUpdateFailurePhase::Recovery, error);
                return skill_ids
                    .into_iter()
                    .zip(results)
                    .map(|(skill_id, result)| SkillUpdateBatchOutcome {
                        skill_id,
                        result: result.unwrap_or_else(|| Err(error.clone())),
                    })
                    .collect();
            }
        }
    };
    for (index, skill_id) in skill_ids.iter().enumerate() {
        if results[index].is_none() {
            if let Some(error) = recovery_failures.get(skill_id) {
                results[index] = Some(Err(error.clone()));
            }
        }
    }

    let persist_span = tracing::info_span!(
        "central_update_phase",
        phase = "db_persist",
        skills = plans.len()
    );
    let batch_id = uuid::Uuid::new_v4().to_string();
    let total_plans = plans.len();
    let mut prepared = Vec::with_capacity(total_plans);
    let mut operation_ids = vec![None; total_plans];
    async {
        for (index, plan) in plans.into_iter().enumerate() {
            if results[index].is_some() {
                continue;
            }
            if cancel.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
                results[index] = Some(Err(CentralUpdateItemError::new(
                    CentralUpdateFailurePhase::DecisionApply,
                    CentralUpdatesError::BatchCancelled,
                )));
                continue;
            }
            if let Some(observer) = observer {
                observer(BatchUpdateProgressEvent::Preparing {
                    skill_id: plan.skill.id.clone(),
                    index: index + 1,
                    total: total_plans,
                });
            }
            match prepare_update(
                pool,
                fs,
                plan,
                &batch_id,
                index,
                retry.map(|refs| &refs[index]),
            )
            .await
            {
                Ok(update) => prepared.push(update),
                Err(error) => {
                    results[index] = Some(Err(CentralUpdateItemError::new(
                        CentralUpdateFailurePhase::Prepare,
                        error,
                    )))
                }
            }
        }
    }
    .instrument(persist_span)
    .await;

    let stage_inputs: Vec<OperationUpdateStage> = prepared
        .iter_mut()
        .map(|update| OperationUpdateStage {
            manifest: update.manifest.clone(),
            write: CentralSkillWrite {
                skill_id: update.write.skill_id.clone(),
                target_dir: update.write.target_dir.clone(),
                files: std::mem::take(&mut update.write.files),
            },
        })
        .collect();
    let total_stage_files: usize = stage_inputs
        .iter()
        .map(|stage| stage.write.files.len())
        .sum();
    let stage_chunk_observer = |event: StageBatchProgressEvent| {
        if let Some(observer) = observer {
            match event {
                StageBatchProgressEvent::LocalSkill {
                    skill_id,
                    index,
                    total,
                } => observer(BatchUpdateProgressEvent::StagingLocal {
                    skill_id,
                    index,
                    total,
                }),
                StageBatchProgressEvent::RemoteChunk {
                    batch_index,
                    batch_total,
                } => observer(BatchUpdateProgressEvent::StagingRemoteChunk {
                    batch_index,
                    batch_total,
                }),
            }
        }
    };
    let stage_outcomes = if matches!(fs, CentralFs::Local)
        && progress.is_none()
        && observer.is_some()
        && total_stage_files > 0
    {
        let (local_reporter, mut receiver) = StageWriteProgressReporter::channel();
        let future = fs.stage_operation_updates_with_observers(
            stage_inputs,
            cancel,
            Some(local_reporter),
            Some(&stage_chunk_observer),
        );
        tokio::pin!(future);
        let period = tokio::time::Duration::from_millis(100);
        let mut interval = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut last = StageWriteProgress::default();
        loop {
            tokio::select! {
                outcomes = &mut future => {
                    let current = receiver.borrow_and_update().clone();
                    if current.completed_files > 0 && current != last {
                        if let Some(observer) = observer {
                            observer(BatchUpdateProgressEvent::StagingLocalFiles {
                                completed_files: current.completed_files,
                                total_files: total_stage_files,
                            });
                        }
                    }
                    break outcomes;
                }
                _ = interval.tick() => {
                    let current = receiver.borrow_and_update().clone();
                    if current.completed_files > 0 && current != last {
                        if let Some(observer) = observer {
                            observer(BatchUpdateProgressEvent::StagingLocalFiles {
                                completed_files: current.completed_files,
                                total_files: total_stage_files,
                            });
                        }
                        last = current;
                    }
                }
            }
        }
    } else {
        fs.stage_operation_updates_with_observers(
            stage_inputs,
            cancel,
            progress,
            observer.map(|_| &stage_chunk_observer as &_),
        )
        .await
    };
    let mut stage_results = stage_outcomes
        .into_iter()
        .map(|outcome| (outcome.operation_id, outcome.result))
        .collect::<HashMap<_, _>>();
    let mut copies_pending = Vec::new();
    let commit_total = prepared.len();
    for (commit_idx, update) in prepared.into_iter().enumerate() {
        operation_ids[update.index] = Some(update.operation_id.clone());
        let stage_result = stage_results
            .remove(&update.operation_id)
            .unwrap_or_else(|| {
                Err(CentralUpdatesError::Batch(format!(
                    "Central durable stage returned no outcome for skill '{}'.",
                    update.plan.skill.id
                )))
            });
        if let Err(error) = update
            .verify_retry(pool, fs, OperationPhase::Prepared)
            .await
        {
            results[update.index] = Some(Err(CentralUpdateItemError::new(
                CentralUpdateFailurePhase::Stage,
                error,
            )));
            continue;
        }
        if let Err(error) = stage_result {
            let index = update.index;
            let error =
                settle_failed_stage(pool, fs, &update.operation_id, &update.manifest, error).await;
            results[index] = Some(Err(CentralUpdateItemError::new(
                CentralUpdateFailurePhase::Stage,
                error,
            )));
            continue;
        }
        if let Err(error) = fs_db_operations_repo::transition_fs_db_operation(
            pool,
            &update.operation_id,
            "prepared",
            "fs_staged",
        )
        .await
        {
            results[update.index] = Some(Err(CentralUpdateItemError::new(
                CentralUpdateFailurePhase::Stage,
                error.into(),
            )));
            continue;
        }
        if let Some(observer) = observer {
            observer(BatchUpdateProgressEvent::Committing {
                skill_id: update.plan.skill.id.clone(),
                index: commit_idx + 1,
                total: commit_total,
            });
        }
        match commit_staged_update(pool, fs, update).await {
            Ok(CommittedUpdateResult::Completed { index, state }) => {
                results[index] = Some(Ok(*state));
            }
            Ok(CommittedUpdateResult::CopiesPending(update)) => copies_pending.push(*update),
            Err((index, error)) => results[index] = Some(Err(error)),
        }
    }

    refresh_and_finalize_copies(pool, fs, copies_pending, &mut results, observer).await;

    skill_ids
        .into_iter()
        .zip(results)
        .zip(operation_ids)
        .map(|((skill_id, mut result), id)| {
            if let (Some(Err(error)), Some(id)) = (&mut result, id) {
                error.journal =
                    crate::services::central_updates::inventory::JournalBinding::Bound(id);
            }
            SkillUpdateBatchOutcome {
                skill_id: skill_id.clone(),
                result: result.unwrap_or_else(|| {
                    Err(CentralUpdateItemError::new(
                        CentralUpdateFailurePhase::ResultFinalization,
                        CentralUpdatesError::Batch(format!(
                            "Central update returned no outcome for skill '{skill_id}'."
                        )),
                    ))
                }),
            }
        })
        .collect()
}

struct PreparedUpdate {
    index: usize,
    plan: SkillUpdatePlan,
    write: CentralSkillWrite,
    operation_id: String,
    manifest: crate::services::central_operation::UpdateManifest,
    copy_requests: Vec<CopyRefreshRequest>,
    retry: Option<crate::services::central_updates::inventory::WriteReference>,
}

enum CommittedUpdateResult {
    Completed {
        index: usize,
        state: Box<SkillUpdateState>,
    },
    CopiesPending(Box<PreparedUpdate>),
}

async fn prepare_update(
    pool: &DbPool,
    fs: &CentralFs,
    mut plan: SkillUpdatePlan,
    batch_id: &str,
    index: usize,
    retry: Option<&crate::services::central_updates::inventory::WriteReference>,
) -> Result<PreparedUpdate, CentralUpdatesError> {
    let copy_requests = if plan.refresh_copies {
        copy_refresh_requests(pool, &plan.skill.id, &plan.remote.target_dir).await?
    } else {
        Vec::new()
    };
    let write = CentralSkillWrite {
        skill_id: plan.skill.id.clone(),
        target_dir: plan.remote.target_dir.clone(),
        files: std::mem::take(&mut plan.remote.files),
    };
    let operation_id = uuid::Uuid::new_v4().to_string();
    let manifest = fs
        .build_operation_update_manifest(
            &operation_id,
            &write,
            copy_requests
                .iter()
                .map(|request| request.target.clone())
                .collect(),
        )
        .await?;
    if plan.first_upsert && manifest.had_target {
        return Err(CentralUpdatesError::FirstUpsertTargetExists(
            plan.remote.target_dir.to_string_lossy().into_owned(),
        ));
    }
    if let Some(reference) = retry {
        crate::services::central_updates::inventory::verify_retry_write(
            pool, fs, reference, &manifest,
        )
        .await?;
    }
    #[cfg(test)]
    if crate::services::central_updates::write_fault::current()
        == Some(crate::services::central_updates::write_fault::Fault::BeforeJournal)
    {
        return Err(CentralUpdatesError::io(
            "prepare",
            std::io::ErrorKind::PermissionDenied.into(),
        ));
    }
    insert_update_operation(pool, fs, &plan, batch_id, &operation_id, &manifest).await?;
    Ok(PreparedUpdate {
        index,
        plan,
        write,
        operation_id,
        manifest,
        copy_requests,
        retry: retry.cloned(),
    })
}

async fn commit_staged_update(
    pool: &DbPool,
    fs: &CentralFs,
    update: PreparedUpdate,
) -> Result<CommittedUpdateResult, (usize, CentralUpdateItemError)> {
    update
        .verify_retry(pool, fs, OperationPhase::FsStaged)
        .await
        .map_err(|error| phased_item_error(update.index, CentralUpdateFailurePhase::Swap, error))?;
    let mut transaction = pool.begin().await.map_err(|error| {
        phased_item_error(
            update.index,
            CentralUpdateFailurePhase::DatabaseCommit,
            error.into(),
        )
    })?;
    if let Err(error) = fs.swap_operation_update(&update.manifest).await {
        let item = CentralUpdateItemError::new(CentralUpdateFailurePhase::Swap, error);
        transaction.rollback().await.map_err(|e| {
            phased_item_error(update.index, CentralUpdateFailurePhase::Recovery, e.into())
        })?;
        record_update_error(pool, &update.operation_id, item.error())
            .await
            .map_err(|e| phased_item_error(update.index, CentralUpdateFailurePhase::Recovery, e))?;
        return Err((update.index, item));
    }
    let apply_result = async {
        fs_db_operations_repo::transition_fs_db_operation_in_transaction(
            &mut transaction,
            &update.operation_id,
            "fs_staged",
            "fs_swapped",
        )
        .await?;
        persist_updated_skill_in_transaction(
            &mut transaction,
            fs.target_kind_value(),
            &update.plan.skill,
            &update.plan.remote,
        )
        .await?;
        fs_db_operations_repo::transition_fs_db_operation_in_transaction(
            &mut transaction,
            &update.operation_id,
            "fs_swapped",
            "db_committed",
        )
        .await?;
        Ok::<(), sqlx::Error>(())
    }
    .await;
    if let Err(error) = apply_result {
        if let Err(rollback_error) = transaction.rollback().await {
            return Err(phased_item_error(
                update.index,
                CentralUpdateFailurePhase::DatabaseCommit,
                rollback_error.into(),
            ));
        }
        let error = rollback_staged_after_db_failure(pool, fs, &update, error.into()).await;
        return Err(phased_item_error(
            update.index,
            CentralUpdateFailurePhase::DatabaseCommit,
            error,
        ));
    }

    #[cfg(test)]
    let commit_result =
        commit_fault::commit_or_inject_outcome(pool, fs, &update, transaction).await?;
    #[cfg(not(test))]
    let commit_result = transaction.commit().await;

    #[cfg(test)]
    let lose_commit_reply = crate::services::central_updates::write_fault::current()
        == Some(crate::services::central_updates::write_fault::Fault::CommitUnknown);
    #[cfg(test)]
    let commit_result = if lose_commit_reply && commit_result.is_ok() {
        Err(sqlx::Error::Protocol(
            "commit acknowledgement unavailable".into(),
        ))
    } else {
        commit_result
    };
    if let Err(error) = commit_result {
        let row = fs_db_operations_repo::get_fs_db_operation(pool, &update.operation_id).await;
        #[cfg(test)]
        let row = if lose_commit_reply {
            Err(sqlx::Error::Protocol("commit read-back unavailable".into()))
        } else {
            row
        };
        let phase = match &row {
            Ok(Some(row)) => row.phase.as_str(),
            _ => "unknown",
        };
        if phase != "db_committed" && phase != "fs_staged" {
            return Err(phased_item_error(
                update.index,
                CentralUpdateFailurePhase::CommitUnknown,
                error.into(),
            ));
        }
        if phase == "fs_staged" {
            let error = rollback_staged_after_db_failure(pool, fs, &update, error.into()).await;
            return Err(phased_item_error(
                update.index,
                CentralUpdateFailurePhase::DatabaseCommit,
                error,
            ));
        }
    }

    update
        .verify_retry(pool, fs, OperationPhase::DbCommitted)
        .await
        .map_err(|error| {
            let phase = if update.copy_requests.is_empty() {
                CentralUpdateFailurePhase::ResultFinalization
            } else {
                CentralUpdateFailurePhase::CopyRefresh
            };
            phased_item_error(update.index, phase, error)
        })?;
    if update.copy_requests.is_empty() {
        if let Err(error) = fs.finalize_operation_update(&update.manifest).await {
            record_update_error(pool, &update.operation_id, &error)
                .await
                .map_err(|record_error| {
                    phased_item_error(
                        update.index,
                        CentralUpdateFailurePhase::ResultFinalization,
                        record_error,
                    )
                })?;
            return Err(phased_item_error(
                update.index,
                CentralUpdateFailurePhase::ResultFinalization,
                error,
            ));
        }
        if let Err(error) = fs_db_operations_repo::transition_fs_db_operation(
            pool,
            &update.operation_id,
            "db_committed",
            "completed",
        )
        .await
        {
            return Err(phased_item_error(
                update.index,
                CentralUpdateFailurePhase::ResultFinalization,
                error.into(),
            ));
        }
        Ok(CommittedUpdateResult::Completed {
            index: update.index,
            state: Box::new(state_from_remote(
                &update.plan.skill,
                &update.plan.remote,
                true,
            )),
        })
    } else {
        if let Err(error) = fs_db_operations_repo::transition_fs_db_operation(
            pool,
            &update.operation_id,
            "db_committed",
            "copies_pending",
        )
        .await
        {
            return Err(phased_item_error(
                update.index,
                CentralUpdateFailurePhase::CopyRefresh,
                error.into(),
            ));
        }
        Ok(CommittedUpdateResult::CopiesPending(Box::new(update)))
    }
}

fn phased_item_error(
    index: usize,
    phase: CentralUpdateFailurePhase,
    error: CentralUpdatesError,
) -> (usize, CentralUpdateItemError) {
    (index, CentralUpdateItemError::new(phase, error))
}

async fn rollback_staged_after_db_failure(
    pool: &DbPool,
    fs: &CentralFs,
    update: &PreparedUpdate,
    error: CentralUpdatesError,
) -> CentralUpdatesError {
    let operation_id = &update.operation_id;
    let manifest = &update.manifest;
    if let Err(record_error) = record_update_error(pool, operation_id, &error).await {
        return record_error;
    }
    if let Err(conflict) = update
        .verify_retry(pool, fs, OperationPhase::FsStaged)
        .await
    {
        return conflict;
    }
    if let Err(rollback_error) = fs
        .rollback_operation_update(manifest, OperationPhase::FsStaged)
        .await
    {
        if let Err(record_error) = record_update_error(pool, operation_id, &rollback_error).await {
            return record_error;
        }
        return rollback_error;
    }
    if let Err(transition_error) = fs_db_operations_repo::transition_fs_db_operation(
        pool,
        operation_id,
        "fs_staged",
        "rolled_back",
    )
    .await
    {
        return transition_error.into();
    }
    error
}

async fn settle_failed_stage(
    pool: &DbPool,
    fs: &CentralFs,
    operation_id: &str,
    manifest: &crate::services::central_operation::UpdateManifest,
    error: CentralUpdatesError,
) -> CentralUpdatesError {
    if let Err(record_error) = record_update_error(pool, operation_id, &error).await {
        return record_error;
    }
    if let Err(rollback_error) = fs
        .rollback_operation_update(manifest, OperationPhase::Prepared)
        .await
    {
        if let Err(record_error) = record_update_error(pool, operation_id, &rollback_error).await {
            return record_error;
        }
        return rollback_error;
    }
    if let Err(transition_error) = fs_db_operations_repo::transition_fs_db_operation(
        pool,
        operation_id,
        "prepared",
        "rolled_back",
    )
    .await
    {
        return transition_error.into();
    }
    error
}

#[cfg(test)]
mod commit_fault;

#[cfg(test)]
#[path = "batch_tests.rs"]
mod tests;
