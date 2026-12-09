//! Thin Tauri adapters over `skillport_core::operations::central_updates`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use crate::event_bridge::TauriEventSink;
use skillport_core::db::SkillUpdateState;
use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::central_updates::{
    CentralRepositorySyncApplyResult, CentralRepositorySyncDecisions, CentralRepositorySyncPreview,
    CentralSkillUpdateResult,
};
use skillport_core::AppState;
use tauri::{AppHandle, State};

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_central_skill_update_states(
    state: State<'_, AppState>,
) -> IpcResult<Vec<SkillUpdateState>> {
    operations::central_updates::get_central_skill_update_states(&state).await
}

#[tauri::command]
#[deprecated(
    note = "Use refresh_skill_update_inventory + apply_skill_update_decisions instead. See plans/update-mechanism-overhaul-plan.md."
)]
#[allow(deprecated)]
pub async fn check_central_skill_updates(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    skill_ids: Option<Vec<String>>,
) -> IpcResult<Vec<SkillUpdateState>> {
    operations::central_updates::check_central_skill_updates(
        TauriEventSink::shared(&app),
        &state,
        job_id,
        skill_ids,
    )
    .await
}

#[tauri::command]
#[deprecated(
    note = "Use refresh_skill_update_inventory with scope=Repositories instead. See plans/update-mechanism-overhaul-plan.md."
)]
#[allow(deprecated)]
pub async fn check_central_repository_sync(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    repository_ids: Vec<String>,
    skill_ids: Option<Vec<String>>,
) -> IpcResult<CentralRepositorySyncPreview> {
    operations::central_updates::check_central_repository_sync(
        TauriEventSink::shared(&app),
        &state,
        job_id,
        repository_ids,
        skill_ids,
    )
    .await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
#[deprecated(
    note = "Use apply_skill_update_decisions instead. See plans/update-mechanism-overhaul-plan.md."
)]
#[allow(deprecated)]
pub async fn apply_central_repository_sync(
    app: AppHandle,
    state: State<'_, AppState>,
    decisions: CentralRepositorySyncDecisions,
) -> IpcResult<CentralRepositorySyncApplyResult> {
    operations::central_updates::apply_central_repository_sync(
        TauriEventSink::shared(&app),
        &state,
        decisions,
    )
    .await
}

#[tauri::command]
#[deprecated(
    note = "Use apply_skill_update_decisions with `updates` field instead. See plans/update-mechanism-overhaul-plan.md."
)]
#[allow(deprecated)]
pub async fn update_central_skills(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    skill_ids: Vec<String>,
) -> IpcResult<CentralSkillUpdateResult> {
    operations::central_updates::update_central_skills(
        TauriEventSink::shared(&app),
        &state,
        job_id,
        skill_ids,
    )
    .await
}

#[tauri::command]
pub async fn cancel_central_skill_updates(
    state: State<'_, AppState>,
    job_id: String,
) -> IpcResult<()> {
    operations::central_updates::cancel_central_skill_updates(&state, job_id).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
#[deprecated(
    note = "Use apply_skill_update_decisions with `keep_missing` field instead. See plans/update-mechanism-overhaul-plan.md."
)]
#[allow(deprecated)]
pub async fn keep_remote_missing_central_skills(
    state: State<'_, AppState>,
    skill_ids: Vec<String>,
) -> IpcResult<Vec<String>> {
    operations::central_updates::keep_remote_missing_central_skills(&state, skill_ids).await
}
