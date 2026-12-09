//! Thin Tauri adapters over `skillport_core::operations::scanner`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::scanner::ScanResult;
use skillport_core::AppState;
use tauri::State;

/// Tauri command: scan all agent skill directories and persist the results to
/// SQLite. Returns a `ScanResult` with per-agent skill counts.
#[tauri::command]
pub async fn scan_all_skills(state: State<'_, AppState>) -> IpcResult<ScanResult> {
    operations::scanner::scan_all_skills(&state).await
}
