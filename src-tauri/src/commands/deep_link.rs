//! Thin Tauri adapters over `skillport_core::operations::deep_link`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use crate::event_bridge::TauriEventSink;
use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::deep_link::ImportIntentState;
use tauri::{AppHandle, State};

#[tauri::command]
pub fn mark_import_intent_frontend_ready(
    app: AppHandle,
    state: State<'_, ImportIntentState>,
) -> IpcResult<()> {
    operations::deep_link::mark_import_intent_frontend_ready(TauriEventSink::shared(&app), &state)
}
