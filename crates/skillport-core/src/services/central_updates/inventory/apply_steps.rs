use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::db::repos::observations_repo;
use crate::db::repos::pending_additions_repo;
use crate::db::repos::repositories_repo;
use crate::db::DbPool;
use crate::services::central_skills::{self, BatchDeleteCentralSkillRequest};
use crate::services::central_updates::{
    keep_remote_missing_central_skills_impl, normalize_repo_path,
    CentralRepositoryAdditionSkipRequest, CentralRepositoryAdditionUnskipRequest,
    CentralUpdateFailurePhase, CentralUpdatesError,
};
use crate::services::installation::{uninstall_skill, InstallTransport};
use crate::targets::ActiveTarget;

use super::progress::{UpdateCenterJobPhase, UpdateCenterProgressTracker};
use super::{PlatformDuplicateRemoval, SkillUpdateApplyFailure, SkillUpdateApplyResult};

/// 步骤1：keep_missing 解耦版（兼容无进度调用）。
#[cfg(test)]
pub(crate) async fn apply_keep_missing_step(
    pool: &DbPool,
    keep_missing: &[String],
    result: &mut SkillUpdateApplyResult,
) {
    apply_keep_missing_step_with_progress(pool, keep_missing, result, None).await;
}

pub(crate) async fn apply_keep_missing_step_with_progress(
    pool: &DbPool,
    keep_missing: &[String],
    result: &mut SkillUpdateApplyResult,
    tracker: Option<&UpdateCenterProgressTracker>,
) {
    if keep_missing.is_empty() {
        return;
    }
    if let Some(tracker) = tracker {
        tracker.start_step(
            UpdateCenterJobPhase::KeepMissing,
            keep_missing.first().map(String::as_str),
        );
    }
    match keep_remote_missing_central_skills_impl(pool, keep_missing).await {
        Ok(kept) => {
            let count = kept.len();
            result.kept_missing_skill_ids = kept;
            if let Some(tracker) = tracker {
                tracker.record_outcome(count, 0, 0, keep_missing.last().map(String::as_str));
            }
        }
        Err(_error) => {
            result.failures.extend(
                keep_missing
                    .iter()
                    .map(|id| SkillUpdateApplyFailure::new("keep_missing", id)),
            );
            if let Some(tracker) = tracker {
                tracker.record_outcome(0, keep_missing.len(), 0, None);
            }
        }
    }
}

/// 步骤2：delete_missing 解耦版（兼容无进度调用）。
#[cfg(test)]
pub(crate) async fn apply_delete_missing_step(
    pool: &DbPool,
    active_target: &ActiveTarget,
    delete_missing: &[BatchDeleteCentralSkillRequest],
    result: &mut SkillUpdateApplyResult,
) {
    let _ = apply_delete_missing_step_with_progress(
        pool,
        active_target,
        delete_missing,
        result,
        None,
        None,
    )
    .await;
}

pub(crate) async fn apply_delete_missing_step_with_progress(
    pool: &DbPool,
    active_target: &ActiveTarget,
    delete_missing: &[BatchDeleteCentralSkillRequest],
    result: &mut SkillUpdateApplyResult,
    cancel: Option<&AtomicBool>,
    tracker: Option<&UpdateCenterProgressTracker>,
) -> bool {
    if delete_missing.is_empty() {
        return false;
    }
    if let Some(tracker) = tracker {
        tracker.start_step(
            UpdateCenterJobPhase::DeleteMissing,
            delete_missing.first().map(|item| item.skill_id.as_str()),
        );
    }
    let progress_cb = |skill_id: &str, outcome: Option<bool>| {
        if let Some(tracker) = tracker {
            match outcome {
                None => tracker.set_current_item(Some(skill_id)),
                Some(true) => tracker.record_outcome(1, 0, 0, Some(skill_id)),
                Some(false) => tracker.record_outcome(0, 1, 0, Some(skill_id)),
            }
        }
    };
    let delete_outcome = central_skills::delete_central_skills_for_target_cancellable(
        pool,
        active_target,
        delete_missing,
        cancel,
        tracker.map(|_| &progress_cb as &_),
    )
    .await;
    match delete_outcome {
        Ok((batch, cancelled)) => {
            for ok in batch.succeeded {
                result.deleted_skill_ids.push(ok.skill_id);
            }
            for failure in batch.failed {
                result
                    .failures
                    .push(SkillUpdateApplyFailure::from_central_delete(failure));
            }
            cancelled
        }
        Err(error) => {
            let failure = SkillUpdateApplyFailure::from_central_delete_error("batch", error);
            let mut seen = HashSet::new();
            result.failures.extend(
                delete_missing
                    .iter()
                    .filter(|item| seen.insert(&item.skill_id))
                    .map(|item| SkillUpdateApplyFailure {
                        identifier: super::safe_logical_identifier(item.skill_id.clone()),
                        ..failure.clone()
                    }),
            );
            if let Some(tracker) = tracker {
                tracker.record_outcome(0, delete_missing.len(), 0, None);
            }
            false
        }
    }
}

/// 步骤3a：skip_additions 解耦版（兼容无进度调用）。
#[cfg(test)]
pub(crate) async fn apply_skip_addition_step(
    pool: &DbPool,
    skip_additions: Vec<CentralRepositoryAdditionSkipRequest>,
    result: &mut SkillUpdateApplyResult,
) {
    let _ = apply_skip_addition_step_with_progress(pool, skip_additions, result, None, None).await;
}

pub(crate) async fn apply_skip_addition_step_with_progress(
    pool: &DbPool,
    skip_additions: Vec<CentralRepositoryAdditionSkipRequest>,
    result: &mut SkillUpdateApplyResult,
    cancel: Option<&AtomicBool>,
    tracker: Option<&UpdateCenterProgressTracker>,
) -> bool {
    if skip_additions.is_empty() {
        return false;
    }
    if let Some(tracker) = tracker {
        tracker.start_step(
            UpdateCenterJobPhase::SkipAdditions,
            skip_additions.first().map(|req| req.skill_id.as_str()),
        );
    }
    for request in skip_additions {
        if cancel.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
            return true;
        }
        let label = request.skill_id.clone();
        if let Some(tracker) = tracker {
            tracker.set_current_item(Some(&label));
        }
        let source_path = match normalize_repo_path(&request.source_path) {
            Ok(p) => p,
            Err(_error) => {
                result.failures.push(SkillUpdateApplyFailure::new(
                    "skip_addition",
                    request.repository_id,
                ));
                if let Some(tracker) = tracker {
                    tracker.record_outcome(0, 1, 0, Some(&label));
                }
                continue;
            }
        };
        match repositories_repo::upsert_skill_repository_sync_skip(
            pool,
            &request.repository_id,
            &source_path,
            &request.skill_id,
            &request.skill_name,
        )
        .await
        {
            Ok(saved) => {
                // pending_additions 已落 skip，删除 pending 行
                let _ = pending_additions_repo::delete_pending_addition(
                    pool,
                    &saved.repository_id,
                    &saved.source_path,
                )
                .await;
                result
                    .skipped_additions
                    .push(format!("{}::{}", saved.repository_id, saved.source_path));
                if let Some(tracker) = tracker {
                    tracker.record_outcome(0, 0, 1, Some(&label));
                }
            }
            Err(_error) => {
                result.failures.push(SkillUpdateApplyFailure::new(
                    "skip_addition",
                    request.repository_id,
                ));
                if let Some(tracker) = tracker {
                    tracker.record_outcome(0, 1, 0, Some(&label));
                }
            }
        }
    }
    false
}

/// 步骤3b：unskip_additions 解耦版（兼容无进度调用）。
#[cfg(test)]
pub(crate) async fn apply_unskip_addition_step(
    pool: &DbPool,
    unskip_additions: Vec<CentralRepositoryAdditionUnskipRequest>,
    result: &mut SkillUpdateApplyResult,
) {
    let _ =
        apply_unskip_addition_step_with_progress(pool, unskip_additions, result, None, None).await;
}

pub(crate) async fn apply_unskip_addition_step_with_progress(
    pool: &DbPool,
    unskip_additions: Vec<CentralRepositoryAdditionUnskipRequest>,
    result: &mut SkillUpdateApplyResult,
    cancel: Option<&AtomicBool>,
    tracker: Option<&UpdateCenterProgressTracker>,
) -> bool {
    if unskip_additions.is_empty() {
        return false;
    }
    if let Some(tracker) = tracker {
        tracker.start_step(
            UpdateCenterJobPhase::UnskipAdditions,
            unskip_additions
                .first()
                .map(|req| req.repository_id.as_str()),
        );
    }
    for request in unskip_additions {
        if cancel.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
            return true;
        }
        let label = request.repository_id.clone();
        if let Some(tracker) = tracker {
            tracker.set_current_item(Some(&label));
        }
        let source_path = match normalize_repo_path(&request.source_path) {
            Ok(p) => p,
            Err(_error) => {
                result.failures.push(SkillUpdateApplyFailure::new(
                    "unskip_addition",
                    request.repository_id,
                ));
                if let Some(tracker) = tracker {
                    tracker.record_outcome(0, 1, 0, Some(&label));
                }
                continue;
            }
        };
        match repositories_repo::delete_skill_repository_sync_skip(
            pool,
            &request.repository_id,
            &source_path,
        )
        .await
        {
            Ok(_) => {
                result
                    .unskipped_additions
                    .push(format!("{}::{}", request.repository_id, source_path));
                if let Some(tracker) = tracker {
                    tracker.record_outcome(1, 0, 0, Some(&label));
                }
            }
            Err(_error) => {
                result.failures.push(SkillUpdateApplyFailure::new(
                    "unskip_addition",
                    request.repository_id,
                ));
                if let Some(tracker) = tracker {
                    tracker.record_outcome(0, 1, 0, Some(&label));
                }
            }
        }
    }
    false
}

/// 步骤6：remove_platform_duplicates 解耦版（兼容无进度调用）。
#[cfg(test)]
pub(crate) async fn apply_remove_platform_duplicates_step(
    pool: &DbPool,
    removals: Vec<PlatformDuplicateRemoval>,
    result: &mut SkillUpdateApplyResult,
    allowed_agent_ids: Option<&HashSet<String>>,
) {
    let _ = apply_remove_platform_duplicates_step_with_progress(
        pool,
        removals,
        result,
        allowed_agent_ids,
        None,
        None,
    )
    .await;
}

pub(crate) async fn apply_remove_platform_duplicates_step_with_progress(
    pool: &DbPool,
    removals: Vec<PlatformDuplicateRemoval>,
    result: &mut SkillUpdateApplyResult,
    allowed_agent_ids: Option<&HashSet<String>>,
    cancel: Option<&AtomicBool>,
    tracker: Option<&UpdateCenterProgressTracker>,
) -> bool {
    if removals.is_empty() {
        return false;
    }
    if let Some(tracker) = tracker {
        let first = removals
            .first()
            .map(|item| format!("{}::{}", item.agent_id, item.skill_id));
        tracker.start_step(UpdateCenterJobPhase::RemovingDuplicates, first.as_deref());
    }
    for removal in removals {
        if cancel.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
            return true;
        }
        let label = format!("{}::{}", removal.agent_id, removal.skill_id);
        let path_count = removal.paths.len().max(1);
        if !is_agent_allowed(&removal.agent_id, allowed_agent_ids) {
            result.failures.extend(std::iter::repeat_n(
                SkillUpdateApplyFailure::new("remove_platform_duplicate", label.clone()),
                path_count,
            ));
            if let Some(tracker) = tracker {
                tracker.record_outcome(0, path_count, 0, Some(&label));
            }
            continue;
        }
        let observations =
            match observations_repo::get_agent_skill_observations(pool, &removal.agent_id).await {
                Ok(rows) => rows,
                Err(_error) => {
                    result.failures.extend(std::iter::repeat_n(
                        SkillUpdateApplyFailure::new("remove_platform_duplicate", label.clone()),
                        path_count,
                    ));
                    if let Some(tracker) = tracker {
                        tracker.record_outcome(0, path_count, 0, Some(&label));
                    }
                    continue;
                }
            };
        let obs_by_path = observations
            .into_iter()
            .filter(|o| o.skill_id == removal.skill_id)
            .map(|o| (o.dir_path.clone(), o))
            .collect::<HashMap<_, _>>();

        for path in removal.paths {
            if cancel.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
                return true;
            }
            if let Some(tracker) = tracker {
                tracker.set_current_item(Some(&label));
            }
            let row_id = (removal.agent_id == "claude-code")
                .then(|| obs_by_path.get(&path).map(|o| o.row_id.clone()))
                .flatten();
            match uninstall_skill(
                pool,
                &InstallTransport::Local,
                &removal.skill_id,
                &removal.agent_id,
                row_id.as_deref(),
            )
            .await
            {
                Ok(()) => {
                    result.removed_platform_duplicate_paths.push(path);
                    if let Some(tracker) = tracker {
                        tracker.record_outcome(1, 0, 0, Some(&label));
                    }
                }
                Err(error) => {
                    result
                        .failures
                        .push(SkillUpdateApplyFailure::from_central_error(
                            "remove_platform_duplicate",
                            label.clone(),
                            CentralUpdateFailurePhase::DecisionApply,
                            CentralUpdatesError::Installation(error),
                        ));
                    if let Some(tracker) = tracker {
                        tracker.record_outcome(0, 1, 0, Some(&label));
                    }
                }
            }
        }
    }
    false
}

pub(super) fn is_agent_allowed(
    agent_id: &str,
    allowed_agent_ids: Option<&HashSet<String>>,
) -> bool {
    allowed_agent_ids.is_none_or(|ids| ids.contains(agent_id))
}
