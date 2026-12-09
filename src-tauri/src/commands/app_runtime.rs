//! Thin Tauri adapters over `skillport_core::operations::app_runtime`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use skillport_core::operations;
use skillport_core::operations::app_runtime::AppRuntimeInfo;

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub fn get_app_runtime_info() -> AppRuntimeInfo {
    operations::app_runtime::get_app_runtime_info()
}
