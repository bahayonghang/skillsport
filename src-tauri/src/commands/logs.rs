//! Thin Tauri adapters over `skillport_core::operations::logs`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use skillport_core::db::{
    DailyOperationCount, OperationLogEntry, OperationLogFilter, OperationLogPage,
};
use skillport_core::ipc_error::IpcResult;
use skillport_core::logging::{
    FrontendRuntimeLogPayload, RuntimeLogClearRequest, RuntimeLogFile, RuntimeLogReadRequest,
    RuntimeLogReadResult,
};
use skillport_core::operations;
use skillport_core::operations::logs::DataChangeMarker;
use skillport_core::services::central_operation::{
    PendingOperationSummary, PreparedDeleteReconciliationPreview,
};
use skillport_core::AppState;
use tauri::State;

#[tauri::command]
pub async fn list_operation_logs(
    state: State<'_, AppState>,
    filter: OperationLogFilter,
) -> IpcResult<OperationLogPage> {
    operations::logs::list_operation_logs(&state, filter).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_data_change_marker(state: State<'_, AppState>) -> IpcResult<DataChangeMarker> {
    operations::logs::get_data_change_marker(&state).await
}

#[tauri::command]
pub async fn get_operation_log(
    state: State<'_, AppState>,
    log_id: String,
) -> IpcResult<Option<OperationLogEntry>> {
    operations::logs::get_operation_log(&state, log_id).await
}

#[tauri::command]
pub async fn clear_operation_logs(
    state: State<'_, AppState>,
    filter: OperationLogFilter,
) -> IpcResult<u64> {
    operations::logs::clear_operation_logs(&state, filter).await
}

#[tauri::command]
pub async fn export_operation_logs(
    state: State<'_, AppState>,
    filter: OperationLogFilter,
) -> IpcResult<String> {
    operations::logs::export_operation_logs(&state, filter).await
}

#[tauri::command]
pub async fn list_pending_fs_db_operations(
    state: State<'_, AppState>,
) -> IpcResult<Vec<PendingOperationSummary>> {
    operations::logs::list_pending_fs_db_operations(&state).await
}

#[tauri::command]
pub async fn retry_fs_db_operation(
    state: State<'_, AppState>,
    operation_id: String,
) -> IpcResult<Vec<PendingOperationSummary>> {
    operations::logs::retry_fs_db_operation(&state, operation_id).await
}

#[tauri::command]
pub async fn preview_fs_db_operation_reconciliation(
    state: State<'_, AppState>,
    operation_id: String,
) -> IpcResult<PreparedDeleteReconciliationPreview> {
    operations::logs::preview_fs_db_operation_reconciliation(&state, operation_id).await
}

#[tauri::command]
pub async fn reconcile_fs_db_operation(
    state: State<'_, AppState>,
    operation_id: String,
) -> IpcResult<Vec<PendingOperationSummary>> {
    operations::logs::reconcile_fs_db_operation(&state, operation_id).await
}

/// 仪表盘每日操作数聚合：窗口为本机今天起向前 `days - 1` 天，按本地日历日
/// 分桶并零值填充。`days` 由 repo 层 clamp 到 1..=60。
#[tauri::command]
pub async fn get_daily_operation_counts(
    state: State<'_, AppState>,
    days: u32,
) -> IpcResult<Vec<DailyOperationCount>> {
    operations::logs::get_daily_operation_counts(&state, days).await
}

#[tauri::command]
pub fn list_runtime_log_files() -> IpcResult<Vec<RuntimeLogFile>> {
    operations::logs::list_runtime_log_files()
}

#[tauri::command]
pub fn read_runtime_log_file(request: RuntimeLogReadRequest) -> IpcResult<RuntimeLogReadResult> {
    operations::logs::read_runtime_log_file(request)
}

#[tauri::command]
pub async fn export_runtime_log_file(
    state: State<'_, AppState>,
    file_name: String,
) -> IpcResult<String> {
    operations::logs::export_runtime_log_file(&state, file_name).await
}

#[tauri::command]
pub async fn clear_runtime_logs(
    state: State<'_, AppState>,
    request: RuntimeLogClearRequest,
) -> IpcResult<u64> {
    operations::logs::clear_runtime_logs(&state, request).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub fn record_frontend_runtime_log(payload: FrontendRuntimeLogPayload) {
    operations::logs::record_frontend_runtime_log(payload)
}
