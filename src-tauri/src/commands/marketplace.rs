//! Thin Tauri adapters over `skillport_core::operations::marketplace`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use crate::event_bridge::TauriEventSink;
use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::ai_provider;
use skillport_core::services::ai_provider::AiConnectionTestResult;
use skillport_core::services::marketplace::{
    MarketplaceSkill, SkillRegistry, SkillsShFileEntry, SkillsShSkill, SyncRegistryOptions,
};
use skillport_core::AppState;
use std::collections::HashMap;
use tauri::{AppHandle, State};

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn list_registries(state: State<'_, AppState>) -> IpcResult<Vec<SkillRegistry>> {
    operations::marketplace::list_registries(&state).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn add_registry(
    state: State<'_, AppState>,
    name: String,
    source_type: String,
    url: String,
) -> IpcResult<SkillRegistry> {
    operations::marketplace::add_registry(&state, name, source_type, url).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn remove_registry(state: State<'_, AppState>, registry_id: String) -> IpcResult<()> {
    operations::marketplace::remove_registry(&state, registry_id).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn sync_registry(
    state: State<'_, AppState>,
    registry_id: String,
) -> IpcResult<Vec<MarketplaceSkill>> {
    operations::marketplace::sync_registry(&state, registry_id).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn sync_registry_with_options(
    state: State<'_, AppState>,
    registry_id: String,
    options: Option<SyncRegistryOptions>,
) -> IpcResult<Vec<MarketplaceSkill>> {
    operations::marketplace::sync_registry_with_options(&state, registry_id, options).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn search_marketplace_skills(
    state: State<'_, AppState>,
    registry_id: Option<String>,
    query: Option<String>,
) -> IpcResult<Vec<MarketplaceSkill>> {
    operations::marketplace::search_marketplace_skills(&state, registry_id, query).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn install_marketplace_skill(
    state: State<'_, AppState>,
    skill_id: String,
) -> IpcResult<()> {
    operations::marketplace::install_marketplace_skill(&state, skill_id).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn search_skills_sh(
    state: State<'_, AppState>,
    query: String,
    limit: Option<u32>,
) -> IpcResult<Vec<SkillsShSkill>> {
    operations::marketplace::search_skills_sh(&state, query, limit).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn resolve_skills_sh_url(
    state: State<'_, AppState>,
    source: String,
    skill_id: String,
) -> IpcResult<String> {
    operations::marketplace::resolve_skills_sh_url(&state, source, skill_id).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn browse_skills_sh_directory(
    state: State<'_, AppState>,
    source: String,
    skill_id: String,
) -> IpcResult<Vec<SkillsShFileEntry>> {
    operations::marketplace::browse_skills_sh_directory(&state, source, skill_id).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn read_skills_sh_file(
    state: State<'_, AppState>,
    source: String,
    file_path: String,
) -> IpcResult<String> {
    operations::marketplace::read_skills_sh_file(&state, source, file_path).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn install_from_skills_sh(
    state: State<'_, AppState>,
    source: String,
    skill_id: String,
) -> IpcResult<String> {
    operations::marketplace::install_from_skills_sh(&state, source, skill_id).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn explain_skill(state: State<'_, AppState>, content: String) -> IpcResult<String> {
    operations::marketplace::explain_skill(&state, content).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn test_ai_connection(state: State<'_, AppState>) -> IpcResult<AiConnectionTestResult> {
    operations::marketplace::test_ai_connection(&state).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_skill_explanation(
    state: State<'_, AppState>,
    skill_id: String,
    lang: String,
) -> IpcResult<Option<ai_provider::SkillExplanation>> {
    operations::marketplace::get_skill_explanation(&state, skill_id, lang).await
}

#[tauri::command]
pub async fn get_skill_explanation_summaries(
    state: State<'_, AppState>,
    skill_ids: Vec<String>,
    lang: String,
) -> IpcResult<HashMap<String, String>> {
    operations::marketplace::get_skill_explanation_summaries(&state, skill_ids, lang).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn explain_skill_stream(
    state: State<'_, AppState>,
    app: AppHandle,
    skill_id: String,
    content: String,
    lang: String,
) -> IpcResult<()> {
    operations::marketplace::explain_skill_stream(
        &state,
        TauriEventSink::shared(&app),
        skill_id,
        content,
        lang,
    )
    .await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn refresh_skill_explanation(
    state: State<'_, AppState>,
    app: AppHandle,
    skill_id: String,
    content: String,
    lang: String,
) -> IpcResult<()> {
    operations::marketplace::refresh_skill_explanation(
        &state,
        TauriEventSink::shared(&app),
        skill_id,
        content,
        lang,
    )
    .await
}
