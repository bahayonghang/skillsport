//! Thin Tauri adapters over `skillport_core::operations::central_clear`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use crate::event_bridge::TauriEventSink;
use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::central_skills::{
    ClearCentralPreview, ClearCentralRequest, ClearCentralResult,
};
use skillport_core::AppState;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn preview_clear_central_skills(
    state: State<'_, AppState>,
) -> IpcResult<ClearCentralPreview> {
    operations::central_clear::preview_clear_central_skills(&state).await
}

#[tauri::command]
pub async fn clear_central_skills(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    request: ClearCentralRequest,
) -> IpcResult<ClearCentralResult> {
    operations::central_clear::clear_central_skills(
        TauriEventSink::shared(&app),
        &state,
        job_id,
        request,
    )
    .await
}

#[tauri::command]
pub async fn cancel_central_clear(state: State<'_, AppState>, job_id: String) -> IpcResult<bool> {
    operations::central_clear::cancel_central_clear(&state, job_id).await
}
