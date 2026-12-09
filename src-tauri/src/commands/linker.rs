//! Thin Tauri adapters over `skillport_core::operations::linker`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::installation::{
    BatchInstallResult, BatchUninstallSkillRequest, BatchUninstallSkillResult,
    CentralBatchInstallResult, InstallResult,
};
use skillport_core::AppState;
use tauri::State;

/// Tauri command: install a skill to a single agent via relative symlink.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn install_skill_to_agent(
    state: State<'_, AppState>,
    skill_id: String,
    agent_id: String,
    method: Option<String>,
) -> IpcResult<InstallResult> {
    operations::linker::install_skill_to_agent(&state, skill_id, agent_id, method).await
}

/// Tauri command: remove a skill's symlink from an agent.
#[tauri::command]
pub async fn uninstall_skill_from_agent(
    state: State<'_, AppState>,
    skill_id: String,
    agent_id: String,
    row_id: Option<String>,
) -> IpcResult<()> {
    operations::linker::uninstall_skill_from_agent(&state, skill_id, agent_id, row_id).await
}

/// Tauri command: remove multiple skills from one agent.
#[tauri::command]
pub async fn batch_uninstall_skills_from_agent(
    state: State<'_, AppState>,
    agent_id: String,
    requests: Vec<BatchUninstallSkillRequest>,
) -> IpcResult<BatchUninstallSkillResult> {
    operations::linker::batch_uninstall_skills_from_agent(&state, agent_id, requests).await
}

/// Tauri command: install a skill to multiple agents in one call.
///
/// `method` must be either `"symlink"` (default, creates a relative symlink) or
/// `"copy"` (copies the skill directory). Each agent install is attempted
/// independently; failures are collected in the `failed` list rather than
/// short-circuiting the entire batch.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn batch_install_to_agents(
    state: State<'_, AppState>,
    skill_id: String,
    agent_ids: Vec<String>,
    method: Option<String>,
) -> IpcResult<BatchInstallResult> {
    operations::linker::batch_install_to_agents(&state, skill_id, agent_ids, method).await
}

/// Tauri command: install multiple Central skills to multiple platform or project targets.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn batch_install_central_skills(
    state: State<'_, AppState>,
    skill_ids: Vec<String>,
    agent_ids: Vec<String>,
    method: Option<String>,
    project_path: Option<String>,
) -> IpcResult<CentralBatchInstallResult> {
    operations::linker::batch_install_central_skills(
        &state,
        skill_ids,
        agent_ids,
        method,
        project_path,
    )
    .await
}
