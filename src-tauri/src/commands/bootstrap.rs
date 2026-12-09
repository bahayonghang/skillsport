//! Thin Tauri adapters over `skillport_core::operations::bootstrap`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::dashboard::*;
use skillport_core::AppState;
use tauri::State;

#[tauri::command]
pub async fn get_skill_counts_summary(state: State<'_, AppState>) -> IpcResult<SkillCountsSummary> {
    operations::bootstrap::get_skill_counts_summary(&state).await
}

#[tauri::command]
pub async fn get_dashboard_central_summary(
    state: State<'_, AppState>,
) -> IpcResult<DashboardCentralSummary> {
    operations::bootstrap::get_dashboard_central_summary(&state).await
}

#[tauri::command]
pub async fn get_bootstrap_snapshot(state: State<'_, AppState>) -> IpcResult<BootstrapSnapshot> {
    operations::bootstrap::get_bootstrap_snapshot(&state).await
}
