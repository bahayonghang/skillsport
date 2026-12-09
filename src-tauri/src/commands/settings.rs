use crate::db::ScanDirectory;
use crate::observability::{OperationContext, OperationTarget, SafeDetailKey, SafeOperationResult};
use crate::services::settings::policy::{category_for_key, setting_audit_details, SettingCategory};
#[allow(unused_imports)]
pub use crate::services::settings::*;
use crate::AppState;
use crate::OperationRunner;
use std::collections::HashMap;
use tauri::State;

// ─── Tauri Commands ───────────────────────────────────────────────────────────

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_scan_directories(
    state: State<'_, AppState>,
) -> crate::ipc_error::IpcResult<Vec<ScanDirectory>> {
    crate::ipc_boundary_async!("get_scan_directories", {
        let pool = state.active_db().await?;
        crate::services::settings::get_scan_directories(&pool)
            .await
            .map_err(|e| e.to_string())
    })
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn add_scan_directory(
    state: State<'_, AppState>,
    path: String,
    label: Option<String>,
) -> crate::ipc_error::IpcResult<ScanDirectory> {
    crate::ipc_boundary_async!("add_scan_directory", {
        let request_context = state.resolve_target_context().await?;
        let active_target = request_context.target().clone();
        let (_, audit_target) = audit_target(&active_target);
        let pool = request_context.db().clone();
        let remote_home = active_target.remote_home();
        let definition = OperationRunner::definition("add_scan_directory");
        state
            .operations()
            .run_operation(
                definition,
                OperationContext::new(audit_target),
                |_| SafeOperationResult::succeeded("Scan directory added."),
                || async {
                    crate::services::settings::add_scan_directory_for_home(
                        &pool,
                        &path,
                        label.as_deref(),
                        remote_home,
                    )
                    .await
                    .map_err(|_| reviewed_failure(definition))
                },
            )
            .await
    })
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn remove_scan_directory(
    state: State<'_, AppState>,
    path: String,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("remove_scan_directory", {
        let request_context = state.resolve_target_context().await?;
        let active_target = request_context.target().clone();
        let (_, audit_target) = audit_target(&active_target);
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("remove_scan_directory");
        state
            .operations()
            .run_operation(
                definition,
                OperationContext::new(audit_target),
                |_| SafeOperationResult::succeeded("Scan directory removed."),
                || async {
                    crate::services::settings::remove_scan_directory(&pool, &path)
                        .await
                        .map_err(|_| reviewed_failure(definition))
                },
            )
            .await
    })
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn set_scan_directory_active(
    state: State<'_, AppState>,
    path: String,
    is_active: bool,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("set_scan_directory_active", {
        let request_context = state.resolve_target_context().await?;
        let active_target = request_context.target().clone();
        let (_, audit_target) = audit_target(&active_target);
        let pool = request_context.db().clone();
        let definition = OperationRunner::definition("set_scan_directory_active");
        state
            .operations()
            .run_operation(
                definition,
                OperationContext::new(audit_target),
                |_| {
                    SafeOperationResult::succeeded("Scan directory state updated.")
                        .flag(SafeDetailKey::Changed, true)
                },
                || async {
                    crate::services::settings::set_scan_directory_active(&pool, &path, is_active)
                        .await
                        .map_err(|_| reviewed_failure(definition))
                },
            )
            .await
    })
}

#[tauri::command]
pub async fn get_setting(
    state: State<'_, AppState>,
    key: String,
) -> crate::ipc_error::IpcResult<Option<String>> {
    crate::ipc_boundary_async!("get_setting", {
        crate::services::settings::get_setting(&state.db, &key)
            .await
            .map_err(|e| e.to_string())
    })
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_settings(
    state: State<'_, AppState>,
    keys: Vec<String>,
) -> crate::ipc_error::IpcResult<HashMap<String, Option<String>>> {
    crate::ipc_boundary_async!("get_settings", {
        crate::services::settings::get_settings(&state.db, &keys)
            .await
            .map_err(|e| e.to_string())
    })
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_ai_api_key_state(
    state: State<'_, AppState>,
    provider: Option<String>,
) -> crate::ipc_error::IpcResult<crate::services::ai_provider::AiApiKeyState> {
    crate::ipc_boundary_async!("get_ai_api_key_state", {
        crate::services::ai_provider::get_ai_api_key_state_impl(
            &state.db,
            state.secrets.as_ref(),
            provider.as_deref(),
        )
        .await
        .map_err(|e| e.to_string())
    })
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn set_ai_api_key(
    state: State<'_, AppState>,
    value: String,
    provider: Option<String>,
) -> crate::ipc_error::IpcResult<crate::services::ai_provider::AiApiKeyState> {
    crate::ipc_boundary_async!("set_ai_api_key", {
        let definition = OperationRunner::definition("set_ai_api_key");
        state
            .operations()
            .run_operation(
                definition,
                OperationContext::new(OperationTarget::local()),
                |_| {
                    SafeOperationResult::succeeded("AI API credential stored.")
                        .flag(SafeDetailKey::Changed, true)
                },
                || async {
                    crate::services::ai_provider::set_ai_api_key_impl(
                        &state.db,
                        state.secrets.as_ref(),
                        value,
                        provider.as_deref(),
                    )
                    .await
                    .map_err(|_| reviewed_failure(definition))
                },
            )
            .await
    })
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn clear_ai_api_key(
    state: State<'_, AppState>,
    provider: Option<String>,
) -> crate::ipc_error::IpcResult<crate::services::ai_provider::AiApiKeyState> {
    crate::ipc_boundary_async!("clear_ai_api_key", {
        let definition = OperationRunner::definition("clear_ai_api_key");
        state
            .operations()
            .run_operation(
                definition,
                OperationContext::new(OperationTarget::local()),
                |_| {
                    SafeOperationResult::succeeded("AI API credential cleared.")
                        .flag(SafeDetailKey::Changed, true)
                },
                || async {
                    crate::services::ai_provider::clear_ai_api_key_impl(
                        &state.db,
                        state.secrets.as_ref(),
                        provider.as_deref(),
                    )
                    .await
                    .map_err(|_| reviewed_failure(definition))
                },
            )
            .await
    })
}

#[tauri::command]
pub async fn set_setting(
    state: State<'_, AppState>,
    key: String,
    value: String,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("set_setting", {
        let definition = OperationRunner::definition("set_setting");
        let category = category_for_key(&key)
            .map(SettingCategory::as_str)
            .unwrap_or("forbidden");
        state
            .operations()
            .run_operation(
                definition,
                OperationContext::new(OperationTarget::local()),
                |_| {
                    SafeOperationResult::succeeded("Setting updated.")
                        .count(SafeDetailKey::AffectedCount, 1)
                        .flag(SafeDetailKey::Changed, true)
                        .stable(SafeDetailKey::Scope, category)
                },
                || async {
                    crate::services::settings::set_setting(&state.db, &key, &value)
                        .await
                        .map_err(|_| reviewed_failure(definition))
                },
            )
            .await
    })
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn set_settings(
    state: State<'_, AppState>,
    values: HashMap<String, String>,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("set_settings", {
        let definition = OperationRunner::definition("set_settings");
        let count = values.len() as u64;
        let category_count = setting_audit_details(values.keys().map(String::as_str), true)
            ["categories"]
            .as_array()
            .map_or(0, |categories| categories.len() as u64);
        state
            .operations()
            .run_operation(
                definition,
                OperationContext::new(OperationTarget::local()),
                move |_| {
                    SafeOperationResult::succeeded("Settings updated.")
                        .count(SafeDetailKey::AffectedCount, count)
                        .count(SafeDetailKey::RequestedCount, category_count)
                        .flag(SafeDetailKey::Changed, true)
                },
                || async {
                    crate::services::settings::set_settings(&state.db, &values)
                        .await
                        .map_err(|_| reviewed_failure(definition))
                },
            )
            .await
    })
}
