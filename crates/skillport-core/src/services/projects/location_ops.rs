//! Installing into and removing from one location of a project.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::db::repos::{agents_repo, projects_repo};
use crate::db::{self, DbPool, Project, ProjectSkillInstallation};
use crate::services::installation::fs_util::copy_dir_all_blocking;
use crate::services::installation::{create_symlink, symlink_target_path, InstallationError};

use super::crud::{central_source, remove_project_skill_target, run_blocking_fs, CentralSource};
use super::error::ProjectsError;
use super::locations::{
    link_type, require_project, require_target, ProjectLinkType, ProjectLocations, SkillLocationId,
    SkillsDirId, ORIGIN_CENTRAL,
};
use super::scan::find_universal_copy;

/// What [`install_project_skill_at_impl`] did. Only `Installed` wrote anything.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "outcome")]
pub enum LocationInstall {
    #[serde(rename_all = "camelCase")]
    Installed {
        location: SkillLocationId,
        installed_path: String,
        link_type: ProjectLinkType,
    },
    /// This Central skill is already there; its files are left alone.
    #[serde(rename_all = "camelCase")]
    AlreadyInstalled { location: SkillLocationId },
    /// Something else is there: a skill of the project, a link or a file.
    #[serde(rename_all = "camelCase")]
    Occupied { path: String },
}

/// Remove one location: every platform record of it, then its directory or
/// link, once. If the directory cannot be removed all records come back.
///
/// `shown` is what the user was told is there. The records can have changed
/// since then, so they do not decide alone: files in place of a link that was
/// shown or recorded stay, with [`ProjectsError::LocationChanged`].
pub async fn remove_project_skill_location_impl(
    pool: &DbPool,
    project_id: &str,
    location: &SkillLocationId,
    shown: ProjectLinkType,
) -> Result<(), ProjectsError> {
    let project = require_project(pool, project_id).await?;
    let locations = ProjectLocations::load(pool, &project).await?;
    let rows: Vec<_> = locations.at(location).into_iter().cloned().collect();
    if rows.is_empty() {
        return Err(ProjectsError::LocationNotInstalled(
            location.as_str().to_string(),
        ));
    }
    let expected = match shown {
        ProjectLinkType::Symlink => shown,
        ProjectLinkType::Copy => link_type(rows.iter()),
    };
    remove_rows(pool, &project, rows, expected).await
}

/// Remove a skill for one platform: the whole location that platform uses,
/// including the records of the platforms sharing it.
pub async fn uninstall_skill_from_project_impl(
    pool: &DbPool,
    project_id: &str,
    skill_id: &str,
    agent_id: &str,
) -> Result<(), ProjectsError> {
    let not_installed = || ProjectsError::SkillNotInstalledInProject {
        skill_id: skill_id.to_string(),
        project_id: project_id.to_string(),
        agent_id: agent_id.to_string(),
    };
    let project = projects_repo::get_project_by_id(pool, project_id)
        .await?
        .ok_or_else(not_installed)?;
    let agent = agents_repo::get_agent_by_id(pool, agent_id).await?;
    let locations = ProjectLocations::load(pool, &project).await?;
    let rows: Vec<_> = locations
        .for_agent(skill_id, agent_id, agent.as_ref())
        .await?
        .into_iter()
        .cloned()
        .collect();
    if rows.is_empty() {
        return Err(not_installed());
    }
    let recorded = link_type(rows.iter());
    remove_rows(pool, &project, rows, recorded).await
}

/// `rows` are all the records of one location.
async fn remove_rows(
    pool: &DbPool,
    project: &Project,
    rows: Vec<ProjectSkillInstallation>,
    expected: ProjectLinkType,
) -> Result<(), ProjectsError> {
    let keys: Vec<_> = rows
        .iter()
        .map(|row| {
            (
                row.project_id.clone(),
                row.skill_id.clone(),
                row.agent_id.clone(),
            )
        })
        .collect();
    projects_repo::delete_project_skill_installations_batch(pool, &keys).await?;

    let target = PathBuf::from(&rows[0].installed_path);
    if let Err(fs_error) = remove_project_skill_target(target, expected).await {
        if let Err(db_error) =
            projects_repo::upsert_project_skill_installations_batch(pool, &rows).await
        {
            tracing::error!(
                project_id = %project.id,
                skill_id = %rows[0].skill_id,
                "Failed to restore project skill metadata after filesystem uninstall failure"
            );
            return Err(db_error.into());
        }
        return Err(fs_error);
    }

    if let Err(_error) = record_revealed_copy(pool, project, &rows).await {
        // The removal itself is done; the next rescan finds the older copy.
        tracing::warn!(
            project_id = %project.id,
            skill_id = %rows[0].skill_id,
            "Failed to record the remaining legacy copy of a removed project skill"
        );
    }
    Ok(())
}

/// A platform has one record per skill, so a scan that finds a skill in
/// `.agents/skills` and in a legacy directory records the first only. Once
/// that one is gone, record the other.
async fn record_revealed_copy(
    pool: &DbPool,
    project: &Project,
    removed: &[ProjectSkillInstallation],
) -> Result<(), ProjectsError> {
    let Some(row) = removed
        .iter()
        .find(|row| db::is_universal_project_agent(&row.agent_id))
    else {
        return Ok(());
    };
    let Some(found) = find_universal_copy(pool, project, &row.skill_id, &row.agent_id).await?
    else {
        return Ok(());
    };
    let path = PathBuf::from(&found.installed_path);
    let location = run_blocking_fs("project location lookup", move || {
        Ok(SkillLocationId::of(&path))
    })
    .await?;
    let locations = ProjectLocations::load(pool, project).await?;
    if locations.at(&location).is_empty() {
        projects_repo::upsert_project_skill_installation(pool, &found).await?;
    }
    Ok(())
}

/// Install a Central skill into one directory of the project. Never replaces
/// anything: what is already there is reported instead.
pub async fn install_project_skill_at_impl(
    pool: &DbPool,
    project_id: &str,
    skill_id: &str,
    target: &SkillsDirId,
    method: &str,
) -> Result<LocationInstall, ProjectsError> {
    let project = require_project(pool, project_id).await?;
    if !Path::new(&project.path).is_dir() {
        return Err(ProjectsError::ProjectPathMissingOrNotDir(project.path));
    }
    let target = require_target(pool, &project, target).await?;
    let CentralSource { skill, dir } = central_source(pool, skill_id).await?;

    let skills_dir = PathBuf::from(&target.path);
    let path = skills_dir.join(skill_id);
    let stored_path = crate::paths::normalize_stored_path(&path.to_string_lossy());
    let slot = path.clone();
    let (location, free) = run_blocking_fs("project location inspection", move || {
        Ok((SkillLocationId::of(&slot), slot_is_free(&slot)?))
    })
    .await?;
    if !free {
        let locations = ProjectLocations::load(pool, &project).await?;
        let central = locations
            .at(&location)
            .iter()
            .any(|row| row.source_origin == ORIGIN_CENTRAL && row.skill_id == skill_id);
        return Ok(if central {
            LocationInstall::AlreadyInstalled { location }
        } else {
            LocationInstall::Occupied { path: stored_path }
        });
    }

    let link_type = if method == "copy" {
        ProjectLinkType::Copy
    } else {
        ProjectLinkType::Symlink
    };
    let symlink_target = match create_slot(&skills_dir, &path, &dir, link_type).await? {
        Slot::Taken => return Ok(LocationInstall::Occupied { path: stored_path }),
        Slot::Link(target) => Some(target),
        Slot::Directory => {
            if let Err(error) = copy_dir_all_blocking(&dir, &path).await {
                // The directory is ours: `create_slot` made it.
                return Err(undo(&project.id, skill_id, path, link_type, error.into()).await);
            }
            None
        }
    };

    let row = ProjectSkillInstallation {
        project_id: project.id.clone(),
        skill_id: skill_id.to_string(),
        name: skill.name,
        description: skill.description,
        file_path: crate::paths::normalize_stored_path(&path.join("SKILL.md").to_string_lossy()),
        source_origin: ORIGIN_CENTRAL.to_string(),
        agent_id: target.writer_agent_id,
        installed_path: stored_path.clone(),
        link_type: link_type.as_str().to_string(),
        symlink_target,
        created_at: chrono::Utc::now().to_rfc3339(),
    };
    if let Err(error) = projects_repo::upsert_project_skill_installation(pool, &row).await {
        return Err(undo(&project.id, skill_id, path, link_type, error.into()).await);
    }
    Ok(LocationInstall::Installed {
        location,
        installed_path: stored_path,
        link_type,
    })
}

/// Take back what a failed install left at `path`. The user learns why the
/// install failed, whether or not that works.
pub(super) async fn undo(
    project_id: &str,
    skill_id: &str,
    path: PathBuf,
    link_type: ProjectLinkType,
    error: ProjectsError,
) -> ProjectsError {
    if let Err(_cleanup) = remove_project_skill_target(path, link_type).await {
        tracing::error!(
            project_id,
            skill_id,
            "Failed to remove the target of a project skill whose install failed"
        );
    }
    error
}

/// Nothing at `path`, not even a dangling link.
fn slot_is_free(path: &Path) -> Result<bool, ProjectsError> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(ProjectsError::io(
            format!("Failed to inspect '{}'", path.display()),
            error,
        )),
    }
}

enum Slot {
    Link(String),
    /// An empty directory to copy into.
    Directory,
    /// Something appeared after the check.
    Taken,
}

/// Claim `path` in one step that fails when it exists.
async fn create_slot(
    skills_dir: &Path,
    path: &Path,
    source: &Path,
    link_type: ProjectLinkType,
) -> Result<Slot, ProjectsError> {
    let (skills_dir, path, source) = (
        skills_dir.to_path_buf(),
        path.to_path_buf(),
        source.to_path_buf(),
    );
    run_blocking_fs("project skill creation", move || {
        std::fs::create_dir_all(&skills_dir).map_err(|error| {
            ProjectsError::io(
                format!(
                    "Failed to create project skills directory '{}'",
                    skills_dir.display()
                ),
                error,
            )
        })?;
        let taken = |error: &std::io::Error| error.kind() == std::io::ErrorKind::AlreadyExists;
        match link_type {
            ProjectLinkType::Symlink => {
                // A relative link is resolved from the real directory.
                let real = crate::paths::canonicalize_path_with_missing(&skills_dir);
                let real = crate::paths::normalize_stored_path(&real.to_string_lossy());
                let target = symlink_target_path(Path::new(&real), &source);
                match create_symlink(&target, &path) {
                    Ok(()) => Ok(Slot::Link(target.to_string_lossy().into_owned())),
                    Err(InstallationError::SymlinkCreate(error)) if taken(&error) => {
                        Ok(Slot::Taken)
                    }
                    Err(error) => Err(error.into()),
                }
            }
            ProjectLinkType::Copy => match std::fs::create_dir(&path) {
                Ok(()) => Ok(Slot::Directory),
                Err(error) if taken(&error) => Ok(Slot::Taken),
                Err(error) => Err(ProjectsError::io(
                    format!("Failed to create '{}'", path.display()),
                    error,
                )),
            },
        }
    })
    .await
}
