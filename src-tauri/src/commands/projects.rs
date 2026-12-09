//! Thin Tauri adapters over `skillport_core::operations::projects`:
//! argument translation and the call. Logging, error classification and
//! the service call live in the core operation.

use crate::event_bridge::TauriEventSink;
use skillport_core::ipc_error::IpcResult;
use skillport_core::operations;
use skillport_core::services::projects::{ProjectDto, ProjectSkillDto, ProjectUsingSkillDto};
use skillport_core::AppState;
use std::path::PathBuf;
use tauri::{AppHandle, State};

/// 弹原生文件夹选择对话框，返回用户挑选的项目根绝对路径。
/// 用户取消返回 `Ok(None)`，前端据此决定是否继续 add 流程。
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn pick_project_folder(
    app: AppHandle,
    state: State<'_, AppState>,
) -> IpcResult<Option<String>> {
    operations::projects::pick_project_folder(&state, pick_folder_with_dialog(app)).await
}

/// Native folder dialog through the Tauri dialog plugin.
async fn pick_folder_with_dialog(
    app: AppHandle,
) -> Result<Option<PathBuf>, operations::projects::FolderPickerUnavailable> {
    use tauri_plugin_dialog::DialogExt;

    let (tx, rx) = std::sync::mpsc::channel::<Option<PathBuf>>();
    app.dialog()
        .file()
        .set_title("选择项目根目录")
        .pick_folder(move |chosen| {
            let value = chosen.and_then(|p| p.as_path().map(PathBuf::from));
            let _ = tx.send(value);
        });
    tauri::async_runtime::spawn_blocking(move || rx.recv())
        .await
        .map_err(|_| operations::projects::FolderPickerUnavailable)?
        .map_err(|_| operations::projects::FolderPickerUnavailable)
}

/// add 项目：立即返回 ProjectDto（skill_count 初始为 0），扫描在后台异步执行，
/// 完成后 emit `project:scanned`。
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn add_project(
    state: State<'_, AppState>,
    app: AppHandle,
    path: String,
) -> IpcResult<ProjectDto> {
    operations::projects::add_project(&state, TauriEventSink::shared(&app), path).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn list_projects(state: State<'_, AppState>) -> IpcResult<Vec<ProjectDto>> {
    operations::projects::list_projects(&state).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn rename_project(state: State<'_, AppState>, id: String, name: String) -> IpcResult<()> {
    operations::projects::rename_project(&state, id, name).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn set_project_pinned(
    state: State<'_, AppState>,
    id: String,
    pinned: bool,
) -> IpcResult<()> {
    operations::projects::set_project_pinned(&state, id, pinned).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn rescan_project(
    state: State<'_, AppState>,
    app: AppHandle,
    id: String,
) -> IpcResult<u32> {
    operations::projects::rescan_project(&state, TauriEventSink::shared(&app), id).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn get_project_skills(
    state: State<'_, AppState>,
    id: String,
) -> IpcResult<Vec<ProjectSkillDto>> {
    operations::projects::get_project_skills(&state, id).await
}

#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn remove_project(
    state: State<'_, AppState>,
    id: String,
    uninstall_skills: bool,
) -> IpcResult<()> {
    operations::projects::remove_project(&state, id, uninstall_skills).await
}

/// 装一个中央 skill 到项目下某个 agent 目录。
/// 返回写入的 psi 行（含真实的 link_type / symlink_target）。
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn install_skill_to_project(
    state: State<'_, AppState>,
    project_id: String,
    skill_id: String,
    agent_id: String,
    method: String,
) -> IpcResult<skillport_core::db::ProjectSkillInstallation> {
    operations::projects::install_skill_to_project(&state, project_id, skill_id, agent_id, method)
        .await
}

/// 从项目下指定 agent 目录卸载 skill。
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn uninstall_skill_from_project(
    state: State<'_, AppState>,
    project_id: String,
    skill_id: String,
    agent_id: String,
) -> IpcResult<()> {
    operations::projects::uninstall_skill_from_project(&state, project_id, skill_id, agent_id).await
}

/// 反查中央 skill 装在哪些项目，供详情页 sidebar 展示。
#[tauri::command]
#[cfg_attr(feature = "ipc-codegen", specta::specta)]
pub async fn list_projects_using_skill(
    state: State<'_, AppState>,
    skill_id: String,
) -> IpcResult<Vec<ProjectUsingSkillDto>> {
    operations::projects::list_projects_using_skill(&state, skill_id).await
}
