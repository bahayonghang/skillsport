//! Thin Tauri adapters over `skillport_core::operations::local_remote_sync`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::local_remote_sync::{
    LocalRemoteSyncApplyRequest, LocalRemoteSyncApplyResult, LocalRemoteSyncPreview,
    LocalRemoteSyncPreviewRequest,
};
use skillport_core::AppState;
use tauri::State;

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn preview_local_remote_sync(
    state: State<'_, AppState>,
    request: LocalRemoteSyncPreviewRequest,
) -> IpcResult<LocalRemoteSyncPreview> {
    operations::local_remote_sync::preview_local_remote_sync(&state, request).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn apply_local_remote_sync(
    state: State<'_, AppState>,
    request: LocalRemoteSyncApplyRequest,
) -> IpcResult<LocalRemoteSyncApplyResult> {
    operations::local_remote_sync::apply_local_remote_sync(&state, request).await
}
