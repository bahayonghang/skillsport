//! Thin Tauri adapters over `skillport_core::operations::collections`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use skillport_core::db::Collection;
use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::collections::*;
use skillport_core::services::installation::BatchInstallResult;
use skillport_core::AppState;
use tauri::State;

/// Tauri command: create a new collection.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn create_collection(
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
) -> IpcResult<Collection> {
    operations::collections::create_collection(&state, name, description).await
}

/// Tauri command: return all collections.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_collections(state: State<'_, AppState>) -> IpcResult<Vec<Collection>> {
    operations::collections::get_collections(&state).await
}

/// Tauri command: return a collection with its member skills.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_collection_detail(
    state: State<'_, AppState>,
    collection_id: String,
) -> IpcResult<CollectionDetail> {
    operations::collections::get_collection_detail(&state, collection_id).await
}

/// Tauri command: add a skill to a collection.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn add_skill_to_collection(
    state: State<'_, AppState>,
    collection_id: String,
    skill_id: String,
) -> IpcResult<()> {
    operations::collections::add_skill_to_collection(&state, collection_id, skill_id).await
}

/// Tauri command: remove a skill from a collection.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn remove_skill_from_collection(
    state: State<'_, AppState>,
    collection_id: String,
    skill_id: String,
) -> IpcResult<()> {
    operations::collections::remove_skill_from_collection(&state, collection_id, skill_id).await
}

/// Tauri command: delete a collection.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn delete_collection(state: State<'_, AppState>, collection_id: String) -> IpcResult<()> {
    operations::collections::delete_collection(&state, collection_id).await
}

/// Tauri command: update a collection's name and description.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn update_collection(
    state: State<'_, AppState>,
    collection_id: String,
    name: String,
    description: Option<String>,
) -> IpcResult<Collection> {
    operations::collections::update_collection(&state, collection_id, name, description).await
}

/// Tauri command: install all skills in a collection to the given agents.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn batch_install_collection(
    state: State<'_, AppState>,
    collection_id: String,
    agent_ids: Vec<String>,
) -> IpcResult<BatchInstallResult> {
    operations::collections::batch_install_collection(&state, collection_id, agent_ids).await
}

/// Tauri command: export a collection to a JSON string.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn export_collection(
    state: State<'_, AppState>,
    collection_id: String,
) -> IpcResult<String> {
    operations::collections::export_collection(&state, collection_id).await
}

/// Tauri command: import a collection from a JSON string.
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn import_collection(state: State<'_, AppState>, json: String) -> IpcResult<Collection> {
    operations::collections::import_collection(&state, json).await
}
