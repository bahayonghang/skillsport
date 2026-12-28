use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::db::repos::agents_repo;
use crate::db::repos::observations_repo;
use crate::db::repos::skills_repo;
use crate::db::{Agent, DbPool};
use crate::services::central_mutation::{
    acquire_target_mutation_guard, DEFAULT_CENTRAL_MUTATION_TIMEOUT,
};
use crate::services::central_updates::{CentralUpdateFailurePhase, CentralUpdatesError};
use crate::services::installation::install::uninstall_skill_under_guard;
use crate::services::installation::InstallTransport;
use crate::targets::ActiveTarget;

use super::apply_steps::is_agent_allowed;
use super::progress::{UpdateCenterJobPhase, UpdateCenterProgressTracker};
use super::{DeletedPlatformCopyRemoval, SkillUpdateApplyFailure, SkillUpdateApplyResult};

mod fs;
mod remote;
#[cfg(test)]
mod tests;

use fs::{ensure_local_child_path, paths_equivalent_path, paths_equivalent_str};
#[cfg(test)]
pub(crate) use remote::apply_remove_deleted_platform_copies_on_connection;
use remote::apply_remove_deleted_platform_copies_remote;
#[cfg(test)]
pub(crate) use remote::{
    leftover_remote_chunk_count, parse_remote_leftover_delete_stdout, RemoteLeftoverPathStatus,
    REMOTE_LEFTOVER_DELETE_CHUNK_SIZE, REMOTE_LEFTOVER_DELETE_SCRIPT,
};

const LEFTOVER_LOCK_OPERATION: &str = "remove leftover platform copies";

#[cfg(test)]
thread_local! {
    static LEFTOVER_GUARD_TIMEOUT: std::cell::Cell<Option<Duration>> =
        const { std::cell::Cell::new(None) };
}

fn leftover_guard_timeout() -> Duration {
    #[cfg(test)]
    {
        if let Some(timeout) = LEFTOVER_GUARD_TIMEOUT.with(|cell| cell.get()) {
            return timeout;
        }
    }
    DEFAULT_CENTRAL_MUTATION_TIMEOUT
}

#[cfg(test)]
pub(crate) fn set_leftover_guard_timeout(timeout: Option<Duration>) {
    LEFTOVER_GUARD_TIMEOUT.with(|cell| cell.set(timeout));
}

/// 步骤7：remove_deleted_platform_copies 解耦版（兼容无进度调用）。
#[cfg(test)]
pub(crate) async fn apply_remove_deleted_platform_copies_step(
    pool: &DbPool,
    active_target: &ActiveTarget,
    removals: Vec<DeletedPlatformCopyRemoval>,
    result: &mut SkillUpdateApplyResult,
    allowed_agent_ids: Option<&HashSet<String>>,
    cancel: Option<&AtomicBool>,
) {
    let _ = apply_remove_deleted_platform_copies_step_with_progress(
        pool,
        active_target,
        removals,
        result,
        allowed_agent_ids,
        cancel,
        None,
    )
    .await;
}

pub(crate) async fn apply_remove_deleted_platform_copies_step_with_progress(
    pool: &DbPool,
    active_target: &ActiveTarget,
    removals: Vec<DeletedPlatformCopyRemoval>,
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
        tracker.start_step(UpdateCenterJobPhase::RemovingLeftovers, first.as_deref());
    }
    match active_target {
        ActiveTarget::Local => {
            apply_remove_deleted_platform_copies_local(
                pool,
                removals,
                result,
                allowed_agent_ids,
                cancel,
                tracker,
            )
            .await
        }
        ActiveTarget::Ssh(_) | ActiveTarget::Wsl(_) => {
            apply_remove_deleted_platform_copies_remote(
                pool,
                active_target,
                removals,
                result,
                allowed_agent_ids,
                cancel,
                tracker,
            )
            .await
        }
    }
}

async fn apply_remove_deleted_platform_copies_local(
    pool: &DbPool,
    removals: Vec<DeletedPlatformCopyRemoval>,
    result: &mut SkillUpdateApplyResult,
    allowed_agent_ids: Option<&HashSet<String>>,
    cancel: Option<&AtomicBool>,
    tracker: Option<&UpdateCenterProgressTracker>,
) -> bool {
    if removals.is_empty() {
        return false;
    }
    let _guard = match acquire_target_mutation_guard(
        &ActiveTarget::Local,
        LEFTOVER_LOCK_OPERATION,
        leftover_guard_timeout(),
    )
    .await
    {
        Ok(guard) => guard,
        Err(error) => {
            let mut failed_paths = 0usize;
            for removal in &removals {
                for _ in &removal.paths {
                    push_leftover_lock_failure(
                        result,
                        &removal.agent_id,
                        &removal.skill_id,
                        &error,
                    );
                }
                failed_paths += removal.paths.len().max(1);
            }
            if let Some(tracker) = tracker {
                tracker.record_outcome(0, failed_paths, 0, None);
            }
            return false;
        }
    };
    for removal in removals {
        if is_leftover_cancel_requested(cancel) {
            return true;
        }
        let label = format!("{}::{}", removal.agent_id, removal.skill_id);
        let path_count = removal.paths.len().max(1);
        if !is_agent_allowed(&removal.agent_id, allowed_agent_ids) {
            result.failures.extend(std::iter::repeat_n(
                SkillUpdateApplyFailure::new("remove_deleted_platform_copy", label.clone()),
                path_count,
            ));
            if let Some(tracker) = tracker {
                tracker.record_outcome(0, path_count, 0, Some(&label));
            }
            continue;
        }
        for path in &removal.paths {
            if is_leftover_cancel_requested(cancel) {
                return true;
            }
            if let Some(tracker) = tracker {
                tracker.set_current_item(Some(&label));
            }
            match remove_deleted_platform_copy_local_item(pool, &removal, path).await {
                Ok(()) => {
                    result
                        .removed_deleted_platform_copy_paths
                        .push(path.clone());
                    if let Some(tracker) = tracker {
                        tracker.record_outcome(1, 0, 0, Some(&label));
                    }
                }
                Err(error) => {
                    push_leftover_failure(result, &removal.agent_id, &removal.skill_id, error);
                    if let Some(tracker) = tracker {
                        tracker.record_outcome(0, 1, 0, Some(&label));
                    }
                }
            }
        }
    }
    false
}

fn is_leftover_cancel_requested(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::SeqCst))
}

fn push_leftover_failure(
    result: &mut SkillUpdateApplyResult,
    agent_id: &str,
    skill_id: &str,
    error: CentralUpdatesError,
) {
    result
        .failures
        .push(SkillUpdateApplyFailure::from_central_error(
            "remove_deleted_platform_copy",
            format!("{agent_id}::{skill_id}"),
            CentralUpdateFailurePhase::DecisionApply,
            error,
        ));
}

fn push_leftover_lock_failure(
    result: &mut SkillUpdateApplyResult,
    agent_id: &str,
    skill_id: &str,
    error: &crate::services::central_mutation::CentralMutationError,
) {
    result
        .failures
        .push(SkillUpdateApplyFailure::from_central_error(
            "remove_deleted_platform_copy",
            format!("{agent_id}::{skill_id}"),
            CentralUpdateFailurePhase::MutationLock,
            CentralUpdatesError::CentralMutation(error.to_string()),
        ));
}

async fn remove_deleted_platform_copy_local_item(
    pool: &DbPool,
    removal: &DeletedPlatformCopyRemoval,
    path: &str,
) -> Result<(), CentralUpdatesError> {
    ensure_central_still_missing(pool, &removal.skill_id).await?;
    let agent = agents_repo::get_agent_by_id(pool, &removal.agent_id)
        .await?
        .ok_or_else(|| CentralUpdatesError::AgentNotFound(removal.agent_id.clone()))?;
    if removal.agent_id == "central" {
        return Err(CentralUpdatesError::CentralAgentPlatformCopy);
    }
    remove_deleted_platform_copy_local(pool, &agent, removal, path).await
}

async fn ensure_central_still_missing(
    pool: &DbPool,
    skill_id: &str,
) -> Result<(), CentralUpdatesError> {
    if skills_repo::get_central_skills_by_ids(pool, &[skill_id.to_string()])
        .await?
        .is_empty()
    {
        Ok(())
    } else {
        Err(CentralUpdatesError::CentralSkillReappeared(
            skill_id.to_string(),
        ))
    }
}

async fn remove_deleted_platform_copy_local(
    pool: &DbPool,
    agent: &Agent,
    removal: &DeletedPlatformCopyRemoval,
    path: &str,
) -> Result<(), CentralUpdatesError> {
    let root = Path::new(&agent.global_skills_dir);
    let target = Path::new(path);
    ensure_local_child_path(root, target, &removal.agent_id)?;

    if removal.agent_id == "claude-code" {
        let observations =
            observations_repo::get_agent_skill_observations(pool, &removal.agent_id).await?;
        if let Some(obs) = observations.iter().find(|obs| {
            obs.skill_id == removal.skill_id && paths_equivalent_str(&obs.dir_path, path)
        }) {
            if obs.is_read_only || obs.source_kind == "plugin" {
                return Err(CentralUpdatesError::ReadOnlyPluginCopy);
            }
            uninstall_skill_under_guard(
                pool,
                &InstallTransport::Local,
                &removal.skill_id,
                &removal.agent_id,
                Some(&obs.row_id),
            )
            .await?;
            return Ok(());
        }
    }

    let expected = root.join(&removal.skill_id);
    if !paths_equivalent_path(&expected, target) {
        return Err(CentralUpdatesError::NotManagedInstallPath {
            path: path.to_string(),
            skill_id: removal.skill_id.clone(),
            agent_id: removal.agent_id.clone(),
        });
    }

    uninstall_skill_under_guard(
        pool,
        &InstallTransport::Local,
        &removal.skill_id,
        &removal.agent_id,
        None,
    )
    .await?;
    Ok(())
}
