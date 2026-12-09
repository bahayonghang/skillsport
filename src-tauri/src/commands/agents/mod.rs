//! Thin Tauri adapters over `skillport_core::operations::agents`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::agents::*;
use skillport_core::AppState;
use tauri::State;

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_agents(state: State<'_, AppState>) -> IpcResult<Vec<AgentWithStatus>> {
    operations::agents::get_agents(&state).await
}

#[tauri::command]
pub async fn list_platform_paths(
    state: State<'_, AppState>,
) -> IpcResult<std::collections::HashMap<String, ResolvedPlatformPaths>> {
    operations::agents::list_platform_paths(&state).await
}

#[tauri::command]
pub async fn detect_agents(state: State<'_, AppState>) -> IpcResult<Vec<AgentWithStatus>> {
    operations::agents::detect_agents(&state).await
}

#[tauri::command]
pub async fn add_custom_agent(
    state: State<'_, AppState>,
    config: CustomAgentConfig,
) -> IpcResult<AgentWithStatus> {
    operations::agents::add_custom_agent(&state, config).await
}

#[tauri::command]
pub async fn update_custom_agent(
    state: State<'_, AppState>,
    agent_id: String,
    config: UpdateCustomAgentConfig,
) -> IpcResult<AgentWithStatus> {
    operations::agents::update_custom_agent(&state, agent_id, config).await
}

#[tauri::command]
pub async fn remove_custom_agent(state: State<'_, AppState>, agent_id: String) -> IpcResult<()> {
    operations::agents::remove_custom_agent(&state, agent_id).await
}

#[tauri::command]
pub async fn set_agent_enabled(
    state: State<'_, AppState>,
    agent_id: String,
    is_enabled: bool,
) -> IpcResult<AgentWithStatus> {
    operations::agents::set_agent_enabled(&state, agent_id, is_enabled).await
}
