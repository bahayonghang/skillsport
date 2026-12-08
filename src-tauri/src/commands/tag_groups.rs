//! Tag Groups commands — Central Skills V2 / M3.
//!
//! 6 IPC：list / create / update / delete / reorder / set_tag_group。

use crate::db::TagGroup;
use crate::observability::{
    OperationContext, OperationSubjectKind, OperationTarget, OperationTargetKind,
    ReviewedDiagnostic, ReviewedFailure, SafeDetailKey, SafeIdentifier, SafeOperationResult,
};
#[allow(unused_imports)]
pub use crate::services::tag_groups::*;
use crate::targets::ActiveTarget;
use crate::AppState;
use crate::OperationRunner;
use tauri::State;

// ─── Tauri commands ──────────────────────────────────────────────────────────

#[tauri::command]
pub async fn list_tag_groups(
    state: State<'_, AppState>,
) -> crate::ipc_error::IpcResult<Vec<TagGroup>> {
    crate::ipc_boundary!(
        "list_tag_groups",
        async move {
            let pool = state.active_db().await?;
            list_tag_groups_impl(&pool).await
        }
        .await
    )
}

#[tauri::command]
pub async fn create_tag_group(
    state: State<'_, AppState>,
    input: CreateTagGroupInput,
) -> crate::ipc_error::IpcResult<TagGroup> {
    crate::ipc_boundary_async!("create_tag_group", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = match request_context.target() {
            ActiveTarget::Local => OperationTarget::local(),
            ActiveTarget::Ssh(target) => OperationTarget::new(OperationTargetKind::Ssh, &target.id),
            ActiveTarget::Wsl(target) => OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        };
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("create_tag_group");
        state
            .operations()
            .run_operation(
                definition,
                OperationContext::new(audit_target),
                |group: &TagGroup| {
                    SafeOperationResult::succeeded("Tag group created.")
                        .identifier(SafeDetailKey::Identifier, SafeIdentifier::new(&group.id))
                },
                || async move {
                    create_tag_group_impl(&pool, input).await.map_err(|_| {
                        ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                    })
                },
            )
            .await
    })
}

#[tauri::command]
pub async fn update_tag_group(
    state: State<'_, AppState>,
    id: String,
    input: UpdateTagGroupInput,
) -> crate::ipc_error::IpcResult<TagGroup> {
    crate::ipc_boundary_async!("update_tag_group", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = match request_context.target() {
            ActiveTarget::Local => OperationTarget::local(),
            ActiveTarget::Ssh(target) => OperationTarget::new(OperationTargetKind::Ssh, &target.id),
            ActiveTarget::Wsl(target) => OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        };
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("update_tag_group");
        let context = OperationContext::new(audit_target)
            .subject(OperationSubjectKind::TagGroup, SafeIdentifier::new(&id));
        state
            .operations()
            .run_operation(
                definition,
                context,
                |_| SafeOperationResult::succeeded("Tag group updated."),
                || async move {
                    update_tag_group_impl(&pool, &id, input).await.map_err(|_| {
                        ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                    })
                },
            )
            .await
    })
}

#[tauri::command]
pub async fn delete_tag_group(
    state: State<'_, AppState>,
    id: String,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("delete_tag_group", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = match request_context.target() {
            ActiveTarget::Local => OperationTarget::local(),
            ActiveTarget::Ssh(target) => OperationTarget::new(OperationTargetKind::Ssh, &target.id),
            ActiveTarget::Wsl(target) => OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        };
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("delete_tag_group");
        let context = OperationContext::new(audit_target)
            .subject(OperationSubjectKind::TagGroup, SafeIdentifier::new(&id));
        state
            .operations()
            .run_operation(
                definition,
                context,
                |_| SafeOperationResult::succeeded("Tag group deleted."),
                || async move {
                    delete_tag_group_impl(&pool, &id).await.map_err(|_| {
                        ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                    })
                },
            )
            .await
    })
}

#[tauri::command]
pub async fn reorder_tag_groups(
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("reorder_tag_groups", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = match request_context.target() {
            ActiveTarget::Local => OperationTarget::local(),
            ActiveTarget::Ssh(target) => OperationTarget::new(OperationTargetKind::Ssh, &target.id),
            ActiveTarget::Wsl(target) => OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        };
        let pool = request_context.db().clone();
        let requested_count = ids.len() as u64;
        let definition = OperationRunner::definition("reorder_tag_groups");
        state
            .operations()
            .run_operation(
                definition,
                OperationContext::new(audit_target),
                move |_| {
                    SafeOperationResult::succeeded("Tag groups reordered.")
                        .count(SafeDetailKey::RequestedCount, requested_count)
                },
                || async move {
                    reorder_tag_groups_impl(&pool, ids).await.map_err(|_| {
                        ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                    })
                },
            )
            .await
    })
}

#[tauri::command]
pub async fn set_tag_group(
    state: State<'_, AppState>,
    tag_id: String,
    group_id: Option<String>,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("set_tag_group", {
        let request_context = state.resolve_target_context().await?;
        let audit_target = match request_context.target() {
            ActiveTarget::Local => OperationTarget::local(),
            ActiveTarget::Ssh(target) => OperationTarget::new(OperationTargetKind::Ssh, &target.id),
            ActiveTarget::Wsl(target) => OperationTarget::new(OperationTargetKind::Wsl, &target.id),
        };
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("set_tag_group");
        let context = OperationContext::new(audit_target)
            .subject(OperationSubjectKind::Tag, SafeIdentifier::new(&tag_id));
        let mode = if group_id.is_some() {
            "assigned"
        } else {
            "cleared"
        };
        state
            .operations()
            .run_operation(
                definition,
                context,
                move |_| {
                    SafeOperationResult::succeeded("Tag group assignment updated.")
                        .stable(SafeDetailKey::Mode, mode)
                },
                || async move {
                    set_tag_group_impl(&pool, &tag_id, group_id.as_deref())
                        .await
                        .map_err(|_| {
                            ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                        })
                },
            )
            .await
    })
}
