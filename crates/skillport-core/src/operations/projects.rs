//! Tauri IPC shells for project-level skill management.

use crate::OperationRunner;
use std::path::PathBuf;

use crate::events::EventSink;
use crate::ipc_error::{public_message_for_code, IpcError};
use crate::observability::{
    OperationContext, OperationDefinition, OperationSubjectKind, OperationTarget,
    ReviewedDiagnostic, ReviewedFailure, SafeDetailKey, SafeIdentifier, SafeOperationResult,
};
use crate::services::central_skills::DirectoryTreeEntry;
use crate::services::projects;
use crate::services::projects::{
    LocationInstall, ProjectDto, ProjectLinkType, ProjectSkillDto, ProjectSkillLayout,
    ProjectUsingSkillDto, SkillLocationId, SkillsDirId,
};
use crate::AppState;
use std::sync::Arc;

/// Shell folder picker could not report a result (dialog or channel failure).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FolderPickerUnavailable;

/// 弹原生文件夹选择对话框，返回用户挑选的项目根绝对路径。
/// 用户取消返回 `Ok(None)`，前端据此决定是否继续 add 流程。
///
/// `pick` is the shell's native folder dialog (Tauri dialog plugin in 1.x,
/// GPUI `prompt_for_paths` in 2.0): `Ok(None)` when the user cancelled.
pub async fn pick_project_folder<F>(
    state: &AppState,
    pick: F,
) -> crate::ipc_error::IpcResult<Option<String>>
where
    F: std::future::Future<Output = Result<Option<PathBuf>, FolderPickerUnavailable>>,
{
    let definition = OperationRunner::definition("pick_project_folder");
    crate::ipc_boundary!(
        "pick_project_folder",
        async move {
            state
                .operations()
                .run_operation(
                    definition,
                    OperationTarget::local(),
                    |picked| match picked {
                        Some(_) => SafeOperationResult::succeeded("Project folder selected."),
                        None => {
                            SafeOperationResult::cancelled("Project folder selection cancelled.")
                        }
                    },
                    || async move {
                        let picked = pick.await.map_err(|_| {
                            ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                        })?;
                        Ok(picked.map(|path| path.to_string_lossy().into_owned()))
                    },
                )
                .await
        }
        .await
    )
}

/// add 项目：立即返回 ProjectDto（skill_count 初始为 0），扫描在后台异步执行，
/// 完成后 emit `project:scanned`。
pub async fn add_project(
    state: &AppState,
    events: Arc<dyn EventSink>,
    path: String,
) -> crate::ipc_error::IpcResult<ProjectDto> {
    crate::ipc_boundary_async!("add_project", {
        let pool = state.db.clone();
        let definition = OperationRunner::definition("add_project");
        state
            .operations()
            .run_operation(
                definition,
                OperationContext::new(OperationTarget::local()),
                |project: &ProjectDto| {
                    SafeOperationResult::succeeded("Project added.")
                        .identifier(SafeDetailKey::Identifier, SafeIdentifier::new(&project.id))
                },
                || async move {
                    let project = projects::add_project_impl(&pool, &path)
                        .await
                        .map_err(|_| {
                            ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                        })?;
                    let project_id = project.id.clone();
                    let scan_pool = pool.clone();
                    let scan_events = Arc::clone(&events);
                    crate::runtime::spawn(async move {
                        projects::background_rescan_project(
                            &scan_pool,
                            &project_id,
                            scan_events.as_ref(),
                        )
                        .await;
                    })
                    .detach();
                    Ok(ProjectDto {
                        id: project.id,
                        path: project.path,
                        name: project.name,
                        pinned: project.pinned,
                        added_at: project.added_at,
                        last_scanned_at: project.last_scanned_at,
                        skill_count: 0,
                    })
                },
            )
            .await
    })
}

pub async fn list_projects(state: &AppState) -> crate::ipc_error::IpcResult<Vec<ProjectDto>> {
    crate::ipc_boundary!(
        "list_projects",
        async move {
            projects::list_projects_impl(&state.db)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

pub async fn rename_project(
    state: &AppState,
    id: String,
    name: String,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("rename_project", {
        let definition = OperationRunner::definition("rename_project");
        let pool = state.db.clone();
        let context = OperationContext::new(OperationTarget::local())
            .subject(OperationSubjectKind::Project, SafeIdentifier::new(&id));
        state
            .operations()
            .run_reviewed(
                definition,
                context,
                |_| SafeOperationResult::succeeded("Project renamed."),
                || async move { projects::rename_project_impl(&pool, &id, &name).await },
            )
            .await
    })
}

pub async fn set_project_pinned(
    state: &AppState,
    id: String,
    pinned: bool,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("set_project_pinned", {
        let definition = OperationRunner::definition("set_project_pinned");
        let pool = state.db.clone();
        let context = OperationContext::new(OperationTarget::local())
            .subject(OperationSubjectKind::Project, SafeIdentifier::new(&id));
        let mode = if pinned { "pinned" } else { "unpinned" };
        state
            .operations()
            .run_reviewed(
                definition,
                context,
                move |_| {
                    SafeOperationResult::succeeded("Project pin updated.")
                        .stable(SafeDetailKey::Mode, mode)
                },
                || async move { projects::set_project_pinned_impl(&pool, &id, pinned).await },
            )
            .await
    })
}

pub async fn rescan_project(
    state: &AppState,
    events: Arc<dyn EventSink>,
    id: String,
) -> crate::ipc_error::IpcResult<u32> {
    crate::ipc_boundary_async!("rescan_project", {
        let definition = OperationRunner::definition("rescan_project");
        let pool = state.db.clone();
        let context = OperationContext::new(OperationTarget::local())
            .subject(OperationSubjectKind::Project, SafeIdentifier::new(&id));
        state
            .operations()
            .run_operation(
                definition,
                context,
                |count: &u32| {
                    SafeOperationResult::succeeded("Project rescanned.")
                        .count(SafeDetailKey::AffectedCount, u64::from(*count))
                },
                || async move {
                    let count = projects::rescan_project_and_notify(&pool, &id, events.as_ref())
                        .await
                        .map_err(|_| {
                            ReviewedFailure::new(ReviewedDiagnostic::unexpected(definition))
                        })?;
                    Ok(u32::try_from(count).unwrap_or(u32::MAX))
                },
            )
            .await
    })
}

pub async fn get_project_skills(
    state: &AppState,
    id: String,
) -> crate::ipc_error::IpcResult<Vec<ProjectSkillDto>> {
    crate::ipc_boundary!(
        "get_project_skills",
        async move {
            projects::get_project_skills_impl(&state.db, &id)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

/// The project's installed skills grouped into cards, and the directories
/// skills can be installed into. Also complete for a project without installs.
pub async fn get_project_skill_layout(
    state: &AppState,
    id: String,
) -> crate::ipc_error::IpcResult<ProjectSkillLayout> {
    crate::ipc_boundary!(
        "get_project_skill_layout",
        async move {
            projects::get_project_skill_layout_impl(&state.db, &id)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

/// A read of skill files fails with a reason the user can act on.
fn read_failure(error: projects::ProjectsError) -> IpcError {
    let code = error.read_code();
    let message = public_message_for_code(code).unwrap_or_default();
    IpcError::new(code, message, false)
}

/// A removal that found files where a link was shown says so; every other
/// failure stays unexpected.
fn removal_failure(
    definition: OperationDefinition,
    error: projects::ProjectsError,
) -> ReviewedFailure {
    const CHANGED: &str = "projects.location_changed";
    let message = public_message_for_code(CHANGED).unwrap_or_default();
    ReviewedFailure::new(match error {
        projects::ProjectsError::LocationChanged(_) => ReviewedDiagnostic::new(
            CHANGED,
            definition.category().as_str(),
            definition.default_phase(),
            message,
            false,
        ),
        _ => ReviewedDiagnostic::unexpected(definition),
    })
}

/// The text of one file of an installed skill. `relative_path` is a path
/// inside the location; everything that leads out of it is refused.
pub async fn read_project_skill_file(
    state: &AppState,
    project_id: String,
    location: SkillLocationId,
    relative_path: String,
) -> crate::ipc_error::IpcResult<String> {
    crate::ipc_boundary_async!("read_project_skill_file", {
        projects::read_project_skill_file_impl(&state.db, &project_id, &location, &relative_path)
            .await
            .map_err(read_failure)
    })
}

/// The files and directories of an installed skill, by relative path.
pub async fn list_project_skill_files(
    state: &AppState,
    project_id: String,
    location: SkillLocationId,
) -> crate::ipc_error::IpcResult<Vec<DirectoryTreeEntry>> {
    crate::ipc_boundary_async!("list_project_skill_files", {
        projects::list_project_skill_files_impl(&state.db, &project_id, &location)
            .await
            .map_err(read_failure)
    })
}

pub async fn remove_project(
    state: &AppState,
    id: String,
    uninstall_skills: bool,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("remove_project", {
        let definition = OperationRunner::definition("remove_project");
        let pool = state.db.clone();
        let context = OperationContext::new(OperationTarget::local())
            .subject(OperationSubjectKind::Project, SafeIdentifier::new(&id));
        let mode = if uninstall_skills {
            "remove_and_uninstall"
        } else {
            "remove_only"
        };
        state
            .operations()
            .run_reviewed(
                definition,
                context,
                move |_| {
                    SafeOperationResult::succeeded("Project removed.")
                        .stable(SafeDetailKey::Mode, mode)
                },
                || async move { projects::remove_project_impl(&pool, &id, uninstall_skills).await },
            )
            .await
    })
}

/// 装一个中央 skill 到项目下某个 agent 目录。
/// 返回写入的 psi 行（含真实的 link_type / symlink_target）。
pub async fn install_skill_to_project(
    state: &AppState,
    project_id: String,
    skill_id: String,
    agent_id: String,
    method: String,
) -> crate::ipc_error::IpcResult<crate::db::ProjectSkillInstallation> {
    crate::ipc_boundary_async!("install_skill_to_project", {
        let definition = OperationRunner::definition("install_skill_to_project");
        let pool = state.db.clone();
        let context = OperationContext::new(OperationTarget::local()).subject(
            OperationSubjectKind::Project,
            SafeIdentifier::new(&project_id),
        );
        state
            .operations()
            .run_reviewed(
                definition,
                context,
                |_| {
                    SafeOperationResult::succeeded("Skill installed to project.")
                        .count(SafeDetailKey::AffectedCount, 1)
                },
                || async move {
                    projects::install_skill_to_project_impl(
                        &pool,
                        &project_id,
                        &skill_id,
                        &agent_id,
                        &method,
                    )
                    .await
                },
            )
            .await
    })
}

/// 从项目下指定 agent 使用的目录卸载 skill；共用该目录的平台一并清理。
pub async fn uninstall_skill_from_project(
    state: &AppState,
    project_id: String,
    skill_id: String,
    agent_id: String,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("uninstall_skill_from_project", {
        let definition = OperationRunner::definition("uninstall_skill_from_project");
        let pool = state.db.clone();
        let context = OperationContext::new(OperationTarget::local()).subject(
            OperationSubjectKind::Project,
            SafeIdentifier::new(&project_id),
        );
        state
            .operations()
            .run_operation(
                definition,
                context,
                |_| {
                    SafeOperationResult::succeeded("Skill uninstalled from project.")
                        .count(SafeDetailKey::AffectedCount, 1)
                },
                || async move {
                    projects::uninstall_skill_from_project_impl(
                        &pool,
                        &project_id,
                        &skill_id,
                        &agent_id,
                    )
                    .await
                    .map_err(|error| removal_failure(definition, error))
                },
            )
            .await
    })
}

/// Install a Central skill into one directory of the project. Whatever is
/// already there stays as it is and is reported in the outcome.
pub async fn install_project_skill_at(
    state: &AppState,
    project_id: String,
    skill_id: String,
    target: SkillsDirId,
    method: String,
) -> crate::ipc_error::IpcResult<LocationInstall> {
    crate::ipc_boundary_async!("install_project_skill_at", {
        let definition = OperationRunner::definition("install_project_skill_at");
        let pool = state.db.clone();
        let context = OperationContext::new(OperationTarget::local()).subject(
            OperationSubjectKind::Project,
            SafeIdentifier::new(&project_id),
        );
        state
            .operations()
            .run_reviewed(
                definition,
                context,
                |outcome| match outcome {
                    LocationInstall::Installed { .. } => {
                        SafeOperationResult::succeeded("Skill installed to project.")
                            .count(SafeDetailKey::AffectedCount, 1)
                    }
                    LocationInstall::AlreadyInstalled { .. } => SafeOperationResult::succeeded(
                        "Skill is already installed at this project location.",
                    )
                    .count(SafeDetailKey::SkippedCount, 1),
                    LocationInstall::Occupied { .. } => {
                        SafeOperationResult::succeeded("Project location is occupied.")
                            .count(SafeDetailKey::SkippedCount, 1)
                    }
                },
                || async move {
                    projects::install_project_skill_at_impl(
                        &pool,
                        &project_id,
                        &skill_id,
                        &target,
                        &method,
                    )
                    .await
                },
            )
            .await
    })
}

/// Remove one installed directory or link, for every platform sharing it.
/// `shown` is what the user was told is there: files in place of a link that
/// was shown are not removed.
pub async fn remove_project_skill_location(
    state: &AppState,
    project_id: String,
    location: SkillLocationId,
    shown: ProjectLinkType,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary_async!("remove_project_skill_location", {
        let definition = OperationRunner::definition("remove_project_skill_location");
        let pool = state.db.clone();
        let context = OperationContext::new(OperationTarget::local()).subject(
            OperationSubjectKind::Project,
            SafeIdentifier::new(&project_id),
        );
        state
            .operations()
            .run_operation(
                definition,
                context,
                |_| {
                    SafeOperationResult::succeeded("Skill uninstalled from project.")
                        .count(SafeDetailKey::AffectedCount, 1)
                },
                || async move {
                    projects::remove_project_skill_location_impl(
                        &pool,
                        &project_id,
                        &location,
                        shown,
                    )
                    .await
                    .map_err(|error| removal_failure(definition, error))
                },
            )
            .await
    })
}

/// 反查中央 skill 装在哪些项目，供详情页 sidebar 展示。
pub async fn list_projects_using_skill(
    state: &AppState,
    skill_id: String,
) -> crate::ipc_error::IpcResult<Vec<ProjectUsingSkillDto>> {
    crate::ipc_boundary!(
        "list_projects_using_skill",
        async move {
            projects::list_projects_using_skill_impl(&state.db, &skill_id)
                .await
                .map_err(|e| e.to_string())
        }
        .await
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn project_commands_have_named_boundaries_without_path_diagnostics() {
        let source = include_str!("projects.rs");
        let production = source.split("#[cfg(test)]").next().unwrap();
        for command in [
            "pick_project_folder",
            "add_project",
            "list_projects",
            "rename_project",
            "set_project_pinned",
            "rescan_project",
            "get_project_skills",
            "remove_project",
            "install_skill_to_project",
            "uninstall_skill_from_project",
            "get_project_skill_layout",
            "install_project_skill_at",
            "remove_project_skill_location",
            "read_project_skill_file",
            "list_project_skill_files",
            "list_projects_using_skill",
        ] {
            assert!(production.contains(&format!("\"{command}\"")), "{command}");
        }
        for banned in [
            "SafeIdentifier::new(&path)",
            "error = %",
            "OperationLogEvent",
        ] {
            assert!(!production.contains(banned), "banned audit input: {banned}");
        }
        assert!(production.contains("SafeOperationResult::cancelled"));
        assert!(production.contains(".run_operation("));
    }
}
