//! Thin Tauri adapters over `skillport_core::operations::startup`: the shell
//! only supplies its [`StartupHost`](crate::startup_host::TauriStartupHost)
//! and how to exit.

use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::startup::{StartupCoordinator, StartupStatus};
use skillport_core::AppState;
use tauri::{AppHandle, State};

use crate::startup_host::TauriStartupHost;

#[tauri::command]
pub fn get_startup_status(coordinator: State<'_, StartupCoordinator>) -> StartupStatus {
    operations::startup::get_startup_status(&coordinator)
}

#[tauri::command]
pub async fn retry_startup(
    app: AppHandle,
    state: State<'_, AppState>,
    coordinator: State<'_, StartupCoordinator>,
) -> IpcResult<StartupStatus> {
    operations::startup::retry_startup(&TauriStartupHost::new(app), &state, &coordinator).await
}

#[tauri::command]
pub async fn rebuild_startup_database(
    app: AppHandle,
    state: State<'_, AppState>,
    coordinator: State<'_, StartupCoordinator>,
) -> IpcResult<StartupStatus> {
    operations::startup::rebuild_startup_database(&TauriStartupHost::new(app), &state, &coordinator)
        .await
}

#[tauri::command]
pub async fn exit_startup(app: AppHandle, state: State<'_, AppState>) -> IpcResult<()> {
    operations::startup::exit_startup(&state, || app.exit(0)).await
}
