//! Tauri IPC shells for the Skill Update Inventory (Update Center panel).
//!
//! Business logic lives in `crate::services::central_updates::inventory`.
//! This module keeps the existing command names and payload shapes stable
//! while translating `State<AppState>` into service inputs.

use crate::events::EventSink;
use crate::OperationRunner;
use std::sync::Arc;

use crate::ipc_error::{public_message_for_code, IpcError, REVIEWED_IPC_ERROR_CODES};
use crate::observability::{
    OperationBatchId, OperationContext, OperationDefinition, OperationPhase, OperationTarget,
    OperationTargetKind, ReviewedDiagnostic, ReviewedFailure, SafeDetailKey, SafeOperationResult,
};
use crate::services::central_updates::inventory::{
    apply_skill_update_decisions_with_progress, clear_skill_update_inventory_impl,
    force_mirror_central_repositories_with_progress, force_update_central_skills_with_progress,
    get_skill_update_inventory_impl_scoped, inventory_progress_reporter,
    refresh_skill_update_inventory_impl, retry_failed_repositories_impl,
    scan_deleted_platform_copies_for_target, scan_platform_duplicate_skills_with_pool,
    update_center_progress_sink, DeletedPlatformCopyGroup, ForceRepositoryMirrorRequest,
    ForceRepositoryMirrorResult, ForceSkillUpdateRequest, ForceSkillUpdateResult, MirrorMode,
    MirrorOutcome, MirrorPlan, PlatformDuplicateGroup, SkillRefreshMode, SkillRefreshScope,
    SkillUpdateApplyResult, SkillUpdateDecisions, SkillUpdateInventory,
};
use crate::services::central_updates::{CentralFs, CentralUpdatesError, SnapshotCachePolicy};
use crate::services::github_import;
use crate::targets::ActiveTarget;
use crate::AppState;

#[path = "skill_update_inventory_refresh_log.rs"]
mod refresh_log;

fn audit_target(target: &ActiveTarget) -> (OperationTargetKind, OperationTarget) {
    match target {
        ActiveTarget::Local => (OperationTargetKind::Local, OperationTarget::local()),
        ActiveTarget::Ssh(target) => (
            OperationTargetKind::Ssh,
            OperationTarget::new(OperationTargetKind::Ssh, &target.id),
        ),
        ActiveTarget::Wsl(target) => (
            OperationTargetKind::Wsl,
            OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        ),
    }
}

fn reviewed_failure(
    error: IpcError,
    category: &'static str,
    phase: OperationPhase,
) -> ReviewedFailure {
    let code = REVIEWED_IPC_ERROR_CODES
        .iter()
        .copied()
        .find(|code| *code == error.safe_code())
        .unwrap_or("internal.unexpected");
    let message = public_message_for_code(code)
        .unwrap_or("The operation failed. See runtime logs for details.");
    ReviewedFailure::new(ReviewedDiagnostic::new(
        code,
        category,
        phase,
        message,
        error.retryable,
    ))
}

fn unexpected_failure(
    definition: OperationDefinition,
    error: impl Into<IpcError>,
) -> ReviewedFailure {
    reviewed_failure(
        error.into(),
        definition.category().as_str(),
        definition.default_phase(),
    )
}

fn central_failure(definition: OperationDefinition, error: CentralUpdatesError) -> ReviewedFailure {
    let category = error.diagnostic_category();
    let phase = error
        .reviewed_operation_failure()
        .map(|(_, phase)| reviewed_phase(phase))
        .unwrap_or(definition.default_phase());
    reviewed_failure(IpcError::from(error.to_ipc_error()), category, phase)
}

fn reviewed_phase(phase: &str) -> OperationPhase {
    match phase {
        "repository_snapshot" | "refresh" => OperationPhase::Network,
        "inventory_persistence" => OperationPhase::Database,
        "decision_apply" => OperationPhase::Filesystem,
        _ => OperationPhase::Command,
    }
}

fn apply_success_count(result: &SkillUpdateApplyResult) -> usize {
    result.updated_skill_ids.len()
        + result.kept_missing_skill_ids.len()
        + result.deleted_skill_ids.len()
        + result.imported_skill_ids.len()
        + result.skipped_additions.len()
        + result.unskipped_additions.len()
        + result.removed_platform_duplicate_paths.len()
        + result.removed_deleted_platform_copy_paths.len()
}

fn apply_result(result: &SkillUpdateApplyResult) -> SafeOperationResult {
    let succeeded = apply_success_count(result) as u64;
    let failed = result.failures.len() as u64;
    let safe = if result.cancelled {
        SafeOperationResult::cancelled("Skill update decisions cancelled.")
    } else if failed == 0 {
        SafeOperationResult::succeeded("Skill update decisions applied.")
    } else if succeeded == 0 {
        SafeOperationResult::partial("Skill update decisions could not be applied.")
    } else {
        SafeOperationResult::partial("Skill update decisions completed with failures.")
    };
    safe.count(SafeDetailKey::SucceededCount, succeeded)
        .count(SafeDetailKey::FailedCount, failed)
}

fn force_update_result(result: &ForceSkillUpdateResult) -> SafeOperationResult {
    let safe = if result.cancelled {
        SafeOperationResult::cancelled("Central skills force-update cancelled.")
    } else if result.failed.is_empty() {
        SafeOperationResult::succeeded("Central skills force-updated.")
    } else {
        SafeOperationResult::partial("Central skills force-update completed with failures.")
    };
    safe.count(
        SafeDetailKey::SucceededCount,
        result.overwritten.len() as u64,
    )
    .count(SafeDetailKey::SkippedCount, result.skipped.len() as u64)
    .count(SafeDetailKey::FailedCount, result.failed.len() as u64)
}

fn force_mirror_result(result: &ForceRepositoryMirrorResult) -> SafeOperationResult {
    let succeeded =
        result.overwritten.len() + result.imported.len() + result.deleted.succeeded.len();
    let failed =
        result.deleted.failed.len() + result.failed_repositories.len() + result.failed_items.len();
    let safe = if result.cancelled {
        SafeOperationResult::cancelled("Central repository mirror cancelled.")
    } else if failed == 0 {
        SafeOperationResult::succeeded("Central repositories force-mirrored.")
    } else {
        SafeOperationResult::partial("Central repository mirror completed with failures.")
    };
    safe.count(SafeDetailKey::SucceededCount, succeeded as u64)
        .count(SafeDetailKey::SkippedCount, result.skipped.len() as u64)
        .count(SafeDetailKey::FailedCount, failed as u64)
}

pub async fn refresh_skill_update_inventory(
    events: Arc<dyn EventSink>,
    state: &AppState,
    scope: SkillRefreshScope,
    operation_id: String,
) -> crate::ipc_error::IpcResult<SkillUpdateInventory> {
    crate::ipc_boundary!(
        "refresh_skill_update_inventory",
        async move {
            let request_context = state.resolve_target_context().await?;
            let active_target = request_context.target().clone();
            let pool = request_context.db().clone();
            let (_, target) = audit_target(&active_target);
            // Only the Local target consults this machine's Skills CLI lock
            // when excluding CLI-owned skills from leftover buckets.
            let cli_lock_protect =
                crate::services::skills_cli::SkillsCliTransport::uses_local_cli_lock(
                    &active_target,
                );
            let definition = OperationRunner::definition("refresh_skill_update_inventory");
            let batch_id = OperationBatchId::parse(&operation_id).unwrap_or_default();
            let progress = inventory_progress_reporter(Arc::clone(&events), operation_id);
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(target).batch(batch_id),
                    |result| {
                        refresh_log::inventory_operation_result(
                            refresh_log::REFRESH_RUNTIME_ACTION,
                            result,
                            "Skill update inventory refreshed.",
                        )
                    },
                    || async {
                        let fs = CentralFs::from_active_target(active_target)
                            .await
                            .map_err(|error| unexpected_failure(definition, error.to_string()))?;
                        let auth = github_import::github_direct_auth_from_secret_store(
                            &state.db,
                            state.secrets.as_ref(),
                        )
                        .await
                        .map_err(|error| {
                            unexpected_failure(definition, IpcError::from(error.to_ipc_error()))
                        })?;
                        let client = github_import::github_client()
                            .map_err(|error| unexpected_failure(definition, error.to_string()))?;
                        refresh_skill_update_inventory_impl(
                            &pool,
                            &fs,
                            auth.as_deref(),
                            &client,
                            &state.central_update_snapshots,
                            scope,
                            Some(progress),
                            cli_lock_protect,
                        )
                        .await
                        .map_err(|error| central_failure(definition, error))
                    },
                )
                .await
        }
        .await
    )
}

/// Re-check only the given repositories and merge the result into the
/// inventory stored for `scope`. `mode_override` lets a failed row that needs a
/// keep-or-delete decision be re-checked in incremental mode without changing
/// the panel's own mode.
pub async fn retry_failed_update_repositories(
    events: Arc<dyn EventSink>,
    state: &AppState,
    scope: SkillRefreshScope,
    repository_ids: Vec<String>,
    mode_override: Option<SkillRefreshMode>,
    operation_id: String,
) -> crate::ipc_error::IpcResult<SkillUpdateInventory> {
    crate::ipc_boundary!(
        "retry_failed_update_repositories",
        async move {
            let request_context = state.resolve_target_context().await?;
            let active_target = request_context.target().clone();
            let pool = request_context.db().clone();
            let (_, target) = audit_target(&active_target);
            let cli_lock_protect =
                crate::services::skills_cli::SkillsCliTransport::uses_local_cli_lock(
                    &active_target,
                );
            let definition = OperationRunner::definition("retry_failed_update_repositories");
            let batch_id = OperationBatchId::parse(&operation_id).unwrap_or_default();
            let progress = inventory_progress_reporter(Arc::clone(&events), operation_id);
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(target).batch(batch_id),
                    |result| {
                        refresh_log::inventory_operation_result(
                            refresh_log::RETRY_RUNTIME_ACTION,
                            result,
                            "Failed update repositories retried.",
                        )
                    },
                    || async {
                        let fs = CentralFs::from_active_target(active_target)
                            .await
                            .map_err(|error| unexpected_failure(definition, error.to_string()))?;
                        let auth = github_import::github_direct_auth_from_secret_store(
                            &state.db,
                            state.secrets.as_ref(),
                        )
                        .await
                        .map_err(|error| {
                            unexpected_failure(definition, IpcError::from(error.to_ipc_error()))
                        })?;
                        let client = github_import::github_client()
                            .map_err(|error| unexpected_failure(definition, error.to_string()))?;
                        retry_failed_repositories_impl(
                            &pool,
                            &fs,
                            auth.as_deref(),
                            &client,
                            &state.central_update_snapshots,
                            scope,
                            repository_ids,
                            mode_override,
                            Some(progress),
                            cli_lock_protect,
                        )
                        .await
                        .map_err(|error| central_failure(definition, error))
                    },
                )
                .await
        }
        .await
    )
}

pub async fn get_skill_update_inventory(
    state: &AppState,
    scope: Option<SkillRefreshScope>,
) -> crate::ipc_error::IpcResult<SkillUpdateInventory> {
    crate::ipc_boundary!(
        "get_skill_update_inventory",
        async move {
            let request_context = state.resolve_target_context().await?;
            let active_target = request_context.target().clone();
            let pool = request_context.db().clone();
            let cli_lock_protect =
                crate::services::skills_cli::SkillsCliTransport::uses_local_cli_lock(
                    &active_target,
                );
            get_skill_update_inventory_impl_scoped(&pool, scope, cli_lock_protect)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

pub async fn clear_skill_update_inventory(
    state: &AppState,
    scope: Option<SkillRefreshScope>,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary!(
        "clear_skill_update_inventory",
        async move {
            let request_context = state.resolve_target_context().await?;
            let (_, target) = audit_target(request_context.target());
            let pool = request_context.db().clone();
            let definition = OperationRunner::definition("clear_skill_update_inventory");
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(target),
                    |_| SafeOperationResult::succeeded("Skill update inventory cleared."),
                    || async {
                        clear_skill_update_inventory_impl(&pool, scope)
                            .await
                            .map_err(|error| central_failure(definition, error))
                    },
                )
                .await
        }
        .await
    )
}

pub async fn apply_skill_update_decisions(
    events: Arc<dyn EventSink>,
    state: &AppState,
    job_id: String,
    decisions: SkillUpdateDecisions,
) -> crate::ipc_error::IpcResult<SkillUpdateApplyResult> {
    crate::ipc_boundary!(
        "apply_skill_update_decisions",
        async move {
            let request_context = state.resolve_target_context().await?;
            let active_target = request_context.target().clone();
            let pool = request_context.db().clone();
            let (_, target) = audit_target(&active_target);
            let definition = OperationRunner::definition("apply_skill_update_decisions");
            let batch_id = OperationBatchId::parse(&job_id).unwrap_or_default();
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(target).batch(batch_id),
                    apply_result,
                    || async {
                        let lease = state
                            .central_update_jobs
                            .acquire(&job_id)
                            .map_err(|error| unexpected_failure(definition, error.to_string()))?;
                        let fs = CentralFs::from_active_target(active_target.clone())
                            .await
                            .map_err(|error| unexpected_failure(definition, error.to_string()))?;
                        let auth = github_import::github_direct_auth_from_secret_store(
                            &state.db,
                            state.secrets.as_ref(),
                        )
                        .await
                        .map_err(|error| {
                            unexpected_failure(definition, IpcError::from(error.to_ipc_error()))
                        })?;
                        let client = github_import::github_client()
                            .map_err(|error| unexpected_failure(definition, error.to_string()))?;
                        let progress_sink = update_center_progress_sink(Arc::clone(&events));
                        apply_skill_update_decisions_with_progress(
                            Some(events.as_ref()),
                            lease.job_id(),
                            &pool,
                            &active_target,
                            &fs,
                            lease.cancel_flag(),
                            auth.as_deref(),
                            &client,
                            &state.central_update_snapshots,
                            decisions,
                            Some(progress_sink),
                        )
                        .await
                        .map_err(|error| central_failure(definition, error))
                    },
                )
                .await
        }
        .await
    )
}

pub async fn force_update_central_skills(
    events: Arc<dyn EventSink>,
    state: &AppState,
    job_id: String,
    request: ForceSkillUpdateRequest,
) -> crate::ipc_error::IpcResult<ForceSkillUpdateResult> {
    crate::ipc_boundary!(
        "force_update_central_skills",
        async move {
            let request_context = state.resolve_target_context().await?;
            let active_target = request_context.target().clone();
            let pool = request_context.db().clone();
            let (_, target) = audit_target(&active_target);
            let definition = OperationRunner::definition("force_update_central_skills");
            let batch_id = OperationBatchId::parse(&job_id).unwrap_or_default();
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(target).batch(batch_id),
                    force_update_result,
                    || async {
                        let lease = state
                            .central_update_jobs
                            .acquire(&job_id)
                            .map_err(|error| unexpected_failure(definition, error.to_string()))?;
                        let fs = CentralFs::from_active_target(active_target)
                            .await
                            .map_err(|error| unexpected_failure(definition, error.to_string()))?;
                        let auth = github_import::github_direct_auth_from_secret_store(
                            &state.db,
                            state.secrets.as_ref(),
                        )
                        .await
                        .map_err(|error| {
                            unexpected_failure(definition, IpcError::from(error.to_ipc_error()))
                        })?;
                        let client = github_import::github_client()
                            .map_err(|error| unexpected_failure(definition, error.to_string()))?;
                        let progress_sink = update_center_progress_sink(Arc::clone(&events));
                        force_update_central_skills_with_progress(
                            &pool,
                            &fs,
                            lease.job_id(),
                            lease.cancel_flag(),
                            auth.as_deref(),
                            &client,
                            &state.central_update_snapshots,
                            SnapshotCachePolicy::Bypass,
                            request,
                            Some(progress_sink),
                        )
                        .await
                        .map_err(|error| central_failure(definition, error))
                    },
                )
                .await
        }
        .await
    )
}

pub async fn preview_repository_mirror(
    state: &AppState,
    job_id: String,
    request: ForceRepositoryMirrorRequest,
) -> crate::ipc_error::IpcResult<Arc<MirrorPlan>> {
    let context = state
        .resolve_target_context()
        .await
        .map_err(IpcError::from)?;
    let lease = state
        .central_update_jobs
        .acquire(&job_id)
        .map_err(|e| IpcError::from(e.to_string()))?;
    let fs = CentralFs::from_active_target(context.target().clone())
        .await
        .map_err(|e| IpcError::from(e.to_string()))?;
    let auth =
        github_import::github_direct_auth_from_secret_store(&state.db, state.secrets.as_ref())
            .await
            .map_err(|e| IpcError::from(e.to_ipc_error()))?;
    let client = github_import::github_client().map_err(|e| IpcError::from(e.to_ipc_error()))?;
    match force_mirror_central_repositories_with_progress(
        None,
        context.db(),
        context.target(),
        &fs,
        lease.job_id(),
        lease.cancel_flag(),
        auth.as_deref(),
        &client,
        &state.central_update_snapshots,
        SnapshotCachePolicy::Bypass,
        request,
        None,
        MirrorMode::Preview,
    )
    .await
    .map_err(|e| IpcError::from(e.to_ipc_error()))?
    {
        MirrorOutcome::Preview(plan) => Ok(plan),
        MirrorOutcome::Applied(_) => Err(IpcError::from(
            CentralUpdatesError::SnapshotChanged.to_ipc_error(),
        )),
    }
}

pub async fn confirm_repository_mirror(
    events: Arc<dyn EventSink>,
    state: &AppState,
    job_id: String,
    plan: Arc<MirrorPlan>,
) -> crate::ipc_error::IpcResult<ForceRepositoryMirrorResult> {
    apply_mirror(
        events,
        state,
        job_id,
        plan.request(),
        MirrorMode::Confirm(plan),
    )
    .await
}

pub async fn force_mirror_central_repositories(
    events: Arc<dyn EventSink>,
    state: &AppState,
    job_id: String,
    request: ForceRepositoryMirrorRequest,
) -> crate::ipc_error::IpcResult<ForceRepositoryMirrorResult> {
    apply_mirror(events, state, job_id, request, MirrorMode::Legacy).await
}

async fn apply_mirror(
    events: Arc<dyn EventSink>,
    state: &AppState,
    job_id: String,
    request: ForceRepositoryMirrorRequest,
    mode: MirrorMode,
) -> crate::ipc_error::IpcResult<ForceRepositoryMirrorResult> {
    crate::ipc_boundary!(
        "force_mirror_central_repositories",
        async move {
            let request_context = state.resolve_target_context().await?;
            let active_target = request_context.target().clone();
            let pool = request_context.db().clone();
            let (_, target) = audit_target(&active_target);
            let definition = OperationRunner::definition("force_mirror_central_repositories");
            let batch_id = OperationBatchId::parse(&job_id).unwrap_or_default();
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(target).batch(batch_id),
                    force_mirror_result,
                    || async {
                        let lease = state
                            .central_update_jobs
                            .acquire(&job_id)
                            .map_err(|error| unexpected_failure(definition, error.to_string()))?;
                        let fs = CentralFs::from_active_target(active_target.clone())
                            .await
                            .map_err(|error| unexpected_failure(definition, error.to_string()))?;
                        let auth = github_import::github_direct_auth_from_secret_store(
                            &state.db,
                            state.secrets.as_ref(),
                        )
                        .await
                        .map_err(|error| {
                            unexpected_failure(definition, IpcError::from(error.to_ipc_error()))
                        })?;
                        let client = github_import::github_client()
                            .map_err(|error| unexpected_failure(definition, error.to_string()))?;
                        let progress_sink = update_center_progress_sink(Arc::clone(&events));
                        force_mirror_central_repositories_with_progress(
                            Some(events.as_ref()),
                            &pool,
                            &active_target,
                            &fs,
                            lease.job_id(),
                            lease.cancel_flag(),
                            auth.as_deref(),
                            &client,
                            &state.central_update_snapshots,
                            SnapshotCachePolicy::Bypass,
                            request,
                            Some(progress_sink),
                            mode,
                        )
                        .await
                        .and_then(MirrorOutcome::applied)
                        .map_err(|error| central_failure(definition, error))
                    },
                )
                .await
        }
        .await
    )
}

#[cfg(test)]
#[path = "skill_update_inventory_tests.rs"]
mod tests;

pub async fn scan_platform_duplicate_skills(
    state: &AppState,
    agent_ids: Option<Vec<String>>,
) -> crate::ipc_error::IpcResult<Vec<PlatformDuplicateGroup>> {
    crate::ipc_boundary!(
        "scan_platform_duplicate_skills",
        async move {
            let request_context = state.resolve_target_context().await?;
            let (_, target) = audit_target(request_context.target());
            let pool = request_context.db().clone();
            let definition = OperationRunner::definition("scan_platform_duplicate_skills");
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(target),
                    |groups: &Vec<PlatformDuplicateGroup>| {
                        SafeOperationResult::succeeded("Platform duplicate skills scanned.")
                            .count(SafeDetailKey::AffectedCount, groups.len() as u64)
                    },
                    || async {
                        scan_platform_duplicate_skills_with_pool(&pool, agent_ids)
                            .await
                            .map_err(|error| central_failure(definition, error))
                    },
                )
                .await
        }
        .await
    )
}

pub async fn scan_deleted_platform_copies(
    state: &AppState,
    agent_ids: Option<Vec<String>>,
) -> crate::ipc_error::IpcResult<Vec<DeletedPlatformCopyGroup>> {
    crate::ipc_boundary!(
        "scan_deleted_platform_copies",
        async move {
            let request_context = state.resolve_target_context().await?;
            let active_target = request_context.target().clone();
            let pool = request_context.db().clone();
            let (_, target) = audit_target(&active_target);
            let definition = OperationRunner::definition("scan_deleted_platform_copies");
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(target),
                    |groups: &Vec<DeletedPlatformCopyGroup>| {
                        SafeOperationResult::succeeded("Deleted platform copies scanned.")
                            .count(SafeDetailKey::AffectedCount, groups.len() as u64)
                    },
                    || async {
                        scan_deleted_platform_copies_for_target(&pool, agent_ids, &active_target)
                            .await
                            .map_err(|error| central_failure(definition, error))
                    },
                )
                .await
        }
        .await
    )
}
