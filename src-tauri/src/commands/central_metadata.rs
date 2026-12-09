//! Thin Tauri adapters over `skillport_core::operations::central_metadata`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use crate::event_bridge::TauriEventSink;
use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::ai_tagging::{SkillTagSuggestion, SkillTagSuggestionResult};
use skillport_core::{
    db::{CentralTopTag, SkillAiTagReview, SkillRepository, SkillRepositoryWithStats, SkillTag},
    AppState,
};
use tauri::{AppHandle, State};

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_skill_repositories(
    state: State<'_, AppState>,
) -> IpcResult<Vec<SkillRepositoryWithStats>> {
    operations::central_metadata::get_skill_repositories(&state).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
#[allow(clippy::too_many_arguments)]
pub async fn create_or_update_skill_repository(
    state: State<'_, AppState>,
    id: Option<String>,
    name: String,
    source_type: Option<String>,
    owner: Option<String>,
    repo: Option<String>,
    branch: Option<String>,
    url: Option<String>,
    is_unknown: Option<bool>,
) -> IpcResult<SkillRepository> {
    operations::central_metadata::create_or_update_skill_repository(
        &state,
        id,
        name,
        source_type,
        owner,
        repo,
        branch,
        url,
        is_unknown,
    )
    .await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn assign_skills_to_repository(
    state: State<'_, AppState>,
    repository_id: String,
    skill_ids: Vec<String>,
) -> IpcResult<()> {
    operations::central_metadata::assign_skills_to_repository(&state, repository_id, skill_ids)
        .await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn set_skill_repository_pinned(
    state: State<'_, AppState>,
    repository_id: String,
    pinned: bool,
) -> IpcResult<SkillRepository> {
    operations::central_metadata::set_skill_repository_pinned(&state, repository_id, pinned).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_skill_tags(state: State<'_, AppState>) -> IpcResult<Vec<SkillTag>> {
    operations::central_metadata::get_skill_tags(&state).await
}

/// 仪表盘中央库热门标签 Top-N：`limit` 由 repo 层 clamp 到 1..=50。
#[tauri::command]
pub async fn get_central_top_tags(
    state: State<'_, AppState>,
    limit: u32,
) -> IpcResult<Vec<CentralTopTag>> {
    operations::central_metadata::get_central_top_tags(&state, limit).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn create_skill_tag(
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
    color: Option<String>,
) -> IpcResult<SkillTag> {
    operations::central_metadata::create_skill_tag(&state, name, description, color).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn assign_skill_tags(
    state: State<'_, AppState>,
    skill_ids: Vec<String>,
    tag_ids: Vec<String>,
) -> IpcResult<()> {
    operations::central_metadata::assign_skill_tags(&state, skill_ids, tag_ids).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn unassign_skill_tags(
    state: State<'_, AppState>,
    skill_id: String,
    tag_ids: Vec<String>,
) -> IpcResult<()> {
    operations::central_metadata::unassign_skill_tags(&state, skill_id, tag_ids).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_pending_ai_tag_reviews(
    state: State<'_, AppState>,
) -> IpcResult<Vec<SkillAiTagReview>> {
    operations::central_metadata::get_pending_ai_tag_reviews(&state).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn accept_ai_tag_review(
    state: State<'_, AppState>,
    skill_id: String,
    tag_ids: Vec<String>,
) -> IpcResult<()> {
    operations::central_metadata::accept_ai_tag_review(&state, skill_id, tag_ids).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skip_ai_tag_review(state: State<'_, AppState>, skill_id: String) -> IpcResult<()> {
    operations::central_metadata::skip_ai_tag_review(&state, skill_id).await
}

#[tauri::command]
pub async fn suggest_skill_tags(
    state: State<'_, AppState>,
    skill_id: String,
) -> IpcResult<Vec<SkillTagSuggestion>> {
    operations::central_metadata::suggest_skill_tags(&state, skill_id).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn bulk_suggest_skill_tags(
    app: AppHandle,
    state: State<'_, AppState>,
    skill_ids: Vec<String>,
) -> IpcResult<Vec<SkillTagSuggestionResult>> {
    operations::central_metadata::bulk_suggest_skill_tags(
        TauriEventSink::shared(&app),
        &state,
        skill_ids,
    )
    .await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn cancel_ai_tag_job(state: State<'_, AppState>, job_id: String) -> IpcResult<()> {
    operations::central_metadata::cancel_ai_tag_job(&state, job_id).await
}
