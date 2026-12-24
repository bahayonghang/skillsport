//! Bounded reads inside one local skill directory. Every path is resolved and
//! compared with the resolved root first, and only the resolved path is opened.

use std::path::{Path, PathBuf};

use crate::services::{
    bounded_ingestion::{read_file_text_bounded, BoundedReadError, ReadLimit},
    resource_budget::{BudgetExceeded, ResourceBudget},
};

use super::error::CentralSkillsError;
use super::types::DirectoryTreeEntry;

#[derive(Debug, Clone)]
pub(super) struct DirectoryTreeBudget {
    pub(super) limits: ResourceBudget,
    pub(super) remaining_entries: usize,
}

impl DirectoryTreeBudget {
    pub(super) fn new(limits: ResourceBudget) -> Self {
        Self {
            remaining_entries: limits.tree_entries,
            limits,
        }
    }

    fn consume_entry(&mut self, path: &str) -> Result<(), CentralSkillsError> {
        if self.remaining_entries == 0 {
            return Err(CentralSkillsError::TreeEntriesExceeded {
                path: path.to_string(),
                limit: self.limits.tree_entries,
            });
        }
        self.remaining_entries -= 1;
        Ok(())
    }
}

pub(super) fn read_skill_file_content(path: &str) -> Result<String, CentralSkillsError> {
    read_file_text_bounded(
        Path::new(path),
        ReadLimit::new(
            "Local skill file",
            ResourceBudget::default_skill().file_bytes,
        ),
    )
    .map_err(|error| map_local_file_read_error(error, path))
}

fn map_local_file_read_error(error: BoundedReadError, path: &str) -> CentralSkillsError {
    match error {
        BoundedReadError::LimitExceeded { actual, limit, .. } => {
            CentralSkillsError::Budget(BudgetExceeded::new("Local skill file", actual, limit))
        }
        BoundedReadError::InvalidUtf8 { .. } => {
            CentralSkillsError::SkillFileNotUtf8 { target: "Local" }
        }
        BoundedReadError::Io { source, .. } => {
            CentralSkillsError::io(format!("Failed to read '{path}'"), source)
        }
        BoundedReadError::Http { .. } | BoundedReadError::Timeout { .. } => CentralSkillsError::io(
            "Failed to read local skill file",
            std::io::Error::other("read failed"),
        ),
    }
}

pub(crate) fn read_file_by_path_impl(
    path: &str,
    access_root: &str,
) -> Result<String, CentralSkillsError> {
    let budget = ResourceBudget::default_skill();
    let resolved = resolve_local_allowed_path(access_root, path)?;
    let metadata = std::fs::metadata(&resolved).map_err(|e| {
        CentralSkillsError::io(format!("Failed to inspect '{}'", resolved.display()), e)
    })?;
    if !metadata.is_file() {
        return Err(CentralSkillsError::NotAFile(resolved.display().to_string()));
    }
    read_file_text_bounded(
        &resolved,
        ReadLimit::new("Local skill file", budget.file_bytes),
    )
    .map_err(|error| map_local_file_read_error(error, &resolved.to_string_lossy()))
}

pub(crate) fn list_directory_tree_impl(
    path: &str,
    access_root: &str,
) -> Result<Vec<DirectoryTreeEntry>, CentralSkillsError> {
    let limits = ResourceBudget::default_skill();
    let directory = resolve_local_allowed_path(access_root, path)?;
    if !directory.is_dir() {
        return Err(CentralSkillsError::NotADirectory(
            directory.display().to_string(),
        ));
    }
    let mut budget = DirectoryTreeBudget::new(limits);
    list_directory_tree_impl_with_budget(&directory, 0, &mut budget)
}

fn list_directory_tree_impl_with_budget(
    directory: &Path,
    depth: usize,
    budget: &mut DirectoryTreeBudget,
) -> Result<Vec<DirectoryTreeEntry>, CentralSkillsError> {
    if depth >= budget.limits.tree_depth {
        return Err(CentralSkillsError::TreeDepthExceeded {
            path: directory.display().to_string(),
            limit: budget.limits.tree_depth,
        });
    }
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(directory).map_err(|e| {
        CentralSkillsError::io(
            format!("Failed to list directory '{}'", directory.display()),
            e,
        )
    })? {
        let entry = entry.map_err(|e| {
            CentralSkillsError::io(
                format!("Failed to read directory '{}'", directory.display()),
                e,
            )
        })?;
        let entry_path = entry.path();
        budget.consume_entry(&entry_path.to_string_lossy())?;
        let metadata = std::fs::symlink_metadata(&entry_path).map_err(|e| {
            CentralSkillsError::io(format!("Failed to inspect '{}'", entry_path.display()), e)
        })?;
        let file_type = if metadata.file_type().is_symlink() {
            "symlink".to_string()
        } else if metadata.is_dir() {
            "dir".to_string()
        } else if metadata.is_file() {
            "file".to_string()
        } else {
            "other".to_string()
        };
        let symlink_target = if metadata.file_type().is_symlink() {
            std::fs::read_link(&entry_path)
                .ok()
                .map(|value| value.to_string_lossy().into_owned())
        } else {
            None
        };
        let children = if metadata.is_dir() {
            list_directory_tree_impl_with_budget(&entry_path, depth + 1, budget)?
        } else {
            Vec::new()
        };
        entries.push(DirectoryTreeEntry {
            name: entry.file_name().to_string_lossy().into_owned(),
            path: entry_path.to_string_lossy().into_owned(),
            file_type,
            symlink_target,
            children,
        });
    }

    sort_directory_entries(&mut entries);
    Ok(entries)
}

pub(super) fn sort_directory_entries(entries: &mut [DirectoryTreeEntry]) {
    entries.sort_by(|left, right| {
        directory_sort_rank(&left.file_type)
            .cmp(&directory_sort_rank(&right.file_type))
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.path.cmp(&right.path))
    });
}

fn directory_sort_rank(file_type: &str) -> u8 {
    match file_type {
        "dir" => 0,
        "symlink" => 1,
        "file" => 2,
        _ => 3,
    }
}

pub(super) fn resolve_local_allowed_path(
    access_root: &str,
    requested_path: &str,
) -> Result<PathBuf, CentralSkillsError> {
    let root = Path::new(access_root);
    let root_canonical = root.canonicalize().map_err(|e| {
        CentralSkillsError::io(
            format!("Failed to resolve allowed skill root '{}'", access_root),
            e,
        )
    })?;
    if !root_canonical.is_dir() {
        return Err(CentralSkillsError::SkillRootNotDirectory(
            root_canonical.display().to_string(),
        ));
    }

    let requested = Path::new(requested_path);
    let candidate = if requested.is_absolute() {
        requested.to_path_buf()
    } else {
        root_canonical.join(requested)
    };
    let candidate_canonical = candidate.canonicalize().map_err(|e| {
        CentralSkillsError::io(format!("Failed to resolve '{}'", candidate.display()), e)
    })?;
    if candidate_canonical != root_canonical && !candidate_canonical.starts_with(&root_canonical) {
        return Err(CentralSkillsError::PathEscapesSkillRoot {
            path: candidate_canonical.display().to_string(),
            root: root_canonical.display().to_string(),
        });
    }
    Ok(candidate_canonical)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn local_guard_allows_file_within_skill_root() {
        let temp = TempDir::new().unwrap();
        let skill_dir = temp.path().join("skill");
        std::fs::create_dir_all(&skill_dir).unwrap();
        let skill_file = skill_dir.join("SKILL.md");
        std::fs::write(&skill_file, "# hello").unwrap();

        let content =
            read_file_by_path_impl(&skill_file.to_string_lossy(), &skill_dir.to_string_lossy())
                .unwrap();

        assert_eq!(content, "# hello");
    }

    #[test]
    fn local_skill_reads_reject_oversized_and_invalid_utf8_files() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("SKILL.md");
        std::fs::write(
            &path,
            vec![b'a'; ResourceBudget::default_skill().file_bytes as usize + 1],
        )
        .unwrap();
        assert!(matches!(
            read_skill_file_content(&path.to_string_lossy()).unwrap_err(),
            CentralSkillsError::Budget(_)
        ));
        assert!(!read_skill_file_content(&path.to_string_lossy())
            .unwrap_err()
            .to_string()
            .contains(&path.to_string_lossy().to_string()));

        std::fs::write(&path, [0xff, 0xfe]).unwrap();
        assert!(matches!(
            read_skill_file_content(&path.to_string_lossy()).unwrap_err(),
            CentralSkillsError::SkillFileNotUtf8 { target: "Local" }
        ));
    }

    #[test]
    fn local_guard_blocks_path_outside_skill_root() {
        let temp = TempDir::new().unwrap();
        let skill_dir = temp.path().join("skill");
        std::fs::create_dir_all(&skill_dir).unwrap();
        let outside_file = temp.path().join("outside.txt");
        std::fs::write(&outside_file, "secret").unwrap();

        let error = read_file_by_path_impl(
            &outside_file.to_string_lossy(),
            &skill_dir.to_string_lossy(),
        )
        .unwrap_err();

        assert!(error.to_string().contains("escapes skill root"));
    }

    #[cfg(unix)]
    #[test]
    fn local_guard_blocks_symlink_escape() {
        use std::os::unix::fs::symlink;

        let temp = TempDir::new().unwrap();
        let skill_dir = temp.path().join("skill");
        std::fs::create_dir_all(&skill_dir).unwrap();
        let outside_file = temp.path().join("outside.txt");
        std::fs::write(&outside_file, "secret").unwrap();
        let link = skill_dir.join("outside-link.txt");
        symlink(&outside_file, &link).unwrap();

        let error = read_file_by_path_impl(&link.to_string_lossy(), &skill_dir.to_string_lossy())
            .unwrap_err();

        assert!(error.to_string().contains("escapes skill root"));
    }

    #[cfg(unix)]
    #[test]
    fn local_guard_allows_contained_final_and_intermediate_symlinks() {
        use std::os::unix::fs::symlink;

        let temp = TempDir::new().unwrap();
        let skill_dir = temp.path().join("skill");
        let real_dir = skill_dir.join("real");
        std::fs::create_dir_all(&real_dir).unwrap();
        let real_file = real_dir.join("README.md");
        std::fs::write(&real_file, "contained").unwrap();
        let final_link = skill_dir.join("final-link.md");
        let intermediate_link = skill_dir.join("docs");
        symlink(&real_file, &final_link).unwrap();
        symlink(&real_dir, &intermediate_link).unwrap();

        assert_eq!(
            read_file_by_path_impl(&final_link.to_string_lossy(), &skill_dir.to_string_lossy())
                .unwrap(),
            "contained"
        );
        assert_eq!(
            read_file_by_path_impl("docs/README.md", &skill_dir.to_string_lossy()).unwrap(),
            "contained"
        );
    }

    #[cfg(unix)]
    #[test]
    fn local_guard_blocks_intermediate_symlink_escape() {
        use std::os::unix::fs::symlink;

        let temp = TempDir::new().unwrap();
        let skill_dir = temp.path().join("skill");
        let outside_dir = temp.path().join("outside");
        std::fs::create_dir_all(&skill_dir).unwrap();
        std::fs::create_dir_all(&outside_dir).unwrap();
        std::fs::write(outside_dir.join("secret.txt"), "secret").unwrap();
        symlink(&outside_dir, skill_dir.join("docs")).unwrap();

        let error =
            read_file_by_path_impl("docs/secret.txt", &skill_dir.to_string_lossy()).unwrap_err();

        assert!(matches!(
            error,
            CentralSkillsError::PathEscapesSkillRoot { .. }
        ));
    }

    #[cfg(unix)]
    #[test]
    fn local_guard_allows_symlink_root_and_explicit_contained_directory_link() {
        use std::os::unix::fs::symlink;

        let temp = TempDir::new().unwrap();
        let canonical_root = temp.path().join("canonical-skill");
        let real_docs = canonical_root.join("real-docs");
        std::fs::create_dir_all(&real_docs).unwrap();
        std::fs::write(real_docs.join("README.md"), "docs").unwrap();
        let install_root = temp.path().join("installed-skill");
        symlink(&canonical_root, &install_root).unwrap();
        symlink(&real_docs, canonical_root.join("docs")).unwrap();

        assert_eq!(
            read_file_by_path_impl("docs/README.md", &install_root.to_string_lossy()).unwrap(),
            "docs"
        );

        let explicit = list_directory_tree_impl("docs", &install_root.to_string_lossy()).unwrap();
        assert_eq!(explicit.len(), 1);
        assert_eq!(explicit[0].name, "README.md");

        let discovered = list_directory_tree_impl("", &install_root.to_string_lossy()).unwrap();
        let link = discovered
            .iter()
            .find(|entry| entry.name == "docs")
            .unwrap();
        assert_eq!(link.file_type, "symlink");
        assert!(link.children.is_empty());
    }
}
