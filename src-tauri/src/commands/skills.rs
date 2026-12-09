//! Thin Tauri adapters over `skillport_core::operations::skills`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use skillport_core::db::SkillForAgent;
use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::central_skills::{
    BatchDeleteCentralSkillPreviewResult, BatchDeleteCentralSkillRequest,
    BatchDeleteCentralSkillResult, CentralSkillsPage, CentralSkillsPageRequest,
    DeleteCentralSkillResult, DeleteSkillRepositoryPreview, DeleteSkillRepositoryResult,
    DirectoryTreeEntry, ResetUnknownSourceSkillsPreview, SkillDetail, SkillWithLinks,
};
use skillport_core::AppState;
use tauri::State;

/// Tauri command: return all skills installed for a given agent, including
/// installation metadata needed by the platform-view skill cards.
#[tauri::command]
pub async fn get_skills_by_agent(
    state: State<'_, AppState>,
    agent_id: String,
) -> IpcResult<Vec<SkillForAgent>> {
    operations::skills::get_skills_by_agent(&state, agent_id).await
}

/// Tauri command: return all Central Skills with per-platform link status.
#[tauri::command]
pub async fn get_central_skills(state: State<'_, AppState>) -> IpcResult<Vec<SkillWithLinks>> {
    operations::skills::get_central_skills(&state).await
}

#[tauri::command]
pub async fn get_central_skills_page(
    state: State<'_, AppState>,
    request: CentralSkillsPageRequest,
) -> IpcResult<CentralSkillsPage> {
    operations::skills::get_central_skills_page(&state, request).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn preview_delete_central_skills(
    state: State<'_, AppState>,
    skill_ids: Vec<String>,
) -> IpcResult<BatchDeleteCentralSkillPreviewResult> {
    operations::skills::preview_delete_central_skills(&state, skill_ids).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn delete_central_skill(
    state: State<'_, AppState>,
    skill_id: String,
    remove_agent_ids: Vec<String>,
    force: Option<bool>,
) -> IpcResult<DeleteCentralSkillResult> {
    operations::skills::delete_central_skill(&state, skill_id, remove_agent_ids, force).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn delete_central_skills(
    state: State<'_, AppState>,
    requests: Vec<BatchDeleteCentralSkillRequest>,
) -> IpcResult<BatchDeleteCentralSkillResult> {
    operations::skills::delete_central_skills(&state, requests).await
}

#[tauri::command]
pub async fn preview_reset_unknown_source_skills(
    state: State<'_, AppState>,
) -> IpcResult<ResetUnknownSourceSkillsPreview> {
    operations::skills::preview_reset_unknown_source_skills(&state).await
}

#[tauri::command]
pub async fn reset_unknown_source_skills(
    state: State<'_, AppState>,
    skill_ids: Vec<String>,
    remove_copy_agent_ids: Vec<String>,
) -> IpcResult<BatchDeleteCentralSkillResult> {
    operations::skills::reset_unknown_source_skills(&state, skill_ids, remove_copy_agent_ids).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn preview_delete_skill_repository(
    state: State<'_, AppState>,
    repository_id: String,
) -> IpcResult<DeleteSkillRepositoryPreview> {
    operations::skills::preview_delete_skill_repository(&state, repository_id).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn delete_skill_repository(
    state: State<'_, AppState>,
    repository_id: String,
    requests: Vec<BatchDeleteCentralSkillRequest>,
) -> IpcResult<DeleteSkillRepositoryResult> {
    operations::skills::delete_skill_repository(&state, repository_id, requests).await
}

/// Tauri command: return detailed information about a skill, including all
/// installation records across agents. Each installation includes `installed_at`
/// (the `created_at` timestamp from the DB, renamed for frontend clarity).
#[tauri::command]
pub async fn get_skill_detail(
    state: State<'_, AppState>,
    skill_id: String,
    agent_id: Option<String>,
    row_id: Option<String>,
) -> IpcResult<SkillDetail> {
    operations::skills::get_skill_detail(&state, skill_id, agent_id, row_id).await
}

/// Tauri command: read and return the raw content of a skill's `SKILL.md` file.
#[tauri::command]
pub async fn read_skill_content(state: State<'_, AppState>, skill_id: String) -> IpcResult<String> {
    operations::skills::read_skill_content(&state, skill_id).await
}

#[tauri::command]
pub async fn read_file_by_path(
    state: State<'_, AppState>,
    path: String,
    skill_id: Option<String>,
    agent_id: Option<String>,
    row_id: Option<String>,
) -> IpcResult<String> {
    operations::skills::read_file_by_path(&state, path, skill_id, agent_id, row_id).await
}

#[tauri::command]
pub async fn open_in_file_manager(
    state: State<'_, AppState>,
    path: String,
    skill_id: Option<String>,
    agent_id: Option<String>,
    row_id: Option<String>,
) -> IpcResult<()> {
    operations::skills::open_in_file_manager(&state, path, skill_id, agent_id, row_id).await
}

#[tauri::command]
pub async fn list_directory_tree(
    state: State<'_, AppState>,
    path: String,
    skill_id: Option<String>,
    agent_id: Option<String>,
    row_id: Option<String>,
) -> IpcResult<Vec<DirectoryTreeEntry>> {
    operations::skills::list_directory_tree(&state, path, skill_id, agent_id, row_id).await
}
