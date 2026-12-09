//! Thin Tauri adapters over `skillport_core::operations::tag_groups`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use skillport_core::db::TagGroup;
use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::tag_groups::*;
use skillport_core::AppState;
use tauri::State;

#[tauri::command]
pub async fn list_tag_groups(state: State<'_, AppState>) -> IpcResult<Vec<TagGroup>> {
    operations::tag_groups::list_tag_groups(&state).await
}

#[tauri::command]
pub async fn create_tag_group(
    state: State<'_, AppState>,
    input: CreateTagGroupInput,
) -> IpcResult<TagGroup> {
    operations::tag_groups::create_tag_group(&state, input).await
}

#[tauri::command]
pub async fn update_tag_group(
    state: State<'_, AppState>,
    id: String,
    input: UpdateTagGroupInput,
) -> IpcResult<TagGroup> {
    operations::tag_groups::update_tag_group(&state, id, input).await
}

#[tauri::command]
pub async fn delete_tag_group(state: State<'_, AppState>, id: String) -> IpcResult<()> {
    operations::tag_groups::delete_tag_group(&state, id).await
}

#[tauri::command]
pub async fn reorder_tag_groups(state: State<'_, AppState>, ids: Vec<String>) -> IpcResult<()> {
    operations::tag_groups::reorder_tag_groups(&state, ids).await
}

#[tauri::command]
pub async fn set_tag_group(
    state: State<'_, AppState>,
    tag_id: String,
    group_id: Option<String>,
) -> IpcResult<()> {
    operations::tag_groups::set_tag_group(&state, tag_id, group_id).await
}
