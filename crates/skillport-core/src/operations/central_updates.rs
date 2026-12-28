//! Tauri IPC shells for Central skill update checks, updates, and
//! repository-level sync.
//!
//! Business logic lives in `crate::services::central_updates`. This module
//! keeps the existing command names, payload shapes, and deprecation notes
//! stable while translating `State<AppState>` into service inputs.

use crate::events::EventSink;
use crate::OperationRunner;
use std::sync::Arc;

use crate::db::SkillUpdateState;
use crate::observability::{
    OperationBatchId, OperationContext, OperationDefinition, OperationTarget, OperationTargetKind,
    ReviewedDiagnostic, ReviewedFailure, SafeDetailKey, SafeOperationResult,
};
use crate::services::central_updates::{
    apply_central_repository_sync_impl, check_central_repository_sync_impl,
    check_central_skill_updates_impl, get_central_skill_update_states_impl,
    keep_remote_missing_central_skills_impl, update_central_skills_impl, CentralFs,
    CentralRepositorySyncApplyResult, CentralRepositorySyncDecisions, CentralRepositorySyncPreview,
    CentralSkillUpdateResult,
};
use crate::services::github_import;
use crate::AppState;

use crate::services::central_updates::inventory::{
    HolderObservation, HolderStatus, WriteReference,
};

/// 只读、限时、仅供当前窗口展示；不经可序列化的操作日志或 IPC 结果。
pub async fn inspect_update_holders(
    state: &AppState,
    epoch: u64,
    reference: &WriteReference,
    cancel: Arc<std::sync::atomic::AtomicBool>,
) -> HolderObservation {
    #[cfg(not(windows))]
    {
        let _ = (state, epoch, reference, cancel);
        HolderStatus::Unsupported.into()
    }
    #[cfg(windows)]
    {
        use crate::services::central_updates::inventory::observe_holders;
        use crate::targets::{active_target_id, ActiveTarget, LOCAL_TARGET_ID};
        if !reference.can_inspect_holders(epoch) {
            return HolderStatus::Expired.into();
        }
        let inspect = async {
            // 只读本机配置，不为远程目标建立连接、打开缓存或获取凭据。
            if active_target_id(&state.db).await.ok().as_deref() != Some(LOCAL_TARGET_ID) {
                return HolderStatus::Expired.into();
            }
            let result =
                observe_holders(&state.db, &ActiveTarget::Local, epoch, reference, cancel).await;
            if !reference.can_inspect_holders(epoch)
                || active_target_id(&state.db).await.ok().as_deref() != Some(LOCAL_TARGET_ID)
            {
                return HolderStatus::Expired.into();
            }
            result
        };
        tokio::time::timeout(std::time::Duration::from_secs(4), inspect)
            .await
            .unwrap_or_else(|_| HolderStatus::TimedOut.into())
    }
}
fn reviewed_failure(definition: OperationDefinition) -> ReviewedFailure {
    ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
}

fn audit_target(target: &crate::targets::ActiveTarget) -> OperationTarget {
    match target {
        crate::targets::ActiveTarget::Local => OperationTarget::local(),
        crate::targets::ActiveTarget::Ssh(target) => {
            OperationTarget::new(OperationTargetKind::Ssh, &target.id)
        }
        crate::targets::ActiveTarget::Wsl(target) => {
            OperationTarget::new(OperationTargetKind::Wsl, &target.id)
        }
    }
}

/// 读取原预览范围内的跳过记录，不重新扫描、触网或更新 last_seen_at。
pub async fn get_repository_sync_skips(
    state: &AppState,
    repositories: &[String],
) -> crate::ipc_error::IpcResult<Vec<crate::db::SkillRepositorySyncSkip>> {
    let started_at = std::time::Instant::now();
    let mut target_kind = None;
    let result = async {
        let context = state.resolve_target_context().await?;
        crate::db::get_skill_repository_sync_skips(context.db(), repositories)
            .await
            .map_err(|error| {
                target_kind = Some(audit_target(context.target()).kind());
                error.to_string()
            })
    }
    .await;
    OperationRunner::complete_boundary("get_repository_sync_skips", started_at, target_kind, result)
}

pub async fn get_central_skill_update_states(
    state: &AppState,
) -> crate::ipc_error::IpcResult<Vec<SkillUpdateState>> {
    crate::ipc_boundary!(
        "get_central_skill_update_states",
        async move {
            let pool = state.active_db().await?;
            get_central_skill_update_states_impl(&pool)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

#[deprecated(
    note = "Use refresh_skill_update_inventory + apply_skill_update_decisions instead. See plans/update-mechanism-overhaul-plan.md."
)]
pub async fn check_central_skill_updates(
    events: Arc<dyn EventSink>,
    state: &AppState,
    job_id: String,
    skill_ids: Option<Vec<String>>,
) -> crate::ipc_error::IpcResult<Vec<SkillUpdateState>> {
    crate::ipc_boundary!(
        "check_central_skill_updates",
        async move {
            let request_context = state.resolve_target_context().await?;
            let pool = request_context.db().clone();
            let active_target = request_context.target().clone();
            let definition = OperationRunner::definition("check_central_skill_updates");
            let batch_id = OperationBatchId::parse(&job_id).unwrap_or_default();
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(audit_target(&active_target)).batch(batch_id),
                    |states: &Vec<SkillUpdateState>| {
                        SafeOperationResult::succeeded("Central skill update check completed.")
                            .count(SafeDetailKey::AffectedCount, states.len() as u64)
                    },
                    || async {
                        let lease = state
                            .central_update_jobs
                            .acquire(&job_id)
                            .map_err(|_| reviewed_failure(definition))?;
                        let fs = CentralFs::from_active_target(active_target)
                            .await
                            .map_err(|_| reviewed_failure(definition))?;
                        let auth = github_import::github_direct_auth_from_secret_store(
                            &state.db,
                            state.secrets.as_ref(),
                        )
                        .await
                        .map_err(|_| reviewed_failure(definition))?;
                        let client = github_import::github_client()
                            .map_err(|_| reviewed_failure(definition))?;
                        check_central_skill_updates_impl(
                            Some(events.as_ref()),
                            lease.job_id(),
                            &pool,
                            &fs,
                            lease.cancel_flag(),
                            auth.as_deref(),
                            &client,
                            &state.central_update_snapshots,
                            skill_ids,
                        )
                        .await
                        .map_err(|_| reviewed_failure(definition))
                    },
                )
                .await
        }
        .await
    )
}

#[deprecated(
    note = "Use refresh_skill_update_inventory with scope=Repositories instead. See plans/update-mechanism-overhaul-plan.md."
)]
pub async fn check_central_repository_sync(
    events: Arc<dyn EventSink>,
    state: &AppState,
    job_id: String,
    repository_ids: Vec<String>,
    skill_ids: Option<Vec<String>>,
) -> crate::ipc_error::IpcResult<CentralRepositorySyncPreview> {
    crate::ipc_boundary!(
        "check_central_repository_sync",
        async move {
            let request_context = state.resolve_target_context().await?;
            let pool = request_context.db().clone();
            let active_target = request_context.target().clone();
            let definition = OperationRunner::definition("check_central_repository_sync");
            let batch_id = OperationBatchId::parse(&job_id).unwrap_or_default();
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(audit_target(&active_target)).batch(batch_id),
                    |preview: &CentralRepositorySyncPreview| {
                        let result = if preview.failed_repositories.is_empty() {
                            SafeOperationResult::succeeded("Central repository check completed.")
                        } else {
                            SafeOperationResult::partial(
                                "Central repository check completed with failures.",
                            )
                        };
                        result
                            .count(
                                SafeDetailKey::AffectedCount,
                                preview.repositories.len() as u64,
                            )
                            .count(
                                SafeDetailKey::FailedCount,
                                preview.failed_repositories.len() as u64,
                            )
                    },
                    || async {
                        let lease = state
                            .central_update_jobs
                            .acquire(&job_id)
                            .map_err(|_| reviewed_failure(definition))?;
                        let fs = CentralFs::from_active_target(active_target)
                            .await
                            .map_err(|_| reviewed_failure(definition))?;
                        let auth = github_import::github_direct_auth_from_secret_store(
                            &state.db,
                            state.secrets.as_ref(),
                        )
                        .await
                        .map_err(|_| reviewed_failure(definition))?;
                        let client = github_import::github_client()
                            .map_err(|_| reviewed_failure(definition))?;
                        check_central_repository_sync_impl(
                            Some(events.as_ref()),
                            lease.job_id(),
                            &pool,
                            &fs,
                            lease.cancel_flag(),
                            auth.as_deref(),
                            &client,
                            &state.central_update_snapshots,
                            repository_ids,
                            skill_ids,
                        )
                        .await
                        .map_err(|_| reviewed_failure(definition))
                    },
                )
                .await
        }
        .await
    )
}

#[deprecated(
    note = "Use apply_skill_update_decisions instead. See plans/update-mechanism-overhaul-plan.md."
)]
pub async fn apply_central_repository_sync(
    events: Arc<dyn EventSink>,
    state: &AppState,
    decisions: CentralRepositorySyncDecisions,
) -> crate::ipc_error::IpcResult<CentralRepositorySyncApplyResult> {
    crate::ipc_boundary!(
        "apply_central_repository_sync",
        async move {
            let request_context = state.resolve_target_context().await?;
            let pool = request_context.db().clone();
            let active_target = request_context.target().clone();
            let definition = OperationRunner::definition("apply_central_repository_sync");
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(audit_target(&active_target)),
                    |result: &CentralRepositorySyncApplyResult| {
                        let safe_result = if result.failed_repositories.is_empty() {
                            SafeOperationResult::succeeded("Central repository changes applied.")
                        } else {
                            SafeOperationResult::partial(
                                "Central repository changes completed with failures.",
                            )
                        };
                        safe_result
                            .count(
                                SafeDetailKey::SucceededCount,
                                result.import_results.len() as u64,
                            )
                            .count(
                                SafeDetailKey::FailedCount,
                                result.failed_repositories.len() as u64,
                            )
                    },
                    || async {
                        let auth = github_import::github_direct_auth_from_secret_store(
                            &state.db,
                            state.secrets.as_ref(),
                        )
                        .await
                        .map_err(|_| reviewed_failure(definition))?;
                        apply_central_repository_sync_impl(
                            Some(events.as_ref()),
                            &pool,
                            &active_target,
                            auth.as_deref(),
                            decisions,
                        )
                        .await
                        .map_err(|_| reviewed_failure(definition))
                    },
                )
                .await
        }
        .await
    )
}

#[deprecated(
    note = "Use apply_skill_update_decisions with `updates` field instead. See plans/update-mechanism-overhaul-plan.md."
)]
pub async fn update_central_skills(
    events: Arc<dyn EventSink>,
    state: &AppState,
    job_id: String,
    skill_ids: Vec<String>,
) -> crate::ipc_error::IpcResult<CentralSkillUpdateResult> {
    crate::ipc_boundary!(
        "update_central_skills",
        async move {
            let request_context = state.resolve_target_context().await?;
            let pool = request_context.db().clone();
            let active_target = request_context.target().clone();
            let definition = OperationRunner::definition("update_central_skills");
            let batch_id = OperationBatchId::parse(&job_id).unwrap_or_default();
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(audit_target(&active_target)).batch(batch_id),
                    |result: &CentralSkillUpdateResult| {
                        let safe_result = if result.failed.is_empty() {
                            SafeOperationResult::succeeded("Central skills updated.")
                        } else {
                            SafeOperationResult::partial(
                                "Central skill update completed with failures.",
                            )
                        };
                        safe_result
                            .count(SafeDetailKey::SucceededCount, result.succeeded.len() as u64)
                            .count(SafeDetailKey::FailedCount, result.failed.len() as u64)
                            .count(SafeDetailKey::SkippedCount, result.skipped.len() as u64)
                    },
                    || async {
                        let lease = state
                            .central_update_jobs
                            .acquire(&job_id)
                            .map_err(|_| reviewed_failure(definition))?;
                        let fs = CentralFs::from_active_target(active_target)
                            .await
                            .map_err(|_| reviewed_failure(definition))?;
                        let auth = github_import::github_direct_auth_from_secret_store(
                            &state.db,
                            state.secrets.as_ref(),
                        )
                        .await
                        .map_err(|_| reviewed_failure(definition))?;
                        let client = github_import::github_client()
                            .map_err(|_| reviewed_failure(definition))?;
                        update_central_skills_impl(
                            Some(events.as_ref()),
                            lease.job_id(),
                            &pool,
                            &fs,
                            lease.cancel_flag(),
                            auth.as_deref(),
                            &client,
                            &state.central_update_snapshots,
                            skill_ids,
                        )
                        .await
                        .map_err(|_| reviewed_failure(definition))
                    },
                )
                .await
        }
        .await
    )
}

pub async fn cancel_central_skill_updates(
    state: &AppState,
    job_id: String,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary!(
        "cancel_central_skill_updates",
        async move {
            let definition = OperationRunner::definition("cancel_central_skill_updates");
            let batch_id = OperationBatchId::parse(&job_id).unwrap_or_default();
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(OperationTarget::local()).batch(batch_id),
                    |_| SafeOperationResult::succeeded("Central update cancellation requested."),
                    || async {
                        state
                            .central_update_jobs
                            .cancel(&job_id)
                            .map_err(|_| reviewed_failure(definition))?;
                        Ok::<(), ReviewedFailure>(())
                    },
                )
                .await
        }
        .await
    )
}

#[deprecated(
    note = "Use apply_skill_update_decisions with `keep_missing` field instead. See plans/update-mechanism-overhaul-plan.md."
)]
pub async fn keep_remote_missing_central_skills(
    state: &AppState,
    skill_ids: Vec<String>,
) -> crate::ipc_error::IpcResult<Vec<String>> {
    crate::ipc_boundary!(
        "keep_remote_missing_central_skills",
        async move {
            let request_context = state.resolve_target_context().await?;
            let pool = request_context.db().clone();
            let definition = OperationRunner::definition("keep_remote_missing_central_skills");
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(audit_target(request_context.target())),
                    |skills: &Vec<String>| {
                        SafeOperationResult::succeeded("Remote-missing Central skills retained.")
                            .count(SafeDetailKey::AffectedCount, skills.len() as u64)
                    },
                    || async {
                        keep_remote_missing_central_skills_impl(&pool, &skill_ids)
                            .await
                            .map_err(|_| reviewed_failure(definition))
                    },
                )
                .await
        }
        .await
    )
}
