//! Thin Tauri adapters over `skillport_core::operations::portable_bundle`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use crate::event_bridge::TauriEventSink;
use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::portable_bundle::{
    PortableBundleDecision, PortableBundleExportResult, PortableBundleExportSummary,
    PortableBundleImportPreview, PortableBundleImportResult,
};
use skillport_core::AppState;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn get_portable_bundle_export_summary(
    state: State<'_, AppState>,
) -> IpcResult<PortableBundleExportSummary> {
    operations::portable_bundle::get_portable_bundle_export_summary(&state).await
}

#[tauri::command]
pub async fn export_portable_bundle(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    path: String,
) -> IpcResult<PortableBundleExportResult> {
    operations::portable_bundle::export_portable_bundle(
        TauriEventSink::shared(&app),
        &state,
        job_id,
        path,
    )
    .await
}

#[tauri::command]
pub async fn preview_portable_bundle_import(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    path: String,
) -> IpcResult<PortableBundleImportPreview> {
    operations::portable_bundle::preview_portable_bundle_import(
        TauriEventSink::shared(&app),
        &state,
        job_id,
        path,
    )
    .await
}

#[tauri::command]
pub async fn apply_portable_bundle_import(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    preview_token: String,
    decisions: Vec<PortableBundleDecision>,
) -> IpcResult<PortableBundleImportResult> {
    operations::portable_bundle::apply_portable_bundle_import(
        TauriEventSink::shared(&app),
        &state,
        job_id,
        preview_token,
        decisions,
    )
    .await
}

#[tauri::command]
pub async fn discard_portable_bundle_preview(preview_token: String) -> IpcResult<()> {
    operations::portable_bundle::discard_portable_bundle_preview(preview_token).await
}

#[tauri::command]
pub async fn cancel_portable_bundle_job(
    state: State<'_, AppState>,
    job_id: String,
) -> IpcResult<()> {
    operations::portable_bundle::cancel_portable_bundle_job(&state, job_id).await
}
