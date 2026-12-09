//! Thin Tauri adapters over `skillport_core::operations::skills_cli`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use crate::event_bridge::TauriEventSink;
use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::skills_cli::updates::{
    SkillsCliApplyRecoveryResult, SkillsCliApplyResult, SkillsCliApplyUpdateRequest,
    SkillsCliUpdateInventory,
};
use skillport_core::services::skills_cli::{
    SkillsCliAddResult, SkillsCliDoctorReport, SkillsCliGlobalSnapshot, SkillsCliInstallTarget,
    SkillsCliPlacement, SkillsCliPlacementBatchItem, SkillsCliPlacementMutationOutcome,
    SkillsCliRemovePlan, SkillsCliRemoveResult, SkillsCliSkillDoc, SkillsCliSourcePreview,
};
use skillport_core::AppState;
use tauri::{AppHandle, State};

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_doctor(state: State<'_, AppState>) -> IpcResult<SkillsCliDoctorReport> {
    operations::skills_cli::skills_cli_doctor(&state).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_list_global(
    state: State<'_, AppState>,
) -> IpcResult<SkillsCliGlobalSnapshot> {
    operations::skills_cli::skills_cli_list_global(&state).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_install_targets(
    state: State<'_, AppState>,
) -> IpcResult<Vec<SkillsCliInstallTarget>> {
    operations::skills_cli::skills_cli_install_targets(&state).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_preview_source(
    state: State<'_, AppState>,
    source: String,
) -> IpcResult<SkillsCliSourcePreview> {
    operations::skills_cli::skills_cli_preview_source(&state, source).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_read_skill_md(
    state: State<'_, AppState>,
    skill_name: String,
) -> IpcResult<SkillsCliSkillDoc> {
    operations::skills_cli::skills_cli_read_skill_md(&state, skill_name).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_reveal_skill_folder(
    state: State<'_, AppState>,
    skill_name: String,
) -> IpcResult<()> {
    operations::skills_cli::skills_cli_reveal_skill_folder(&state, skill_name).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_export_inventory(
    state: State<'_, AppState>,
    path: String,
    json: String,
) -> IpcResult<()> {
    operations::skills_cli::skills_cli_export_inventory(&state, path, json).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn cancel_skills_cli_job(state: State<'_, AppState>, job_id: String) -> IpcResult<bool> {
    operations::skills_cli::cancel_skills_cli_job(&state, job_id).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_add_global(
    state: State<'_, AppState>,
    job_id: String,
    source: String,
    skill_names: Vec<String>,
    skillport_agent_ids: Vec<String>,
) -> IpcResult<SkillsCliAddResult> {
    operations::skills_cli::skills_cli_add_global(
        &state,
        job_id,
        source,
        skill_names,
        skillport_agent_ids,
    )
    .await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_remove_global(
    state: State<'_, AppState>,
    job_id: String,
    skill_name: String,
    force: bool,
) -> IpcResult<SkillsCliRemoveResult> {
    operations::skills_cli::skills_cli_remove_global(&state, job_id, skill_name, force).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_link_platform(
    state: State<'_, AppState>,
    job_id: String,
    skill_name: String,
    skillport_agent_id: String,
) -> IpcResult<SkillsCliPlacement> {
    operations::skills_cli::skills_cli_link_platform(&state, job_id, skill_name, skillport_agent_id)
        .await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_unlink_platform(
    state: State<'_, AppState>,
    job_id: String,
    skill_name: String,
    skillport_agent_id: String,
    force: bool,
) -> IpcResult<SkillsCliPlacement> {
    operations::skills_cli::skills_cli_unlink_platform(
        &state,
        job_id,
        skill_name,
        skillport_agent_id,
        force,
    )
    .await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_link_platform_batch(
    state: State<'_, AppState>,
    job_id: String,
    items: Vec<SkillsCliPlacementBatchItem>,
) -> IpcResult<SkillsCliPlacementMutationOutcome> {
    operations::skills_cli::skills_cli_link_platform_batch(&state, job_id, items).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_unlink_platform_batch(
    state: State<'_, AppState>,
    job_id: String,
    items: Vec<SkillsCliPlacementBatchItem>,
    force: bool,
) -> IpcResult<SkillsCliPlacementMutationOutcome> {
    operations::skills_cli::skills_cli_unlink_platform_batch(&state, job_id, items, force).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_preview_remove_global(
    state: State<'_, AppState>,
    skill_name: String,
) -> IpcResult<SkillsCliRemovePlan> {
    operations::skills_cli::skills_cli_preview_remove_global(&state, skill_name).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_check_updates(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
) -> IpcResult<SkillsCliUpdateInventory> {
    operations::skills_cli::skills_cli_check_updates(TauriEventSink::shared(&app), &state, job_id)
        .await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_update_inventory(
    state: State<'_, AppState>,
) -> IpcResult<SkillsCliUpdateInventory> {
    operations::skills_cli::skills_cli_update_inventory(&state).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_verify_update_baseline(
    state: State<'_, AppState>,
    job_id: String,
    skill_names: Vec<String>,
) -> IpcResult<SkillsCliUpdateInventory> {
    operations::skills_cli::skills_cli_verify_update_baseline(&state, job_id, skill_names).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_apply_updates(
    app: AppHandle,
    state: State<'_, AppState>,
    request: SkillsCliApplyUpdateRequest,
) -> IpcResult<SkillsCliApplyResult> {
    operations::skills_cli::skills_cli_apply_updates(TauriEventSink::shared(&app), &state, request)
        .await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn skills_cli_retry_update_recovery(
    state: State<'_, AppState>,
    job_id: String,
    operation_id: String,
) -> IpcResult<SkillsCliApplyRecoveryResult> {
    operations::skills_cli::skills_cli_retry_update_recovery(&state, job_id, operation_id).await
}
