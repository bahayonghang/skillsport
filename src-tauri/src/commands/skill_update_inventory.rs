//! Thin Tauri adapters over `skillport_core::operations::skill_update_inventory`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use crate::event_bridge::TauriEventSink;
use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::central_updates::inventory::{
    DeletedPlatformCopyGroup, ForceRepositoryMirrorRequest, ForceRepositoryMirrorResult,
    ForceSkillUpdateRequest, ForceSkillUpdateResult, PlatformDuplicateGroup, SkillRefreshMode,
    SkillRefreshScope, SkillUpdateApplyResult, SkillUpdateDecisions, SkillUpdateInventory,
};
use skillport_core::AppState;
use tauri::{AppHandle, State};

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn refresh_skill_update_inventory(
    app: AppHandle,
    state: State<'_, AppState>,
    scope: SkillRefreshScope,
    operation_id: String,
) -> IpcResult<SkillUpdateInventory> {
    operations::skill_update_inventory::refresh_skill_update_inventory(
        TauriEventSink::shared(&app),
        &state,
        scope,
        operation_id,
    )
    .await
}

/// Re-check only the given repositories and merge the result into the
/// inventory stored for `scope`. `mode_override` lets a failed row that needs a
/// keep-or-delete decision be re-checked in incremental mode without changing
/// the panel's own mode.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn retry_failed_update_repositories(
    app: AppHandle,
    state: State<'_, AppState>,
    scope: SkillRefreshScope,
    repository_ids: Vec<String>,
    mode_override: Option<SkillRefreshMode>,
    operation_id: String,
) -> IpcResult<SkillUpdateInventory> {
    operations::skill_update_inventory::retry_failed_update_repositories(
        TauriEventSink::shared(&app),
        &state,
        scope,
        repository_ids,
        mode_override,
        operation_id,
    )
    .await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_skill_update_inventory(
    state: State<'_, AppState>,
    scope: Option<SkillRefreshScope>,
) -> IpcResult<SkillUpdateInventory> {
    operations::skill_update_inventory::get_skill_update_inventory(&state, scope).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn clear_skill_update_inventory(
    state: State<'_, AppState>,
    scope: Option<SkillRefreshScope>,
) -> IpcResult<()> {
    operations::skill_update_inventory::clear_skill_update_inventory(&state, scope).await
}

#[tauri::command]
pub async fn apply_skill_update_decisions(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    decisions: SkillUpdateDecisions,
) -> IpcResult<SkillUpdateApplyResult> {
    operations::skill_update_inventory::apply_skill_update_decisions(
        TauriEventSink::shared(&app),
        &state,
        job_id,
        decisions,
    )
    .await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn force_update_central_skills(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    request: ForceSkillUpdateRequest,
) -> IpcResult<ForceSkillUpdateResult> {
    operations::skill_update_inventory::force_update_central_skills(
        TauriEventSink::shared(&app),
        &state,
        job_id,
        request,
    )
    .await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn force_mirror_central_repositories(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    request: ForceRepositoryMirrorRequest,
) -> IpcResult<ForceRepositoryMirrorResult> {
    operations::skill_update_inventory::force_mirror_central_repositories(
        TauriEventSink::shared(&app),
        &state,
        job_id,
        request,
    )
    .await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn scan_platform_duplicate_skills(
    state: State<'_, AppState>,
    agent_ids: Option<Vec<String>>,
) -> IpcResult<Vec<PlatformDuplicateGroup>> {
    operations::skill_update_inventory::scan_platform_duplicate_skills(&state, agent_ids).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn scan_deleted_platform_copies(
    state: State<'_, AppState>,
    agent_ids: Option<Vec<String>>,
) -> IpcResult<Vec<DeletedPlatformCopyGroup>> {
    operations::skill_update_inventory::scan_deleted_platform_copies(&state, agent_ids).await
}
