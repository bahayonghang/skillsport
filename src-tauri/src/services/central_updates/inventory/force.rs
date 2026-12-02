use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::db::repos::repositories_repo;
use crate::db::repos::skills_repo;
use crate::db::repos::update_inventory_repo;
use crate::db::repos::update_states_repo;
use crate::db::{self, DbPool};
use crate::services::central_updates::core::{
    apply_batch_event_to_tracker, update_skills_batch_with_observer, BatchUpdateProgressEvent,
};
use crate::services::central_updates::{
    load_remote_skill_content, prepare_skill_updates,
    prepare_snapshots_for_repo_refs_with_policy_and_progress, state_from_remote, CentralFs,
    CentralUpdateSnapshotCache, CentralUpdatesError, RemoteSkillLoadError, SkillUpdatePlan,
    SkillUpdateStatus, SnapshotCachePolicy,
};

use super::progress::{
    UpdateCenterJobKind, UpdateCenterJobPhase, UpdateCenterJobStatus, UpdateCenterProgressSink,
    UpdateCenterProgressTracker,
};
use super::{
    normalize_ids, prepared_repo_ref, repository_id_for_state, ForceSkillUpdateFailure,
    ForceSkillUpdateRequest, ForceSkillUpdateResult, ForceSkillUpdateSkip, ForceSkillUpdateSuccess,
};

#[cfg(test)]
pub(crate) async fn force_update_central_skills_impl(
    pool: &DbPool,
    fs: &CentralFs,
    auth_token: Option<&str>,
    client: &reqwest::Client,
    snapshots_cache: &CentralUpdateSnapshotCache,
    cache_policy: SnapshotCachePolicy,
    request: ForceSkillUpdateRequest,
) -> Result<ForceSkillUpdateResult, CentralUpdatesError> {
    let cancel = AtomicBool::new(false);
    force_update_central_skills_with_progress(
        pool,
        fs,
        "force-update",
        &cancel,
        auth_token,
        client,
        snapshots_cache,
        cache_policy,
        request,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn force_update_central_skills_with_progress(
    pool: &DbPool,
    fs: &CentralFs,
    job_id: &str,
    cancel: &AtomicBool,
    auth_token: Option<&str>,
    client: &reqwest::Client,
    snapshots_cache: &CentralUpdateSnapshotCache,
    cache_policy: SnapshotCachePolicy,
    request: ForceSkillUpdateRequest,
    progress_sink: Option<UpdateCenterProgressSink>,
) -> Result<ForceSkillUpdateResult, CentralUpdatesError> {
    let skill_ids = normalize_ids(request.skill_ids);
    if skill_ids.is_empty() {
        return Err(CentralUpdatesError::NoForceUpdateSelection);
    }
    let tracker = UpdateCenterProgressTracker::new(
        job_id,
        UpdateCenterJobKind::ForceUpdate,
        3,
        skill_ids.len(),
        progress_sink,
    );
    tracker.emit_started();

    let mut result = ForceSkillUpdateResult::default();
    if cancel.load(Ordering::SeqCst) {
        result.cancelled = true;
        tracker.finish(UpdateCenterJobStatus::Cancelled);
        return Ok(result);
    }

    let skills = skills_repo::get_central_skills_by_ids(pool, &skill_ids).await?;
    let prepared = prepare_skill_updates(pool, fs, skills, auth_token, false).await?;
    if cancel.load(Ordering::SeqCst) {
        result.cancelled = true;
        tracker.finish(UpdateCenterJobStatus::Cancelled);
        return Ok(result);
    }

    let snapshot_repos = prepared
        .iter()
        .filter_map(prepared_repo_ref)
        .collect::<Vec<_>>();
    tracker.start_step(UpdateCenterJobPhase::DownloadingSnapshots, None);
    let snapshots = prepare_snapshots_for_repo_refs_with_policy_and_progress(
        client,
        auth_token,
        &snapshot_repos,
        snapshots_cache,
        cache_policy,
        Some(tracker.snapshot_reporter()),
    )
    .await?;

    if cancel.load(Ordering::SeqCst) {
        result.cancelled = true;
        tracker.finish(UpdateCenterJobStatus::Cancelled);
        return Ok(result);
    }

    tracker.start_step(
        UpdateCenterJobPhase::UpdatingSkills,
        prepared.first().map(|item| item.skill.id.as_str()),
    );
    let mut pending_updates = Vec::new();
    for prepared_skill in prepared {
        if cancel.load(Ordering::SeqCst) {
            result.cancelled = true;
            break;
        }
        let skill = &prepared_skill.skill;
        tracker.set_current_item(Some(&skill.id));
        match load_remote_skill_content(&prepared_skill, &snapshots) {
            Ok(Some(remote)) => {
                let before = state_from_remote(skill, &remote, false);
                pending_updates.push((skill.clone(), remote, before));
            }
            Ok(None) => {
                result.skipped.push(ForceSkillUpdateSkip {
                    skill_id: skill.id.clone(),
                    reason: "Unsupported source".to_string(),
                });
                tracker.record_outcome(0, 0, 1, Some(&skill.id));
            }
            Err(RemoteSkillLoadError::RemoteMissing(reason)) => {
                result.skipped.push(ForceSkillUpdateSkip {
                    skill_id: skill.id.clone(),
                    reason,
                });
                tracker.record_outcome(0, 0, 1, Some(&skill.id));
            }
            Err(RemoteSkillLoadError::Other(_error)) => {
                result.failed.push(ForceSkillUpdateFailure {
                    skill_id: skill.id.clone(),
                    repository_id: None,
                    source_path: None,
                    error: "This update item could not be applied.".to_string(),
                });
                tracker.record_outcome(0, 1, 0, Some(&skill.id));
            }
        }
    }

    if !result.cancelled && !pending_updates.is_empty() {
        let (before_updates, plans): (Vec<_>, Vec<_>) = pending_updates
            .into_iter()
            .map(|(skill, remote, before)| {
                let plan = SkillUpdatePlan {
                    skill: skill.clone(),
                    remote,
                    refresh_copies: request.refresh_copy_installations,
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
            plans,
            Some(cancel),
            None,
            Some(&batch_observer),
        )
        .await;
        for ((skill, before), outcome) in before_updates.into_iter().zip(outcomes) {
            debug_assert_eq!(skill.id, outcome.skill_id);
            match outcome.result {
                Ok(state) => {
                    update_states_repo::upsert_skill_update_state(pool, &state).await?;
                    let skill_id = skill.id;
                    result.overwritten.push(ForceSkillUpdateSuccess {
                        skill_id: skill_id.clone(),
                        repository_id: repository_id_for_state_from_db(pool, &before).await?,
                        source_path: before.source_path,
                        local_hash: before.last_remote_hash,
                        remote_hash: before.latest_remote_hash,
                        bytes_changed: before.status == SkillUpdateStatus::UpdateAvailable,
                        copy_installations_refreshed: request.refresh_copy_installations,
                    });
                    tracker.record_outcome(1, 0, 0, Some(&skill_id));
                }
                Err(error) if matches!(error.error(), CentralUpdatesError::BatchCancelled) => {
                    result.cancelled = true;
                }
                Err(error) => {
                    let skill_id = skill.id;
                    result.failed.push(ForceSkillUpdateFailure {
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

    tracker.start_step(UpdateCenterJobPhase::PruningInventory, None);
    let succeeded = result
        .overwritten
        .iter()
        .map(|item| item.skill_id.clone())
        .collect::<Vec<_>>();
    update_inventory_repo::delete_skill_update_inventory_entries_for_skills(pool, &succeeded)
        .await?;

    let terminal_status = if result.cancelled {
        UpdateCenterJobStatus::Cancelled
    } else if result.failed.is_empty() {
        UpdateCenterJobStatus::Completed
    } else if result.overwritten.is_empty() && result.skipped.is_empty() {
        UpdateCenterJobStatus::Failed
    } else {
        UpdateCenterJobStatus::Partial
    };
    tracker.finish(terminal_status);

    Ok(result)
}

pub(super) async fn repository_id_for_state_from_db(
    pool: &DbPool,
    state: &db::SkillUpdateState,
) -> Result<Option<String>, CentralUpdatesError> {
    let repo_with_stats = repositories_repo::get_skill_repositories_with_stats(pool).await?;
    let repo_by_id = repo_with_stats
        .iter()
        .map(|r| (r.repository.id.clone(), r.repository.clone()))
        .collect::<HashMap<_, _>>();
    Ok(repository_id_for_state(&repo_by_id, state))
}
