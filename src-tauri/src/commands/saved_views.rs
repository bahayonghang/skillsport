//! Thin Tauri adapters over `skillport_core::operations::saved_views`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use skillport_core::db::SavedView;
use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::saved_views::*;
use skillport_core::AppState;
use tauri::State;

#[tauri::command]
pub async fn list_saved_views(state: State<'_, AppState>) -> IpcResult<Vec<SavedView>> {
    operations::saved_views::list_saved_views(&state).await
}

#[tauri::command]
pub async fn create_saved_view(
    state: State<'_, AppState>,
    input: CreateSavedViewInput,
) -> IpcResult<SavedView> {
    operations::saved_views::create_saved_view(&state, input).await
}

#[tauri::command]
pub async fn update_saved_view(
    state: State<'_, AppState>,
    id: String,
    input: UpdateSavedViewInput,
) -> IpcResult<SavedView> {
    operations::saved_views::update_saved_view(&state, id, input).await
}

#[tauri::command]
pub async fn delete_saved_view(state: State<'_, AppState>, id: String) -> IpcResult<()> {
    operations::saved_views::delete_saved_view(&state, id).await
}

#[tauri::command]
pub async fn reorder_saved_views(state: State<'_, AppState>, ids: Vec<String>) -> IpcResult<()> {
    operations::saved_views::reorder_saved_views(&state, ids).await
}
