//! Saved Views commands — Central Skills V2 / M2.
//!
//! 5 个 IPC：list / create / update / delete / reorder。
//! `query` 字段是前端 `CentralViewState` 的 JSON，后端透传不解析。

use crate::db::SavedView;
use crate::observability::{
    OperationSubjectKind, SafeDetailKey, SafeIdentifier, SafeOperationResult,
};
use crate::services::saved_views::*;
use crate::AppState;

// ─── Tauri commands ──────────────────────────────────────────────────────────

pub async fn list_saved_views(state: &AppState) -> crate::ipc_error::IpcResult<Vec<SavedView>> {
    crate::ipc_boundary!(
        "list_saved_views",
        async move {
            let pool = state.active_db().await?;
            crate::services::saved_views::list_saved_views(&pool)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

pub async fn create_saved_view(
    state: &AppState,
    input: CreateSavedViewInput,
) -> crate::ipc_error::IpcResult<SavedView> {
    state
        .run_on_active_target(
            "create_saved_view",
            None,
            |view: &SavedView| {
                SafeOperationResult::succeeded("Saved view created.")
                    .identifier(SafeDetailKey::Identifier, SafeIdentifier::new(&view.id))
            },
            |pool| async move {
                crate::services::saved_views::create_saved_view(&pool, input).await
            },
        )
        .await
}

pub async fn update_saved_view(
    state: &AppState,
    id: String,
    input: UpdateSavedViewInput,
) -> crate::ipc_error::IpcResult<SavedView> {
    state
        .run_on_active_target(
            "update_saved_view",
            Some((OperationSubjectKind::SavedView, SafeIdentifier::new(&id))),
            |_| SafeOperationResult::succeeded("Saved view updated."),
            |pool| async move {
                crate::services::saved_views::update_saved_view(&pool, &id, input).await
            },
        )
        .await
}

pub async fn delete_saved_view(state: &AppState, id: String) -> crate::ipc_error::IpcResult<()> {
    state
        .run_on_active_target(
            "delete_saved_view",
            Some((OperationSubjectKind::SavedView, SafeIdentifier::new(&id))),
            |_| SafeOperationResult::succeeded("Saved view deleted."),
            |pool| async move { crate::services::saved_views::delete_saved_view(&pool, &id).await },
        )
        .await
}

pub async fn reorder_saved_views(
    state: &AppState,
    ids: Vec<String>,
) -> crate::ipc_error::IpcResult<()> {
    let requested_count = ids.len() as u64;
    state
        .run_on_active_target(
            "reorder_saved_views",
            None,
            move |_| {
                SafeOperationResult::succeeded("Saved views reordered.")
                    .count(SafeDetailKey::RequestedCount, requested_count)
            },
            |pool| async move {
                crate::services::saved_views::reorder_saved_views(&pool, ids).await
            },
        )
        .await
}
