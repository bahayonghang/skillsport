//! Saved Views commands — Central Skills V2 / M2.
//!
//! 5 个 IPC：list / create / update / delete / reorder。
//! `query` 字段是前端 `CentralViewState` 的 JSON，后端透传不解析。

use crate::db::SavedView;
use crate::observability::{
    OperationContext, OperationSubjectKind, OperationTarget, OperationTargetKind,
    ReviewedDiagnostic, ReviewedFailure, SafeDetailKey, SafeIdentifier, SafeOperationResult,
};
#[allow(unused_imports)]
pub use crate::services::saved_views::*;
use crate::targets::ActiveTarget;
use crate::AppState;
use crate::OperationRunner;
use tauri::State;

// ─── Tauri commands ──────────────────────────────────────────────────────────

#[tauri::command]
pub async fn list_saved_views(
    state: State<'_, AppState>,
) -> crate::ipc_error::IpcResult<Vec<SavedView>> {
    crate::ipc_boundary!(
        "list_saved_views",
        async move {
            let pool = state.active_db().await?;
            list_saved_views_impl(&pool).await
        }
        .await
    )
}

#[tauri::command]
pub async fn create_saved_view(
    state: State<'_, AppState>,
    input: CreateSavedViewInput,
) -> crate::ipc_error::IpcResult<SavedView> {
    crate::ipc_boundary_async!("create_saved_view", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = match request_context.target() {
            ActiveTarget::Local => OperationTarget::local(),
            ActiveTarget::Ssh(target) => OperationTarget::new(OperationTargetKind::Ssh, &target.id),
            ActiveTarget::Wsl(target) => OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        };
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("create_saved_view");
        state
            .operations()
            .run_operation(
                definition,
                OperationContext::new(audit_target),
                |view: &SavedView| {
                    SafeOperationResult::succeeded("Saved view created.")
                        .identifier(SafeDetailKey::Identifier, SafeIdentifier::new(&view.id))
                },
                || async move {
                    create_saved_view_impl(&pool, input).await.map_err(|_| {
                        ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                    })
                },
            )
            .await
    })
}

#[tauri::command]
pub async fn update_saved_view(
    state: State<'_, AppState>,
    id: String,
    input: UpdateSavedViewInput,
) -> crate::ipc_error::IpcResult<SavedView> {
    crate::ipc_boundary_async!("update_saved_view", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = match request_context.target() {
            ActiveTarget::Local => OperationTarget::local(),
            ActiveTarget::Ssh(target) => OperationTarget::new(OperationTargetKind::Ssh, &target.id),
            ActiveTarget::Wsl(target) => OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        };
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("update_saved_view");
        let context = OperationContext::new(audit_target)
            .subject(OperationSubjectKind::SavedView, SafeIdentifier::new(&id));
        state
            .operations()
            .run_operation(
                definition,
                context,
                |_| SafeOperationResult::succeeded("Saved view updated."),
                || async move {
                    update_saved_view_impl(&pool, &id, input)
                        .await
                        .map_err(|_| {
                            ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                        })
                },
            )
            .await
    })
}

#[tauri::command]
pub async fn delete_saved_view(
    state: State<'_, AppState>,
    id: String,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("delete_saved_view", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = match request_context.target() {
            ActiveTarget::Local => OperationTarget::local(),
            ActiveTarget::Ssh(target) => OperationTarget::new(OperationTargetKind::Ssh, &target.id),
            ActiveTarget::Wsl(target) => OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        };
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("delete_saved_view");
        let context = OperationContext::new(audit_target)
            .subject(OperationSubjectKind::SavedView, SafeIdentifier::new(&id));
        state
            .operations()
            .run_operation(
                definition,
                context,
                |_| SafeOperationResult::succeeded("Saved view deleted."),
                || async move {
                    delete_saved_view_impl(&pool, &id).await.map_err(|_| {
                        ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                    })
                },
            )
            .await
    })
}

#[tauri::command]
pub async fn reorder_saved_views(
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("reorder_saved_views", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = match request_context.target() {
            ActiveTarget::Local => OperationTarget::local(),
            ActiveTarget::Ssh(target) => OperationTarget::new(OperationTargetKind::Ssh, &target.id),
            ActiveTarget::Wsl(target) => OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        };
        let pool = request_context.db().clone();
        let requested_count = ids.len() as u64;
        let definition = OperationRunner::definition("reorder_saved_views");
        state
            .operations()
            .run_operation(
                definition,
                OperationContext::new(audit_target),
                move |_| {
                    SafeOperationResult::succeeded("Saved views reordered.")
                        .count(SafeDetailKey::RequestedCount, requested_count)
                },
                || async move {
                    reorder_saved_views_impl(&pool, ids).await.map_err(|_| {
                        ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                    })
                },
            )
            .await
    })
}
