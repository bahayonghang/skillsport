//! Thin Tauri adapters over `skillport_core::operations::github_import`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use crate::event_bridge::TauriEventSink;
use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::github_import::{
    GitHubPatState, GitHubPatTestResult, GitHubRepoImportResult, GitHubRepoPreview, GitHubRepoRef,
    GitHubSkillImportSelection,
};
use skillport_core::AppState;
use tauri::{AppHandle, State};

/// Preview a repository import. Success is read-only and writes no Operation
/// Log row; a failure writes one terminal row (`FailureOnly`) so the user can
/// find why GitHub refused or could not be reached.
#[tauri::command]
pub async fn preview_github_repo_import(
    state: State<'_, AppState>,
    repo_url: String,
    branch: Option<String>,
) -> IpcResult<GitHubRepoPreview> {
    operations::github_import::preview_github_repo_import(&state, repo_url, branch).await
}

/// Import the skills confirmed in a registered preview snapshot.
///
/// `previewId` is required for every target. The command never falls back to
/// re-resolving the repository URL, so a branch that moved after preview cannot
/// change what is imported.
#[tauri::command]
pub async fn import_github_repo_skills(
    app: AppHandle,
    state: State<'_, AppState>,
    preview_id: String,
    repo_url: String,
    branch: Option<String>,
    selections: Vec<GitHubSkillImportSelection>,
) -> IpcResult<GitHubRepoImportResult> {
    operations::github_import::import_github_repo_skills(
        TauriEventSink::shared(&app),
        &state,
        preview_id,
        repo_url,
        branch,
        selections,
    )
    .await
}

#[tauri::command]
pub async fn fetch_github_skill_markdown(
    state: State<'_, AppState>,
    preview_id: String,
    repo: GitHubRepoRef,
    source_path: String,
) -> IpcResult<String> {
    operations::github_import::fetch_github_skill_markdown(&state, preview_id, repo, source_path)
        .await
}

#[tauri::command]
pub async fn discard_github_repo_preview_snapshot(
    state: State<'_, AppState>,
    preview_id: String,
) -> IpcResult<()> {
    operations::github_import::discard_github_repo_preview_snapshot(&state, preview_id).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_github_pat(state: State<'_, AppState>) -> IpcResult<GitHubPatState> {
    operations::github_import::get_github_pat(&state).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn set_github_pat(
    state: State<'_, AppState>,
    value: String,
) -> IpcResult<GitHubPatState> {
    operations::github_import::set_github_pat(&state, value).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn clear_github_pat(state: State<'_, AppState>) -> IpcResult<GitHubPatState> {
    operations::github_import::clear_github_pat(&state).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn test_github_pat(state: State<'_, AppState>) -> IpcResult<GitHubPatTestResult> {
    operations::github_import::test_github_pat(&state).await
}
