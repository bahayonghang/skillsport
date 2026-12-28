use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;

use crate::db::repos::agents_repo;
use crate::db::repos::installations_repo;
use crate::db::{Agent, DbPool};
use crate::services::central_mutation::acquire_target_mutation_guard;
use crate::services::central_updates::CentralUpdatesError;
use crate::targets::{connect_remote_target, ActiveTarget, ConnectedRemoteTarget};

use super::super::apply_steps::is_agent_allowed;
use super::super::progress::{UpdateCenterJobPhase, UpdateCenterProgressTracker};
use super::super::{DeletedPlatformCopyRemoval, SkillUpdateApplyFailure, SkillUpdateApplyResult};
use super::fs::ensure_remote_child_path;
use super::{
    ensure_central_still_missing, is_leftover_cancel_requested, leftover_guard_timeout,
    push_leftover_failure, LEFTOVER_LOCK_OPERATION,
};

pub(crate) const REMOTE_LEFTOVER_DELETE_CHUNK_SIZE: usize = 256;

pub(crate) const REMOTE_LEFTOVER_DELETE_SCRIPT: &str = r#"set -u
index=0
for path in "$@"; do
  if [ ! -e "$path" ] && [ ! -L "$path" ]; then
    printf 'MISSING\t%d\n' "$index"
  elif rm -rf -- "$path"; then
    printf 'OK\t%d\n' "$index"
  else
    printf 'ERR\t%d\n' "$index"
  fi
  index=$((index + 1))
done
"#;

#[derive(Clone, Debug)]
struct RemoteLeftoverRequest {
    agent_id: String,
    skill_id: String,
    requested_path: String,
}

#[derive(Debug, Default)]
struct RemoteLeftoverPlan {
    unique_paths: Vec<String>,
    requests_by_path: HashMap<String, Vec<RemoteLeftoverRequest>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RemoteLeftoverPathStatus {
    Ok,
    Missing,
    Err,
}

pub(super) async fn apply_remove_deleted_platform_copies_remote(
    pool: &DbPool,
    active_target: &ActiveTarget,
    removals: Vec<DeletedPlatformCopyRemoval>,
    result: &mut SkillUpdateApplyResult,
    allowed_agent_ids: Option<&HashSet<String>>,
    cancel: Option<&AtomicBool>,
    tracker: Option<&UpdateCenterProgressTracker>,
) -> bool {
    let failures_before = result.failures.len();
    let plan = plan_remote_leftover_deletes(pool, removals, allowed_agent_ids, result).await;
    let plan_failures = result.failures.len().saturating_sub(failures_before);
    if plan_failures > 0 {
        if let Some(tracker) = tracker {
            tracker.record_outcome(0, plan_failures, 0, None);
        }
    }
    if plan.unique_paths.is_empty() {
        return false;
    }
    if is_leftover_cancel_requested(cancel) {
        not_started(&plan, &plan.unique_paths, result);
        return true;
    }
    let connection = match connect_remote_target(active_target).await {
        Ok(connection) => connection,
        Err(error) => {
            let count = plan.request_count();
            fail_remote_leftover_paths_with(
                &plan,
                plan.unique_paths.iter(),
                result,
                CentralUpdatesError::Remote(error.to_string()),
            );
            if let Some(tracker) = tracker {
                tracker.record_outcome(0, count, 0, None);
            }
            return false;
        }
    };
    let _guard = match acquire_target_mutation_guard(
        active_target,
        LEFTOVER_LOCK_OPERATION,
        leftover_guard_timeout(),
    )
    .await
    {
        Ok(guard) => guard,
        Err(error) => {
            let count = plan.request_count();
            fail_remote_leftover_paths_with(
                &plan,
                plan.unique_paths.iter(),
                result,
                CentralUpdatesError::CentralMutation(error.to_string()),
            );
            if let Some(tracker) = tracker {
                tracker.record_outcome(0, count, 0, None);
            }
            return false;
        }
    };
    execute_remote_leftover_deletes(pool, &connection, plan, result, cancel, tracker).await
}

#[cfg(test)]
pub(crate) async fn apply_remove_deleted_platform_copies_on_connection(
    pool: &DbPool,
    connection: &ConnectedRemoteTarget,
    removals: Vec<DeletedPlatformCopyRemoval>,
    result: &mut SkillUpdateApplyResult,
    allowed_agent_ids: Option<&HashSet<String>>,
    cancel: Option<&AtomicBool>,
) {
    let plan = plan_remote_leftover_deletes(pool, removals, allowed_agent_ids, result).await;
    if plan.unique_paths.is_empty() {
        return;
    }
    if is_leftover_cancel_requested(cancel) {
        not_started(&plan, &plan.unique_paths, result);
        return;
    }
    let _ = execute_remote_leftover_deletes(pool, connection, plan, result, cancel, None).await;
}

async fn plan_remote_leftover_deletes(
    pool: &DbPool,
    removals: Vec<DeletedPlatformCopyRemoval>,
    allowed_agent_ids: Option<&HashSet<String>>,
    result: &mut SkillUpdateApplyResult,
) -> RemoteLeftoverPlan {
    let agents = match agents_repo::get_all_agents(pool).await {
        Ok(agents) => agents
            .into_iter()
            .map(|agent| (agent.id.clone(), agent))
            .collect::<HashMap<_, _>>(),
        Err(_error) => {
            for removal in &removals {
                result.failures.extend(std::iter::repeat_n(
                    SkillUpdateApplyFailure::new(
                        "remove_deleted_platform_copy",
                        format!("{}::{}", removal.agent_id, removal.skill_id),
                    ),
                    removal.paths.len(),
                ));
            }
            return RemoteLeftoverPlan::default();
        }
    };

    let mut central_missing = HashMap::new();
    let mut validated = Vec::new();
    for removal in removals {
        if !is_agent_allowed(&removal.agent_id, allowed_agent_ids) {
            result.failures.extend(std::iter::repeat_n(
                SkillUpdateApplyFailure::new(
                    "remove_deleted_platform_copy",
                    format!("{}::{}", removal.agent_id, removal.skill_id),
                ),
                removal.paths.len(),
            ));
            continue;
        }
        if removal.agent_id == "central" || !agents.contains_key(&removal.agent_id) {
            for _ in &removal.paths {
                let error = if removal.agent_id == "central" {
                    CentralUpdatesError::CentralAgentPlatformCopy
                } else {
                    CentralUpdatesError::AgentNotFound(removal.agent_id.clone())
                };
                push_leftover_failure(result, &removal.agent_id, &removal.skill_id, error);
            }
            continue;
        }
        let agent = &agents[&removal.agent_id];
        if let Err(error) =
            cached_central_still_missing(pool, &mut central_missing, &removal.skill_id).await
        {
            let path_count = removal.paths.len().max(1);
            for _ in 0..path_count {
                push_leftover_failure(
                    result,
                    &removal.agent_id,
                    &removal.skill_id,
                    leftover_plan_error(&error),
                );
            }
            continue;
        }
        for path in removal.paths {
            match validate_remote_leftover_path(agent, &removal.skill_id, &path) {
                Ok(normalized) => validated.push((
                    normalized,
                    RemoteLeftoverRequest {
                        agent_id: removal.agent_id.clone(),
                        skill_id: removal.skill_id.clone(),
                        requested_path: path,
                    },
                )),
                Err(error) => {
                    push_leftover_failure(result, &removal.agent_id, &removal.skill_id, error)
                }
            }
        }
    }
    group_remote_leftover_requests(validated)
}

fn validate_remote_leftover_path(
    agent: &Agent,
    skill_id: &str,
    path: &str,
) -> Result<String, CentralUpdatesError> {
    if path != crate::targets::remote_join(&agent.global_skills_dir, skill_id) {
        return Err(CentralUpdatesError::NotManagedRemoteInstallPath {
            path: path.to_string(),
            skill_id: skill_id.to_string(),
            agent_id: agent.id.clone(),
        });
    }
    ensure_remote_child_path(&agent.global_skills_dir, path, &agent.id)
}

fn group_remote_leftover_requests(
    validated: Vec<(String, RemoteLeftoverRequest)>,
) -> RemoteLeftoverPlan {
    let mut plan = RemoteLeftoverPlan::default();
    for (normalized, request) in validated {
        if !plan.requests_by_path.contains_key(&normalized) {
            plan.unique_paths.push(normalized.clone());
        }
        plan.requests_by_path
            .entry(normalized)
            .or_default()
            .push(request);
    }
    plan
}

pub(crate) fn leftover_remote_chunk_count(unique_path_count: usize) -> usize {
    unique_path_count.div_ceil(REMOTE_LEFTOVER_DELETE_CHUNK_SIZE)
}

#[tracing::instrument(
    skip_all,
    fields(
        target_kind = connection_target_kind(connection),
        removal_count = plan.request_count(),
        unique_path_count = plan.unique_paths.len(),
        remote_chunks = leftover_remote_chunk_count(plan.unique_paths.len())
    )
)]
async fn execute_remote_leftover_deletes(
    pool: &DbPool,
    connection: &ConnectedRemoteTarget,
    plan: RemoteLeftoverPlan,
    result: &mut SkillUpdateApplyResult,
    cancel: Option<&AtomicBool>,
    tracker: Option<&UpdateCenterProgressTracker>,
) -> bool {
    let total_chunks = leftover_remote_chunk_count(plan.unique_paths.len());
    let mut chunk_index = 0usize;
    let mut offset = 0;
    while offset < plan.unique_paths.len() {
        if is_leftover_cancel_requested(cancel) {
            not_started(&plan, &plan.unique_paths[offset..], result);
            return true;
        }
        chunk_index += 1;
        let end = (offset + REMOTE_LEFTOVER_DELETE_CHUNK_SIZE).min(plan.unique_paths.len());
        let chunk = &plan.unique_paths[offset..end];
        let chunk_requests: usize = chunk
            .iter()
            .map(|path| plan.requests_by_path.get(path).map_or(0, Vec::len))
            .sum();
        if let Some(tracker) = tracker {
            tracker.set_subphase(
                UpdateCenterJobPhase::RemovingLeftovers,
                None,
                Some((chunk_index, total_chunks)),
                None,
            );
        }
        let args = chunk.iter().map(String::as_str).collect::<Vec<_>>();
        let succeeded_before = result.removed_deleted_platform_copy_paths.len();
        let failed_before = result.failures.len();
        match connection
            .run_script_cancellable(REMOTE_LEFTOVER_DELETE_SCRIPT, &args, cancel)
            .await
        {
            Ok(stdout) => match parse_remote_leftover_delete_stdout(&stdout, chunk.len()) {
                Ok(statuses) => {
                    settle_remote_leftover_chunk(pool, &plan, chunk, &statuses, result).await;
                }
                Err(error) => {
                    fail_remote_leftover_paths_with(&plan, chunk.iter(), result, error);
                }
            },
            Err(crate::targets::TargetsError::ProcessCancelled(_)) => {
                fail_remote_leftover_paths_with(
                    &plan,
                    chunk.iter(),
                    result,
                    CentralUpdatesError::BatchCancelled,
                );
                not_started(&plan, &plan.unique_paths[end..], result);
                return true;
            }
            Err(error) => {
                fail_remote_leftover_paths_with(
                    &plan,
                    chunk.iter(),
                    result,
                    CentralUpdatesError::Remote(error.to_string()),
                );
            }
        }
        if let Some(tracker) = tracker {
            let ok_delta = result
                .removed_deleted_platform_copy_paths
                .len()
                .saturating_sub(succeeded_before);
            let fail_delta = result.failures.len().saturating_sub(failed_before);
            if ok_delta > 0 || fail_delta > 0 {
                tracker.record_outcome(ok_delta, fail_delta, 0, None);
            } else if chunk_requests > 0 {
                tracker.record_outcome(0, chunk_requests, 0, None);
            }
        }
        offset = end;
    }
    false
}

async fn settle_remote_leftover_chunk(
    pool: &DbPool,
    plan: &RemoteLeftoverPlan,
    chunk: &[String],
    statuses: &[RemoteLeftoverPathStatus],
    result: &mut SkillUpdateApplyResult,
) {
    for (path, status) in chunk.iter().zip(statuses) {
        let requests = plan
            .requests_by_path
            .get(path)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        match status {
            RemoteLeftoverPathStatus::Ok | RemoteLeftoverPathStatus::Missing => {
                if let Err(_error) = cleanup_remote_leftover_path(pool, path, requests).await {
                    for request in requests {
                        push_leftover_failure(
                            result,
                            &request.agent_id,
                            &request.skill_id,
                            CentralUpdatesError::LeftoverRecordCleanupFailed,
                        );
                    }
                    continue;
                }
                for request in requests {
                    result
                        .removed_deleted_platform_copy_paths
                        .push(request.requested_path.clone());
                }
            }
            RemoteLeftoverPathStatus::Err => {
                for request in requests {
                    push_leftover_failure(
                        result,
                        &request.agent_id,
                        &request.skill_id,
                        CentralUpdatesError::RemoteLeftoverDeleteFailed,
                    );
                }
            }
        }
    }
}

async fn cleanup_remote_leftover_path(
    pool: &DbPool,
    normalized_path: &str,
    requests: &[RemoteLeftoverRequest],
) -> Result<(), CentralUpdatesError> {
    let mut path_aliases = vec![normalized_path.to_string()];
    let mut payload_pairs = Vec::new();
    for request in requests {
        if !path_aliases
            .iter()
            .any(|path| path == &request.requested_path)
        {
            path_aliases.push(request.requested_path.clone());
        }
        payload_pairs.push((request.skill_id.clone(), request.agent_id.clone()));
    }
    installations_repo::delete_leftover_installations_and_observations_for_paths(
        pool,
        &path_aliases,
        &payload_pairs,
    )
    .await?;
    Ok(())
}

fn not_started(plan: &RemoteLeftoverPlan, paths: &[String], result: &mut SkillUpdateApplyResult) {
    result.cancelled = true;
    result.remainder.unstarted += paths
        .iter()
        .filter_map(|p| plan.requests_by_path.get(p))
        .map(Vec::len)
        .sum::<usize>();
}

fn fail_remote_leftover_paths_with<'a>(
    plan: &RemoteLeftoverPlan,
    paths: impl IntoIterator<Item = &'a String>,
    result: &mut SkillUpdateApplyResult,
    error: CentralUpdatesError,
) {
    for path in paths {
        if let Some(requests) = plan.requests_by_path.get(path) {
            for request in requests {
                push_leftover_failure(
                    result,
                    &request.agent_id,
                    &request.skill_id,
                    leftover_plan_error(&error),
                );
            }
        }
    }
}

fn leftover_plan_error(error: &CentralUpdatesError) -> CentralUpdatesError {
    match error {
        CentralUpdatesError::BatchCancelled => CentralUpdatesError::BatchCancelled,
        CentralUpdatesError::RemoteLeftoverDeleteFailed => {
            CentralUpdatesError::RemoteLeftoverDeleteFailed
        }
        CentralUpdatesError::RemoteLeftoverProtocol => CentralUpdatesError::RemoteLeftoverProtocol,
        CentralUpdatesError::LeftoverRecordCleanupFailed => {
            CentralUpdatesError::LeftoverRecordCleanupFailed
        }
        CentralUpdatesError::Remote(message) => CentralUpdatesError::Remote(message.clone()),
        CentralUpdatesError::CentralSkillReappeared(skill_id) => {
            CentralUpdatesError::CentralSkillReappeared(skill_id.clone())
        }
        CentralUpdatesError::CentralAgentPlatformCopy => {
            CentralUpdatesError::CentralAgentPlatformCopy
        }
        CentralUpdatesError::AgentNotFound(agent_id) => {
            CentralUpdatesError::AgentNotFound(agent_id.clone())
        }
        CentralUpdatesError::NotManagedRemoteInstallPath {
            path,
            skill_id,
            agent_id,
        } => CentralUpdatesError::NotManagedRemoteInstallPath {
            path: path.clone(),
            skill_id: skill_id.clone(),
            agent_id: agent_id.clone(),
        },
        CentralUpdatesError::PlatformRootDeletion(label) => {
            CentralUpdatesError::PlatformRootDeletion(label.clone())
        }
        CentralUpdatesError::RemoteRootDeletionScope(label) => {
            CentralUpdatesError::RemoteRootDeletionScope(label.clone())
        }
        CentralUpdatesError::RemoteRootDeletion { root, label } => {
            CentralUpdatesError::RemoteRootDeletion {
                root: root.clone(),
                label: label.clone(),
            }
        }
        CentralUpdatesError::OutsideRemoteRoot { child, root } => {
            CentralUpdatesError::OutsideRemoteRoot {
                child: child.clone(),
                root: root.clone(),
            }
        }
        CentralUpdatesError::InvalidRemotePath(path) => {
            CentralUpdatesError::InvalidRemotePath(path.clone())
        }
        CentralUpdatesError::RemotePathTraversal(path) => {
            CentralUpdatesError::RemotePathTraversal(path.clone())
        }
        CentralUpdatesError::CentralMutation(message) => {
            CentralUpdatesError::CentralMutation(message.clone())
        }
        _ => CentralUpdatesError::RemoteLeftoverDeleteFailed,
    }
}

fn connection_target_kind(connection: &ConnectedRemoteTarget) -> &'static str {
    match connection.active_target() {
        ActiveTarget::Local => "local",
        ActiveTarget::Ssh(_) => "ssh",
        ActiveTarget::Wsl(_) => "wsl",
    }
}

impl RemoteLeftoverPlan {
    fn request_count(&self) -> usize {
        self.requests_by_path.values().map(Vec::len).sum()
    }
}

async fn cached_central_still_missing(
    pool: &DbPool,
    cache: &mut HashMap<String, bool>,
    skill_id: &str,
) -> Result<(), CentralUpdatesError> {
    if let Some(&missing) = cache.get(skill_id) {
        return if missing {
            Ok(())
        } else {
            Err(CentralUpdatesError::CentralSkillReappeared(
                skill_id.to_string(),
            ))
        };
    }
    match ensure_central_still_missing(pool, skill_id).await {
        Ok(()) => {
            cache.insert(skill_id.to_string(), true);
            Ok(())
        }
        Err(CentralUpdatesError::CentralSkillReappeared(id)) => {
            cache.insert(id.clone(), false);
            Err(CentralUpdatesError::CentralSkillReappeared(id))
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn parse_remote_leftover_delete_stdout(
    stdout: &str,
    path_count: usize,
) -> Result<Vec<RemoteLeftoverPathStatus>, CentralUpdatesError> {
    let mut statuses = vec![None; path_count];
    for line in stdout.lines() {
        if line.is_empty() {
            continue;
        }
        let Some((status, index_text)) = line.split_once('\t') else {
            return Err(CentralUpdatesError::RemoteLeftoverProtocol);
        };
        if !index_text.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(CentralUpdatesError::RemoteLeftoverProtocol);
        }
        let Ok(index) = index_text.parse::<usize>() else {
            return Err(CentralUpdatesError::RemoteLeftoverProtocol);
        };
        if index >= path_count || statuses[index].is_some() {
            return Err(CentralUpdatesError::RemoteLeftoverProtocol);
        }
        statuses[index] = Some(match status {
            "OK" => RemoteLeftoverPathStatus::Ok,
            "MISSING" => RemoteLeftoverPathStatus::Missing,
            "ERR" => RemoteLeftoverPathStatus::Err,
            _ => return Err(CentralUpdatesError::RemoteLeftoverProtocol),
        });
    }
    statuses
        .into_iter()
        .map(|status| status.ok_or(CentralUpdatesError::RemoteLeftoverProtocol))
        .collect()
}
