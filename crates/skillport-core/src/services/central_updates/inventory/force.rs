use super::{
    normalize_ids, writes, ForceSkillUpdateRequest, ForceSkillUpdateResult, UpdateCenterJobKind,
    UpdateCenterJobPhase, UpdateCenterProgressSink, UpdateCenterProgressTracker,
};
use crate::db::{repos::update_inventory_repo, DbPool};
use crate::services::central_updates::{
    CentralFs, CentralUpdateFailurePhase, CentralUpdateSnapshotCache, CentralUpdatesError,
    SnapshotCachePolicy,
};
use std::sync::atomic::{AtomicBool, Ordering};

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

    let mut result = if cancel.load(Ordering::SeqCst) {
        ForceSkillUpdateResult {
            cancelled: true,
            ..Default::default()
        }
    } else {
        writes::selected(
            pool,
            fs,
            cancel,
            auth_token,
            client,
            snapshots_cache,
            cache_policy,
            &skill_ids,
            true,
            request.refresh_copy_installations,
            &tracker,
        )
        .await
    };
    if !result.overwritten.is_empty() {
        tracker.start_step(UpdateCenterJobPhase::PruningInventory, None);
        let succeeded = result
            .overwritten
            .iter()
            .map(|item| item.skill_id.clone())
            .collect::<Vec<_>>();
        if let Err(error) = update_inventory_repo::delete_skill_update_inventory_entries_for_skills(
            pool, &succeeded,
        )
        .await
        {
            writes::batch_error(
                &mut result.remainder,
                "force_update",
                CentralUpdateFailurePhase::ResultFinalization,
                error.into(),
            );
        }
    }
    tracker.settle(result.summary(), &mut result.remainder);
    Ok(result)
}
