//! Thin Tauri adapters over `skillport_core::operations::rules`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::rules::*;
use skillport_core::AppState;
use tauri::State;

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn list_rules(state: State<'_, AppState>, target_id: String) -> IpcResult<RulesSnapshot> {
    operations::rules::list_rules(&state, target_id).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn read_rule(
    state: State<'_, AppState>,
    target_id: String,
    name: String,
) -> IpcResult<RuleDetail> {
    operations::rules::read_rule(&state, target_id, name).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn preview_rules_import(
    state: State<'_, AppState>,
    target_id: String,
) -> IpcResult<RulesImportPreview> {
    operations::rules::preview_rules_import(&state, target_id).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn import_existing_rules(
    state: State<'_, AppState>,
    target_id: String,
    entries: Vec<RuleImportEntry>,
) -> IpcResult<RulesImportResult> {
    operations::rules::import_existing_rules(&state, target_id, entries).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn create_rule(
    state: State<'_, AppState>,
    target_id: String,
    name: String,
    description: String,
    body: String,
) -> IpcResult<RuleDetail> {
    operations::rules::create_rule(&state, target_id, name, description, body).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn save_rule(
    state: State<'_, AppState>,
    target_id: String,
    name: String,
    body: String,
    expected_revision: String,
) -> IpcResult<RuleDetail> {
    operations::rules::save_rule(&state, target_id, name, body, expected_revision).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn set_rule_target_enabled(
    state: State<'_, AppState>,
    target_id: String,
    name: String,
    tool: RuleTool,
    enabled: bool,
    expected_destination_fingerprint: Option<String>,
) -> IpcResult<RuleDetail> {
    operations::rules::set_rule_target_enabled(
        &state,
        target_id,
        name,
        tool,
        enabled,
        expected_destination_fingerprint,
    )
    .await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn delete_rule(
    state: State<'_, AppState>,
    target_id: String,
    name: String,
    expected_revision: String,
) -> IpcResult<RuleMutationResult> {
    operations::rules::delete_rule(&state, target_id, name, expected_revision).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn recover_rule_operation(
    state: State<'_, AppState>,
    target_id: String,
    operation_id: String,
) -> IpcResult<RuleMutationResult> {
    operations::rules::recover_rule_operation(&state, target_id, operation_id).await
}
