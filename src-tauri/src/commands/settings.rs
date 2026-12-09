//! Thin Tauri adapters over `skillport_core::operations::settings`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use skillport_core::db::ScanDirectory;
use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::AppState;
use std::collections::HashMap;
use tauri::State;

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_scan_directories(state: State<'_, AppState>) -> IpcResult<Vec<ScanDirectory>> {
    operations::settings::get_scan_directories(&state).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn add_scan_directory(
    state: State<'_, AppState>,
    path: String,
    label: Option<String>,
) -> IpcResult<ScanDirectory> {
    operations::settings::add_scan_directory(&state, path, label).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn remove_scan_directory(state: State<'_, AppState>, path: String) -> IpcResult<()> {
    operations::settings::remove_scan_directory(&state, path).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn set_scan_directory_active(
    state: State<'_, AppState>,
    path: String,
    is_active: bool,
) -> IpcResult<()> {
    operations::settings::set_scan_directory_active(&state, path, is_active).await
}

#[tauri::command]
pub async fn get_setting(state: State<'_, AppState>, key: String) -> IpcResult<Option<String>> {
    operations::settings::get_setting(&state, key).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_settings(
    state: State<'_, AppState>,
    keys: Vec<String>,
) -> IpcResult<HashMap<String, Option<String>>> {
    operations::settings::get_settings(&state, keys).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_ai_api_key_state(
    state: State<'_, AppState>,
    provider: Option<String>,
) -> IpcResult<skillport_core::services::ai_provider::AiApiKeyState> {
    operations::settings::get_ai_api_key_state(&state, provider).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn set_ai_api_key(
    state: State<'_, AppState>,
    value: String,
    provider: Option<String>,
) -> IpcResult<skillport_core::services::ai_provider::AiApiKeyState> {
    operations::settings::set_ai_api_key(&state, value, provider).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn clear_ai_api_key(
    state: State<'_, AppState>,
    provider: Option<String>,
) -> IpcResult<skillport_core::services::ai_provider::AiApiKeyState> {
    operations::settings::clear_ai_api_key(&state, provider).await
}

#[tauri::command]
pub async fn set_setting(state: State<'_, AppState>, key: String, value: String) -> IpcResult<()> {
    operations::settings::set_setting(&state, key, value).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn set_settings(
    state: State<'_, AppState>,
    values: HashMap<String, String>,
) -> IpcResult<()> {
    operations::settings::set_settings(&state, values).await
}
