//! Thin Tauri adapters over `skillport_core::operations::targets`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use crate::event_bridge::TauriEventSink;
use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::targets::{
    CreateSshTargetRequest, CreateWslTargetRequest, SshTargetTestResult,
    TargetConfigQuarantineStatus, TargetSummary, TestSshTargetRequest, TestWslTargetRequest,
    UpdateSshTargetRequest, UpdateWslTargetRequest, WslDistributionSummary, WslTargetTestResult,
};
use skillport_core::AppState;
use tauri::State;

#[tauri::command]
pub async fn list_targets(state: State<'_, AppState>) -> IpcResult<Vec<TargetSummary>> {
    operations::targets::list_targets(&state).await
}

#[tauri::command]
pub async fn get_target_config_quarantine_status(
    state: State<'_, AppState>,
) -> IpcResult<TargetConfigQuarantineStatus> {
    operations::targets::get_target_config_quarantine_status(&state).await
}

#[tauri::command]
pub async fn list_wsl_distributions() -> IpcResult<Vec<WslDistributionSummary>> {
    operations::targets::list_wsl_distributions().await
}

#[tauri::command]
pub async fn create_ssh_target(
    state: State<'_, AppState>,
    request: CreateSshTargetRequest,
) -> IpcResult<TargetSummary> {
    operations::targets::create_ssh_target(&state, request).await
}

#[tauri::command]
pub async fn update_ssh_target(
    state: State<'_, AppState>,
    request: UpdateSshTargetRequest,
) -> IpcResult<TargetSummary> {
    operations::targets::update_ssh_target(&state, request).await
}

#[tauri::command]
pub async fn test_ssh_target(
    state: State<'_, AppState>,
    request: TestSshTargetRequest,
) -> IpcResult<SshTargetTestResult> {
    operations::targets::test_ssh_target(&state, request).await
}

#[tauri::command]
pub async fn update_ssh_target_password(
    state: State<'_, AppState>,
    target_id: String,
    password: String,
) -> IpcResult<SshTargetTestResult> {
    operations::targets::update_ssh_target_password(&state, target_id, password).await
}

#[tauri::command]
pub async fn create_wsl_target(
    state: State<'_, AppState>,
    request: CreateWslTargetRequest,
) -> IpcResult<TargetSummary> {
    operations::targets::create_wsl_target(&state, request).await
}

#[tauri::command]
pub async fn update_wsl_target(
    state: State<'_, AppState>,
    request: UpdateWslTargetRequest,
) -> IpcResult<TargetSummary> {
    operations::targets::update_wsl_target(&state, request).await
}

#[tauri::command]
pub async fn test_wsl_target(
    state: State<'_, AppState>,
    request: TestWslTargetRequest,
) -> IpcResult<WslTargetTestResult> {
    operations::targets::test_wsl_target(&state, request).await
}

#[tauri::command]
pub async fn delete_target(state: State<'_, AppState>, target_id: String) -> IpcResult<()> {
    operations::targets::delete_target(&state, target_id).await
}

#[tauri::command]
pub async fn set_active_target(
    state: State<'_, AppState>,
    app: tauri::AppHandle,
    target_id: String,
) -> IpcResult<TargetSummary> {
    operations::targets::set_active_target(&state, TauriEventSink::shared(&app), target_id).await
}

#[tauri::command]
pub async fn get_active_target(state: State<'_, AppState>) -> IpcResult<TargetSummary> {
    operations::targets::get_active_target(&state).await
}
