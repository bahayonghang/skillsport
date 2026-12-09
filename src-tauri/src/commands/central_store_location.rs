//! Thin Tauri adapters over `skillport_core::operations::central_store_location`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::operations::central_store_location::{
    CentralStoreLocationApplyRequest, CentralStoreLocationPreviewRequest,
};
use skillport_core::services::central_store_location::{
    CentralStoreLocationChangeResult, CentralStoreLocationPreview,
};
use skillport_core::AppState;
use tauri::State;

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn preview_central_store_location_change(
    state: State<'_, AppState>,
    request: CentralStoreLocationPreviewRequest,
) -> IpcResult<CentralStoreLocationPreview> {
    operations::central_store_location::preview_central_store_location_change(&state, request).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn apply_central_store_location_change(
    state: State<'_, AppState>,
    request: CentralStoreLocationApplyRequest,
) -> IpcResult<CentralStoreLocationChangeResult> {
    operations::central_store_location::apply_central_store_location_change(&state, request).await
}
