//! 普通更新、强制更新和镜像共用同一批持久写入，并在这里把结果放回原计划位置。
use super::super::CentralUpdateFailurePhase;
use super::super::{
    core::{apply_batch_event_to_tracker, update_skills_batch_with_observer},
    snapshots::{acquire_prepared_snapshots, prepare_snapshots_for_repo_refs_collecting_failures},
    types::RemoteSkillContent,
    CentralSkillUpdateFailure, PreparedSkillUpdate, SkillUpdatePlan,
};
use super::reference::{PlannedVersion, WriteRequest};
use super::*;
use crate::db::repos::update_states_repo;
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) struct Overwrite {
    pub index: usize,
    pub prepared: PreparedSkillUpdate,
    pub remote: RemoteSkillContent,
}

pub(super) fn source_failure(
    request: &WriteRequest<'_>,
    step: &str,
    index: usize,
    prepared: &PreparedSkillUpdate,
    error: Option<&CentralUpdatesError>,
) -> ForceSkillUpdateFailure {
    let mut diagnostic = SkillUpdateApplyFailure::source(step, prepared.skill.id.clone());
    if let Some(error) = error {
        if let Some((code, _)) = error.reviewed_operation_failure() {
            diagnostic.error_code = Some(code.to_string());
        }
        diagnostic.error_category = Some(error.snapshot_diagnostic_category().to_string());
    }
    diagnostic.reference = Some(request.bind(
        index,
        prepared,
        None,
        JournalBinding::NotCreated,
        &diagnostic,
    ));
    ForceSkillUpdateFailure::new(
        diagnostic,
        Some(prepared.assignment.repository.id.clone()),
        prepared.assignment.source_path.clone(),
    )
}

pub(super) fn batch_error(
    remainder: &mut WriteRemainder,
    step: &str,
    phase: CentralUpdateFailurePhase,
    error: CentralUpdatesError,
) {
    let mut reason = SkillUpdateApplyFailure::from_central_error(step, "batch", phase, error);
    reason.identifier.clear();
    remainder.batch_failures.push(reason);
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn selected(
    pool: &DbPool,
    fs: &CentralFs,
    cancel: &AtomicBool,
    auth: Option<&str>,
    client: &reqwest::Client,
    cache: &CentralUpdateSnapshotCache,
    policy: SnapshotCachePolicy,
    ids: &[String],
    force: bool,
    copies: bool,
    tracker: &UpdateCenterProgressTracker,
) -> ForceSkillUpdateResult {
    let mut result = ForceSkillUpdateResult::default();
    let (kind, step) = if force {
        (UpdateCenterJobKind::ForceUpdate, "force_update")
    } else {
        (UpdateCenterJobKind::Apply, "update")
    };
    let request = WriteRequest::new(fs, kind, copies);
    let prepared = async {
        let skills = skills_repo::get_central_skills_by_ids(pool, ids).await?;
        prepare_skill_updates(pool, fs, skills, auth, !force).await
    }
    .await;
    let prepared = match prepared {
        Ok(items) => items,
        Err(error) => {
            let phase = if matches!(error, CentralUpdatesError::GithubImport(_)) {
                CentralUpdateFailurePhase::SourceFetch
            } else {
                CentralUpdateFailurePhase::Prepare
            };
            for id in ids {
                let mut failure = SkillUpdateApplyFailure::new(step, id.clone());
                failure.phase = Some(phase.as_str().to_string());
                failure.error_code = Some(error.stable_error_code());
                failure.error_category = Some(error.diagnostic_category().to_string());
                failure.commit = Some(CommitState::NotCommitted);
                result
                    .failed
                    .push(ForceSkillUpdateFailure::new(failure, None, None));
            }
            tracker.record_outcome(0, ids.len(), 0, None);
            return result;
        }
    };
    if cancel.load(Ordering::SeqCst) {
        result.cancelled = true;
        return result;
    }
    let acquisition = if force {
        tracker.start_step(UpdateCenterJobPhase::DownloadingSnapshots, None);
        let repos = prepared
            .iter()
            .filter_map(prepared_repo_ref)
            .collect::<Vec<_>>();
        prepare_snapshots_for_repo_refs_collecting_failures(
            client,
            auth,
            &repos,
            cache,
            policy,
            Some(tracker.snapshot_reporter()),
        )
        .await
    } else {
        acquire_prepared_snapshots(
            client,
            auth,
            &prepared,
            cache,
            policy,
            Some(tracker.snapshot_reporter()),
        )
        .await
    };
    #[cfg(test)]
    let acquisition = if super::super::write_fault::current()
        == Some(super::super::write_fault::Fault::Fetch)
    {
        Err(CentralUpdatesError::GithubImport(
            crate::services::github_import::GithubImportError::Http("token=redaction-test".into()),
        ))
    } else {
        acquisition
    };
    if force {
        tracker.start_step(
            UpdateCenterJobPhase::UpdatingSkills,
            ids.first().map(String::as_str),
        );
    }
    let mut pending = Vec::new();
    let mut preparation_failures = Vec::new();
    let mut prepared = prepared.into_iter().peekable();
    for (index, id) in ids.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            result.cancelled = true;
            break;
        }
        tracker.set_subphase(UpdateCenterJobPhase::UpdatingSkills, Some(id), None, None);
        let Some(item) = prepared.next_if(|p| p.skill.id == *id) else {
            let diagnostic = SkillUpdateApplyFailure::from_central_error(
                step,
                id.clone(),
                CentralUpdateFailurePhase::Prepare,
                CentralUpdatesError::SkillNotFound(id.clone()),
            );
            preparation_failures
                .push((index, ForceSkillUpdateFailure::new(diagnostic, None, None)));
            tracker.record_outcome(0, 1, 0, Some(id));
            continue;
        };
        let fetch_error = match &acquisition {
            Ok(round) => item
                .source
                .as_ref()
                .and_then(|source| {
                    round
                        .failures
                        .iter()
                        .find(|failure| failure.repo == source.repo)
                })
                .map(|f| &f.error),
            Err(e) => item.source.as_ref().map(|_| e),
        };
        let content = match &acquisition {
            Ok(round) => load_remote_skill_content(&item, &round.snapshots),
            Err(_) if item.source.is_none() => Ok(None),
            Err(_) => Err(RemoteSkillLoadError::other("Snapshot unavailable")),
        };
        let (state, reason) = match content {
            Ok(Some(remote)) if force || remote.remote_hash != remote.local_hash => {
                pending.push(Overwrite {
                    index,
                    prepared: item,
                    remote,
                });
                continue;
            }
            Ok(Some(remote)) => (
                state_from_remote(&item.skill, &remote, false),
                "Already up to date",
            ),
            Ok(None) => (
                unsupported_state_from_assignment(&item.skill, &item.assignment, None),
                "Unsupported source",
            ),
            Err(RemoteSkillLoadError::RemoteMissing(reason)) => (
                remote_missing_state_from_assignment(&item.skill, &item.assignment, &reason),
                "Remote skill is missing",
            ),
            Err(RemoteSkillLoadError::Other(_)) => {
                let failure = source_failure(&request, step, index, &item, fetch_error);
                preparation_failures.push((index, failure));
                tracker.record_outcome(0, 1, 0, Some(id));
                continue;
            }
        };
        if !force {
            if let Err(error) = update_states_repo::upsert_skill_update_state(pool, &state).await {
                let diagnostic = SkillUpdateApplyFailure::from_central_error(
                    step,
                    id.clone(),
                    CentralUpdateFailurePhase::Prepare,
                    error.into(),
                );
                preparation_failures
                    .push((index, ForceSkillUpdateFailure::new(diagnostic, None, None)));
                tracker.record_outcome(0, 1, 0, Some(id));
                continue;
            }
        }
        result.skipped.push(ForceSkillUpdateSkip {
            skill_id: id.clone(),
            reason: reason.to_string(),
        });
        tracker.record_outcome(0, 0, 1, Some(id));
    }
    if !result.cancelled {
        overwrite(
            pool,
            fs,
            cancel,
            &request,
            step,
            pending,
            copies,
            tracker,
            &mut result,
        )
        .await;
    }
    // 准备和写入各自按计划顺序结算。按原位置合并，不用脱敏后的展示标识反查。
    if !preparation_failures.is_empty() {
        let mut writes = result.failed.into_iter().peekable();
        result.failed = Vec::with_capacity(preparation_failures.len() + writes.len());
        for (index, failure) in preparation_failures {
            while let Some(earlier) = writes.next_if(|write| {
                write
                    .diagnostic
                    .reference
                    .as_ref()
                    .is_some_and(|reference| reference.index() < index)
            }) {
                result.failed.push(earlier);
            }
            result.failed.push(failure);
        }
        result.failed.extend(writes);
    }
    result
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn overwrite(
    pool: &DbPool,
    fs: &CentralFs,
    cancel: &AtomicBool,
    request: &WriteRequest<'_>,
    step: &str,
    pending: Vec<Overwrite>,
    copies: bool,
    tracker: &UpdateCenterProgressTracker,
    result: &mut ForceSkillUpdateResult,
) {
    if pending.is_empty() {
        return;
    }
    let (inputs, plans): (Vec<_>, Vec<_>) = pending
        .into_iter()
        .map(
            |Overwrite {
                 index,
                 prepared,
                 remote,
             }| {
                let version = PlannedVersion::from(&remote);
                let plan = SkillUpdatePlan {
                    skill: prepared.skill.clone(),
                    remote,
                    refresh_copies: copies,
                    first_upsert: false,
                };
                ((index, prepared, version), plan)
            },
        )
        .unzip();
    let observer = |event| apply_batch_event_to_tracker(tracker, event);
    let outcomes = match request.retry {
        Some((guard, items)) => {
            let refs = inputs
                .iter()
                .map(|(index, _, _)| items[*index].clone())
                .collect::<Vec<_>>();
            super::super::core::write_under_guard(
                pool,
                fs,
                plans,
                Some(cancel),
                None,
                Some(&observer),
                guard,
                Some(&refs),
            )
            .await
        }
        None => {
            update_skills_batch_with_observer(pool, fs, plans, Some(cancel), None, Some(&observer))
                .await
        }
    };
    for ((index, prepared, version), outcome) in inputs.into_iter().zip(outcomes) {
        let id = outcome.skill_id;
        match outcome.result {
            Ok(state) => {
                if let Err(error) =
                    update_states_repo::upsert_skill_update_state(pool, &state).await
                {
                    batch_error(
                        &mut result.remainder,
                        step,
                        CentralUpdateFailurePhase::ResultFinalization,
                        error.into(),
                    );
                }
                tracker.record_outcome(1, 0, 0, Some(&id));
                result.overwritten.push(ForceSkillUpdateSuccess {
                    skill_id: id,
                    repository_id: Some(prepared.assignment.repository.id),
                    source_path: prepared.assignment.source_path,
                    bytes_changed: version.old != version.fingerprint,
                    local_hash: Some(version.old),
                    remote_hash: Some(version.fingerprint),
                    copy_installations_refreshed: copies,
                });
            }
            Err(error) if matches!(error.error(), CentralUpdatesError::BatchCancelled) => {
                result.cancelled = true
            }
            Err(error) => {
                tracker.record_outcome(0, 1, 0, Some(&id));
                let mut f = SkillUpdateApplyFailure::from_central_update(
                    CentralSkillUpdateFailure::from_item_error(id, &error),
                );
                f.step = step.to_string();
                f.reference =
                    Some(request.bind(index, &prepared, Some(version), error.journal, &f));
                result.failed.push(ForceSkillUpdateFailure::new(
                    f,
                    Some(prepared.assignment.repository.id),
                    prepared.assignment.source_path,
                ));
            }
        }
    }
    result.cancelled |= cancel.load(Ordering::SeqCst);
}
