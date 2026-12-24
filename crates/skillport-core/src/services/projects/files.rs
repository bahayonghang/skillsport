//! Read-only access to the files of one installed skill.
//!
//! Callers name a registered location and a path inside it, never a
//! directory: the boundary is what that location resolves to now. A location
//! that is a link is read through the link, and links inside it may not lead
//! out of the directory they are found in.

use std::path::{Component, Path};

use crate::db::DbPool;
use crate::services::central_skills::local_files::{
    list_directory_tree_impl, read_file_by_path_impl,
};
use crate::services::central_skills::DirectoryTreeEntry;

use super::crud::run_blocking_fs;
use super::error::ProjectsError;
use super::locations::{require_project, ProjectLocations, SkillLocationId};

/// The text of one file of the skill installed at `location`.
pub async fn read_project_skill_file_impl(
    pool: &DbPool,
    project_id: &str,
    location: &SkillLocationId,
    relative_path: &str,
) -> Result<String, ProjectsError> {
    if !is_plain_relative(relative_path) {
        return Err(ProjectsError::SkillPathRefused(relative_path.to_string()));
    }
    let root = registered_root(pool, project_id, location).await?;
    let path = relative_path.to_string();
    run_blocking_fs("project skill file read", move || {
        Ok(read_file_by_path_impl(&path, &root)?)
    })
    .await
}

/// Every file and directory of the skill installed at `location`. The paths
/// are relative to it, with `/`, as [`read_project_skill_file_impl`] takes
/// them. Links are listed and not followed.
pub async fn list_project_skill_files_impl(
    pool: &DbPool,
    project_id: &str,
    location: &SkillLocationId,
) -> Result<Vec<DirectoryTreeEntry>, ProjectsError> {
    let root = registered_root(pool, project_id, location).await?;
    run_blocking_fs("project skill tree listing", move || {
        let mut entries = list_directory_tree_impl("", &root)?;
        make_relative(&mut entries, "");
        Ok(entries)
    })
    .await
}

/// The directory or link on record at `location` of this very project.
async fn registered_root(
    pool: &DbPool,
    project_id: &str,
    location: &SkillLocationId,
) -> Result<String, ProjectsError> {
    let project = require_project(pool, project_id).await?;
    let locations = ProjectLocations::load(pool, &project).await?;
    let rows = locations.at(location);
    let row = rows
        .first()
        .ok_or_else(|| ProjectsError::LocationNotInstalled(location.as_str().to_string()))?;
    Ok(row.installed_path.clone())
}

/// Only names, one below the other. `C:x`, `\\server\share` and `\\?\` parse as
/// prefixes; the `file:stream` of NTFS does not, and no Windows name has a `:`.
fn is_plain_relative(path: &str) -> bool {
    let mut parts = Path::new(path).components().peekable();
    parts.peek().is_some()
        && parts.all(|part| matches!(part, Component::Normal(_)))
        && !path.contains('\0')
        && !(cfg!(windows) && path.contains(':'))
}

fn make_relative(entries: &mut [DirectoryTreeEntry], parent: &str) {
    for entry in entries {
        entry.path = if parent.is_empty() {
            entry.name.clone()
        } else {
            format!("{parent}/{}", entry.name)
        };
        make_relative(&mut entry.children, &entry.path);
    }
}
