use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::events::EventSink;

use crate::db::repos::repositories_repo;
use crate::db::repos::skills_repo;
use crate::db::repos::update_inventory_repo;
use crate::db::repos::update_states_repo;
use crate::db::{self, DbPool};
use crate::services::central_skills::{
    self, BatchDeleteCentralSkillRequest, BatchDeleteCentralSkillResult,
};
use crate::services::central_updates::core::{
    apply_batch_event_to_tracker, update_skills_batch_with_observer, BatchUpdateProgressEvent,
};
use crate::services::central_updates::{
    collect_remote_added_skills, load_remote_skill_content, prepare_skill_updates,
    prepare_snapshots_for_repo_refs_with_policy_and_progress, repo_cache_key, state_from_remote,
    CentralFs, CentralUpdateSnapshotCache, CentralUpdatesError, RemoteSkillLoadError,
    SkillUpdatePlan, SkillUpdateStatus, SnapshotCachePolicy,
};
use crate::services::github_import::{
    self, DuplicateResolution, GitHubSkillImportSelection, ImportedGitHubSkillSummary,
};
use crate::targets::ActiveTarget;

use super::force::repository_id_for_state_from_db;
use super::mirror_review::{MirrorMode, MirrorOutcome, MirrorPlan, Tracked};
use super::progress::{
    UpdateCenterJobKind, UpdateCenterJobPhase, UpdateCenterJobStatus, UpdateCenterProgressSink,
    UpdateCenterProgressTracker,
};
use super::{
    load_syncable_github_repositories, normalize_ids, repository_import_url,
    ForceRepositoryMirrorRequest, ForceRepositoryMirrorResult, ForceSkillUpdateFailure,
    ForceSkillUpdateSkip, ForceSkillUpdateSuccess,
};

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn force_mirror_central_repositories_impl(
    events: Option<&dyn EventSink>,
    pool: &DbPool,
    active_target: &ActiveTarget,
    fs: &CentralFs,
    auth_token: Option<&str>,
    client: &reqwest::Client,
    snapshots_cache: &CentralUpdateSnapshotCache,
    cache_policy: SnapshotCachePolicy,
    request: ForceRepositoryMirrorRequest,
) -> Result<ForceRepositoryMirrorResult, CentralUpdatesError> {
    let cancel = AtomicBool::new(false);
    force_mirror_central_repositories_with_progress(
        events,
        pool,
        active_target,
        fs,
        "force-mirror",
        &cancel,
        auth_token,
        client,
        snapshots_cache,
        cache_policy,
        request,
        None,
        MirrorMode::Legacy,
    )
    .await?
    .applied()
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn force_mirror_central_repositories_with_progress(
    events: Option<&dyn EventSink>,
    pool: &DbPool,
    active_target: &ActiveTarget,
    fs: &CentralFs,
    job_id: &str,
    cancel: &AtomicBool,
    auth_token: Option<&str>,
    client: &reqwest::Client,
    snapshots_cache: &CentralUpdateSnapshotCache,
    cache_policy: SnapshotCachePolicy,
    request: ForceRepositoryMirrorRequest,
    progress_sink: Option<UpdateCenterProgressSink>,
    mode: MirrorMode,
) -> Result<MirrorOutcome, CentralUpdatesError> {
    if !request.delete_missing && !request.import_added && !request.overwrite_tracked {
        return Err(CentralUpdatesError::NoMirrorOperation);
    }
    let repository_ids = normalize_ids(request.repository_ids.clone());
    if repository_ids.is_empty() {
        return Err(CentralUpdatesError::NoMirrorRepositorySelection);
    }

    let tracker = UpdateCenterProgressTracker::new(
        job_id,
        UpdateCenterJobKind::ForceMirror,
        2,
        0,
        progress_sink,
    );
    tracker.emit_started();

    let mut overwritten = Vec::new();
    let mut skipped = Vec::new();
    let mut failed_items = Vec::new();
    let mut remote_missing_skill_ids = Vec::new();
    let mut cancelled = false;

    if cancel.load(Ordering::SeqCst) {
        tracker.finish(UpdateCenterJobStatus::Cancelled);
        return Ok(MirrorOutcome::Applied(ForceRepositoryMirrorResult {
            overwritten,
            imported: Vec::new(),
            deleted: BatchDeleteCentralSkillResult {
                succeeded: Vec::new(),
                failed: Vec::new(),
            },
            skipped,
            failed_repositories: Vec::new(),
            failed_items,
            cancelled: true,
        }));
    }

    let valid_repositories =
        load_syncable_github_repositories(pool, &repository_ids, auth_token).await?;
    let repo_refs = valid_repositories
        .iter()
        .map(|(_, repo)| repo.clone())
        .collect::<Vec<_>>();
    tracker.start_step(UpdateCenterJobPhase::DownloadingSnapshots, None);
    let snapshots = prepare_snapshots_for_repo_refs_with_policy_and_progress(
        client,
        auth_token,
        &repo_refs,
        snapshots_cache,
        cache_policy,
        Some(tracker.snapshot_reporter()),
    )
    .await?;

    if cancel.load(Ordering::SeqCst) {
        tracker.finish(UpdateCenterJobStatus::Cancelled);
        return Ok(MirrorOutcome::Applied(ForceRepositoryMirrorResult {
            overwritten,
            imported: Vec::new(),
            deleted: BatchDeleteCentralSkillResult {
                succeeded: Vec::new(),
                failed: Vec::new(),
            },
            skipped,
            failed_repositories: Vec::new(),
            failed_items,
            cancelled: true,
        }));
    }

    let mut plan = match &mode {
        MirrorMode::Legacy => None,
        _ => Some(
            MirrorPlan::new(
                pool,
                active_target,
                &valid_repositories,
                &snapshots,
                &request,
            )
            .await?,
        ),
    };
    let mut skill_ids = Vec::new();
    for repository_id in &repository_ids {
        skill_ids.extend(
            repositories_repo::get_central_skill_ids_by_repository(pool, repository_id).await?,
        );
    }
    let skills = if skill_ids.is_empty() {
        Vec::new()
    } else {
        skills_repo::get_central_skills_by_ids(pool, &normalize_ids(skill_ids)).await?
    };
    let prepared = prepare_skill_updates(pool, fs, skills, auth_token, false).await?;
    let mut pending_overwrites = Vec::new();
    for prepared_skill in prepared {
        let skill = &prepared_skill.skill;
        match load_remote_skill_content(&prepared_skill, &snapshots) {
            Ok(Some(remote)) if request.overwrite_tracked => {
                if let Some(plan) = &mut plan {
                    plan.tracked.insert(
                        skill.id.clone(),
                        Tracked {
                            uid: skill.uid.clone(),
                            repository: prepared_skill.assignment.repository.id.clone(),
                            path: prepared_skill.assignment.source_path.clone(),
                            directory: prepared_skill.target_dir.clone(),
                            local_hash: prepared_skill.local_hash.clone(),
                        },
                    );
                }
                let before = state_from_remote(skill, &remote, false);
                pending_overwrites.push((skill.clone(), remote, before));
            }
            Ok(Some(_)) => {}
            Ok(None) => skipped.push(ForceSkillUpdateSkip {
                skill_id: skill.id.clone(),
                reason: "Unsupported source".to_string(),
            }),
            Err(RemoteSkillLoadError::RemoteMissing(_reason)) if request.delete_missing => {
                if let Some(plan) = &mut plan {
                    plan.missing_hashes
                        .insert(skill.id.clone(), prepared_skill.local_hash);
                }
                remote_missing_skill_ids.push(skill.id.clone());
            }
            Err(RemoteSkillLoadError::RemoteMissing(reason)) => {
                skipped.push(ForceSkillUpdateSkip {
                    skill_id: skill.id.clone(),
                    reason,
                });
            }
            Err(RemoteSkillLoadError::Other(_error)) => {
                failed_items.push(ForceSkillUpdateFailure {
                    skill_id: skill.id.clone(),
                    repository_id: None,
                    source_path: None,
                    error: "This update item could not be applied.".to_string(),
                })
            }
        }
    }

    let mut planned_additions_by_repo: HashMap<String, Vec<GitHubSkillImportSelection>> =
        HashMap::new();
    let mut pre_import_failures = Vec::new();
    if request.import_added {
        let mut failed = Vec::new();
        let collection = collect_remote_added_skills(
            pool,
            &repository_ids,
            &valid_repositories,
            &snapshots,
            &mut failed,
        )
        .await?;
        for item in collection
            .remote_added
            .into_iter()
            .chain(collection.skipped_remote_added)
        {
            if let Some(plan) = &mut plan {
                // An apparent addition must not overwrite another Central skill.
                if item.preview.conflict.is_some()
                    || skills_repo::get_skill_by_id(pool, &item.preview.skill_id)
                        .await?
                        .is_some_and(|skill| skill.is_central)
                {
                    return Err(CentralUpdatesError::SnapshotChanged);
                }
                plan.added.insert(
                    (item.repository_id.clone(), item.preview.source_path.clone()),
                    item.preview.skill_id.clone(),
                );
            }
            planned_additions_by_repo
                .entry(item.repository_id)
                .or_default()
                .push(GitHubSkillImportSelection {
                    source_path: item.preview.source_path,
                    // An explicit destination uses the importer’s no-clobber path.
                    resolution: if plan.is_some() {
                        DuplicateResolution::Rename
                    } else {
                        DuplicateResolution::Overwrite
                    },
                    renamed_skill_id: plan.as_ref().map(|_| item.preview.skill_id),
                });
        }
        pre_import_failures = failed
            .into_iter()
            .map(|failure| ForceSkillUpdateFailure {
                skill_id: failure.repository_id.clone(),
                repository_id: Some(failure.repository_id),
                source_path: None,
                error: failure.error,
            })
            .collect();
    }
    let reviewed = if let Some(mut plan) = plan {
        if !pre_import_failures.is_empty()
            || !failed_items.is_empty()
            || cancel.load(Ordering::SeqCst)
        {
            return Err(CentralUpdatesError::SnapshotChanged);
        }
        plan.deleted =
            central_skills::review_deletes(pool, active_target, &remote_missing_skill_ids).await?;
        match mode {
            MirrorMode::Preview => {
                tracker.finish(UpdateCenterJobStatus::Completed);
                return Ok(MirrorOutcome::Preview(std::sync::Arc::new(plan)));
            }
            MirrorMode::Confirm(expected) if *expected == plan => Some(expected),
            _ => return Err(CentralUpdatesError::SnapshotChanged),
        }
    } else {
        None
    };
    let planned_import_count: usize = planned_additions_by_repo.values().map(Vec::len).sum();
    let planned_total = pending_overwrites.len()
        + planned_import_count
        + remote_missing_skill_ids.len()
        + skipped.len()
        + failed_items.len();
    let mut planned_steps = 2usize; // downloading_snapshots + pruning_inventory
    if !pending_overwrites.is_empty() {
        planned_steps += 1;
    }
    if !planned_additions_by_repo.is_empty() {
        planned_steps += 1;
    }
    if !remote_missing_skill_ids.is_empty() {
        planned_steps += 1;
    }
    tracker.set_step_total(planned_steps);
    tracker.set_total(planned_total);
    if !skipped.is_empty() || !failed_items.is_empty() {
        tracker.record_outcome(0, failed_items.len(), skipped.len(), None);
    }

    if !pending_overwrites.is_empty() {
        if cancel.load(Ordering::SeqCst) {
            cancelled = true;
        } else {
            tracker.start_step(
                UpdateCenterJobPhase::UpdatingSkills,
                pending_overwrites
                    .first()
                    .map(|(skill, _, _)| skill.id.as_str()),
            );
            let (before_overwrites, overwrite_plans): (Vec<_>, Vec<_>) = pending_overwrites
                .into_iter()
                .map(|(skill, remote, before)| {
                    let plan = SkillUpdatePlan {
                        skill: skill.clone(),
                        remote,
                        refresh_copies: true,
                        first_upsert: false,
                    };
                    ((skill, before), plan)
                })
                .unzip();
            let batch_observer = |event: BatchUpdateProgressEvent| {
                apply_batch_event_to_tracker(&tracker, event);
            };
            let outcomes = update_skills_batch_with_observer(
                pool,
                fs,
                overwrite_plans,
                Some(cancel),
                None,
                Some(&batch_observer),
            )
            .await;
            for ((skill, before), outcome) in before_overwrites.into_iter().zip(outcomes) {
                debug_assert_eq!(skill.id, outcome.skill_id);
                match outcome.result {
                    Ok(state) => {
                        update_states_repo::upsert_skill_update_state(pool, &state).await?;
                        let skill_id = skill.id;
                        overwritten.push(ForceSkillUpdateSuccess {
                            skill_id: skill_id.clone(),
                            repository_id: repository_id_for_state_from_db(pool, &before).await?,
                            source_path: before.source_path,
                            local_hash: before.last_remote_hash,
                            remote_hash: before.latest_remote_hash,
                            bytes_changed: before.status == SkillUpdateStatus::UpdateAvailable,
                            copy_installations_refreshed: true,
                        });
                        tracker.record_outcome(1, 0, 0, Some(&skill_id));
                    }
                    Err(error) if matches!(error.error(), CentralUpdatesError::BatchCancelled) => {
                        cancelled = true;
                    }
                    Err(error) => {
                        let skill_id = skill.id;
                        failed_items.push(ForceSkillUpdateFailure {
                            skill_id: skill_id.clone(),
                            repository_id: repository_id_for_state_from_db(pool, &before).await?,
                            source_path: before.source_path,
                            error: error.error().public_update_message().to_string(),
                        });
                        tracker.record_outcome(0, 1, 0, Some(&skill_id));
                    }
                }
            }
        }
    }

    failed_items.extend(pre_import_failures);
    let (imported, import_failures, import_cancelled) =
        if !cancelled && request.import_added && !planned_additions_by_repo.is_empty() {
            tracker.start_step(UpdateCenterJobPhase::ImportAdditions, None);
            force_import_planned_additions(
                events,
                pool,
                active_target,
                auth_token,
                &valid_repositories,
                &snapshots,
                planned_additions_by_repo,
                reviewed.is_some(),
                cancel,
                &tracker,
            )
            .await?
        } else {
            (Vec::new(), Vec::new(), false)
        };
    failed_items.extend(import_failures);
    cancelled |= import_cancelled;

    let (deleted, delete_cancelled) =
        if !cancelled && request.delete_missing && !remote_missing_skill_ids.is_empty() {
            if cancel.load(Ordering::SeqCst) {
                (
                    BatchDeleteCentralSkillResult {
                        succeeded: Vec::new(),
                        failed: Vec::new(),
                    },
                    true,
                )
            } else {
                tracker.start_step(
                    UpdateCenterJobPhase::DeleteMissing,
                    remote_missing_skill_ids.first().map(String::as_str),
                );
                force_delete_remote_missing(
                    pool,
                    active_target,
                    &remote_missing_skill_ids,
                    request.remove_copy_installations_for_deleted,
                    reviewed.as_deref(),
                    cancel,
                    &tracker,
                )
                .await?
            }
        } else {
            (
                BatchDeleteCentralSkillResult {
                    succeeded: Vec::new(),
                    failed: Vec::new(),
                },
                false,
            )
        };
    cancelled |= delete_cancelled;

    tracker.start_step(UpdateCenterJobPhase::PruningInventory, None);
    let mut affected = overwritten
        .iter()
        .map(|item| item.skill_id.clone())
        .collect::<Vec<_>>();
    affected.extend(imported.iter().map(|item| item.imported_skill_id.clone()));
    affected.extend(deleted.succeeded.iter().map(|item| item.skill_id.clone()));
    update_inventory_repo::delete_skill_update_inventory_entries_for_skills(
        pool,
        &normalize_ids(affected),
    )
    .await?;

    let succeeded_total = overwritten.len() + imported.len() + deleted.succeeded.len();
    let failed_total = failed_items.len() + deleted.failed.len();
    let terminal_status = if cancelled {
        UpdateCenterJobStatus::Cancelled
    } else if failed_total == 0 {
        UpdateCenterJobStatus::Completed
    } else if succeeded_total == 0 && skipped.is_empty() {
        UpdateCenterJobStatus::Failed
    } else {
        UpdateCenterJobStatus::Partial
    };
    tracker.finish(terminal_status);

    Ok(MirrorOutcome::Applied(ForceRepositoryMirrorResult {
        overwritten,
        imported,
        deleted,
        skipped,
        failed_repositories: Vec::new(),
        failed_items,
        cancelled,
    }))
}

#[allow(clippy::too_many_arguments)]
async fn force_import_planned_additions(
    events: Option<&dyn EventSink>,
    pool: &DbPool,
    active_target: &ActiveTarget,
    auth_token: Option<&str>,
    valid_repositories: &[(db::SkillRepository, github_import::GitHubRepoRef)],
    snapshots: &super::super::snapshots::SharedGitHubSnapshots,
    by_repository: HashMap<String, Vec<GitHubSkillImportSelection>>,
    pinned: bool,
    cancel: &AtomicBool,
    tracker: &UpdateCenterProgressTracker,
) -> Result<
    (
        Vec<ImportedGitHubSkillSummary>,
        Vec<ForceSkillUpdateFailure>,
        bool,
    ),
    CentralUpdatesError,
> {
    let mut imported = Vec::new();
    let mut failed_items = Vec::new();
    let mut cancelled = false;

    for (repository_id, selections) in by_repository {
        if cancel.load(Ordering::SeqCst) {
            cancelled = true;
            break;
        }
        let selection_count = selections.len();
        let Some(repository) =
            repositories_repo::get_skill_repository_by_id(pool, &repository_id).await?
        else {
            tracker.record_outcome(0, 0, selection_count, None);
            continue;
        };
        let Some(repo_url) = repository_import_url(&repository) else {
            tracker.record_outcome(0, 0, selection_count, None);
            continue;
        };
        let repo_label = valid_repositories
            .iter()
            .find(|(repo, _)| repo.id == repository_id)
            .map(|(_, repo_ref)| format!("{}/{}", repo_ref.owner, repo_ref.repo));
        tracker.set_current_item(repo_label.as_deref());

        let result = match active_target {
            ActiveTarget::Local => {
                let Some(repo_ref) = valid_repositories
                    .iter()
                    .find(|(repo, _)| repo.id == repository_id)
                    .map(|(_, repo_ref)| repo_ref)
                else {
                    tracker.record_outcome(0, 0, selection_count, repo_label.as_deref());
                    continue;
                };
                let Some(snapshot) = snapshots.get(&repo_cache_key(repo_ref)) else {
                    failed_items.push(ForceSkillUpdateFailure {
                        skill_id: repository_id.clone(),
                        repository_id: Some(repository_id.clone()),
                        source_path: None,
                        error: "GitHub repository snapshot is unavailable.".to_string(),
                    });
                    tracker.record_outcome(0, selection_count, 0, repo_label.as_deref());
                    continue;
                };
                let inspected = github_import::inspect_repo_skill_candidates_from_snapshot_at_path(
                    repo_ref, snapshot, None,
                )?;
                let central_root = github_import::central_skills_root(pool).await?;
                std::fs::create_dir_all(&central_root).map_err(|error| {
                    CentralUpdatesError::io(
                        format!(
                            "Failed to create central skills directory '{}'",
                            central_root.display()
                        ),
                        error,
                    )
                })?;
                let partial = github_import::import_github_repo_skills_from_snapshot_partially(
                    pool,
                    repo_ref,
                    snapshot,
                    inspected,
                    selections,
                    &central_root,
                    events,
                )
                .await?;
                let failed_count = partial.failed_skills.len();
                failed_items.extend(partial.failed_skills.into_iter().map(|failure| {
                    ForceSkillUpdateFailure {
                        skill_id: failure.source_path.clone(),
                        repository_id: Some(repository_id.clone()),
                        source_path: Some(failure.source_path),
                        error: failure.error,
                    }
                }));
                tracker.record_outcome(
                    partial.imported_skills.len(),
                    failed_count,
                    partial.skipped_skills.len(),
                    repo_label.as_deref(),
                );
                github_import::GitHubRepoImportResult {
                    repo: partial.repo,
                    imported_skills: partial.imported_skills,
                    skipped_skills: partial.skipped_skills,
                }
            }
            ActiveTarget::Ssh(_) | ActiveTarget::Wsl(_) if pinned => {
                let (_, repo) = valid_repositories
                    .iter()
                    .find(|(r, _)| r.id == repository_id)
                    .ok_or(CentralUpdatesError::SnapshotChanged)?;
                let snapshot = snapshots
                    .get(&repo_cache_key(repo))
                    .ok_or(CentralUpdatesError::SnapshotChanged)?;
                let result = github_import::import_github_repo_skills_remote_from_pinned_snapshot(
                    pool,
                    active_target,
                    repo,
                    &snapshot.resolved_commit_sha,
                    &snapshot.snapshot_digest,
                    selections,
                    events,
                    auth_token,
                )
                .await?;
                tracker.record_outcome(
                    result.imported_skills.len(),
                    0,
                    result.skipped_skills.len(),
                    repo_label.as_deref(),
                );
                result
            }
            ActiveTarget::Ssh(_) | ActiveTarget::Wsl(_) => {
                let remote_result = github_import::import_github_repo_skills_remote_with_auth(
                    pool,
                    active_target,
                    &repo_url,
                    selections,
                    events,
                    auth_token,
                )
                .await?;
                tracker.record_outcome(
                    remote_result.imported_skills.len(),
                    0,
                    remote_result.skipped_skills.len(),
                    repo_label.as_deref(),
                );
                remote_result
            }
        };
        imported.extend(result.imported_skills);
    }
    Ok((imported, failed_items, cancelled))
}

async fn force_delete_remote_missing(
    pool: &DbPool,
    active_target: &ActiveTarget,
    skill_ids: &[String],
    remove_copy_installations: bool,
    reviewed: Option<&MirrorPlan>,
    cancel: &AtomicBool,
    tracker: &UpdateCenterProgressTracker,
) -> Result<(BatchDeleteCentralSkillResult, bool), CentralUpdatesError> {
    if skill_ids.is_empty() {
        return Ok((
            BatchDeleteCentralSkillResult {
                succeeded: Vec::new(),
                failed: Vec::new(),
            },
            false,
        ));
    }
    let progress_cb = |skill_id: &str, outcome: Option<bool>| match outcome {
        None => tracker.set_current_item(Some(skill_id)),
        Some(true) => tracker.record_outcome(1, 0, 0, Some(skill_id)),
        Some(false) => tracker.record_outcome(0, 1, 0, Some(skill_id)),
    };
    if let Some(plan) = reviewed {
        return Ok(central_skills::delete_reviewed(
            pool,
            active_target,
            &plan.deleted,
            cancel,
            &progress_cb,
        )
        .await?);
    }
    let preview = central_skills::preview_delete_central_skills_impl(pool, skill_ids).await?;
    let requests = preview
        .previews
        .into_iter()
        .map(|preview| BatchDeleteCentralSkillRequest {
            skill_id: preview.skill_id,
            remove_agent_ids: if remove_copy_installations {
                preview
                    .copy_installations
                    .into_iter()
                    .map(|installation| installation.agent_id)
                    .collect()
            } else {
                Vec::new()
            },
            force: false,
        })
        .collect::<Vec<_>>();

    Ok(
        central_skills::delete_central_skills_for_target_cancellable(
            pool,
            active_target,
            &requests,
            Some(cancel),
            Some(&progress_cb),
        )
        .await?,
    )
}
