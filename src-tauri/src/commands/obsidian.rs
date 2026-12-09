//! Thin Tauri adapters over `skillport_core::operations::obsidian`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::obsidian::{ObsidianImportResult, ObsidianSkill, ObsidianVault};
use skillport_core::AppState;
use tauri::State;

#[tauri::command]
pub async fn get_obsidian_vaults(state: State<'_, AppState>) -> IpcResult<Vec<ObsidianVault>> {
    operations::obsidian::get_obsidian_vaults(&state).await
}

#[tauri::command]
pub async fn get_obsidian_vault_skills(
    state: State<'_, AppState>,
    vault_id: String,
) -> IpcResult<Vec<ObsidianSkill>> {
    operations::obsidian::get_obsidian_vault_skills(&state, vault_id).await
}

#[tauri::command]
pub async fn open_obsidian_path(state: State<'_, AppState>, path: String) -> IpcResult<()> {
    operations::obsidian::open_obsidian_path(&state, path).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn import_obsidian_skill_to_central(
    state: State<'_, AppState>,
    dir_path: String,
) -> IpcResult<ObsidianImportResult> {
    operations::obsidian::import_obsidian_skill_to_central(&state, dir_path).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn import_obsidian_skill_to_platform(
    state: State<'_, AppState>,
    dir_path: String,
    agent_id: String,
    method: Option<String>,
) -> IpcResult<ObsidianImportResult> {
    operations::obsidian::import_obsidian_skill_to_platform(&state, dir_path, agent_id, method)
        .await
}
