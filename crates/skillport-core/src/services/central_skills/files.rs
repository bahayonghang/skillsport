use std::collections::VecDeque;
use std::path::PathBuf;

use crate::db::{self, DbPool};
use crate::services::resource_budget::{BudgetExceeded, ResourceBudget};
use crate::targets::{
    connect_remote_target, remote_file_type_is_dir, ActiveTarget, ConnectedRemoteTarget,
};

use super::common::run_blocking_fs;
use super::error::CentralSkillsError;
use super::local_files::{
    list_directory_tree_impl, read_file_by_path_impl, read_skill_file_content,
    resolve_local_allowed_path, sort_directory_entries, DirectoryTreeBudget,
};
use super::query::get_skill_detail_with_row_impl;
use super::remote_path::resolve_remote_allowed_path;
use super::types::DirectoryTreeEntry;

#[derive(Debug, Clone)]
pub struct SkillPathAccessContext {
    pub skill_id: String,
    pub agent_id: Option<String>,
    pub row_id: Option<String>,
}

pub async fn read_skill_content_for_target_impl(
    pool: &DbPool,
    active_target: ActiveTarget,
    skill_id: &str,
) -> Result<String, CentralSkillsError> {
    let skill = db::get_skill_by_id(pool, skill_id)
        .await?
        .ok_or_else(|| CentralSkillsError::SkillNotFound(skill_id.to_string()))?;

    match active_target {
        ActiveTarget::Local => {
            let file_path = skill.file_path.clone();
            run_blocking_fs("skill content read", move || {
                read_skill_file_content(&file_path)
            })
            .await
        }
        ActiveTarget::Ssh(_) | ActiveTarget::Wsl(_) => {
            let connection = connect_remote_target(&active_target)
                .await
                .map_err(|e| CentralSkillsError::Remote(e.to_string()))?;
            read_remote_skill_content(&connection, &skill.file_path).await
        }
    }
}

pub(super) async fn read_remote_skill_content(
    connection: &ConnectedRemoteTarget,
    path: &str,
) -> Result<String, CentralSkillsError> {
    let max_bytes = ResourceBudget::default_skill().file_bytes;
    let bytes = connection
        .read_file_bounded(path, max_bytes)
        .await
        .map_err(|error| map_remote_file_read_error(error, max_bytes))?;
    String::from_utf8(bytes).map_err(|_| CentralSkillsError::SkillFileNotUtf8 { target: "Remote" })
}

fn map_remote_file_read_error(
    error: crate::targets::TargetsError,
    max_bytes: u64,
) -> CentralSkillsError {
    if matches!(
        error,
        crate::targets::TargetsError::RemoteFileTooLarge { .. }
    ) {
        CentralSkillsError::Budget(BudgetExceeded::new(
            "Remote skill file",
            max_bytes.saturating_add(1),
            max_bytes,
        ))
    } else {
        CentralSkillsError::Remote(error.to_string())
    }
}

pub async fn read_file_by_path_for_target_impl(
    pool: &DbPool,
    active_target: ActiveTarget,
    path: &str,
    access: &SkillPathAccessContext,
) -> Result<String, CentralSkillsError> {
    let access_root = resolve_skill_access_root(pool, access).await?;
    match active_target {
        ActiveTarget::Local => {
            let path = path.to_string();
            run_blocking_fs("skill file read", move || {
                read_file_by_path_impl(&path, &access_root)
            })
            .await
        }
        ActiveTarget::Ssh(_) | ActiveTarget::Wsl(_) => {
            let connection = connect_remote_target(&active_target)
                .await
                .map_err(|e| CentralSkillsError::Remote(e.to_string()))?;
            read_remote_file_by_path_impl(&connection, path, &access_root).await
        }
    }
}

pub async fn list_directory_tree_for_target_impl(
    pool: &DbPool,
    active_target: ActiveTarget,
    path: &str,
    access: &SkillPathAccessContext,
) -> Result<Vec<DirectoryTreeEntry>, CentralSkillsError> {
    let access_root = resolve_skill_access_root(pool, access).await?;
    match active_target {
        ActiveTarget::Local => {
            let path = path.to_string();
            run_blocking_fs("skill directory tree listing", move || {
                list_directory_tree_impl(&path, &access_root)
            })
            .await
        }
        ActiveTarget::Ssh(_) | ActiveTarget::Wsl(_) => {
            let connection = connect_remote_target(&active_target)
                .await
                .map_err(|e| CentralSkillsError::Remote(e.to_string()))?;
            list_remote_directory_tree_impl(&connection, path, &access_root).await
        }
    }
}

async fn list_remote_directory_tree_impl(
    connection: &ConnectedRemoteTarget,
    path: &str,
    access_root: &str,
) -> Result<Vec<DirectoryTreeEntry>, CentralSkillsError> {
    let allowed_path = resolve_remote_allowed_path(connection, access_root, path).await?;
    let info = connection
        .inspect_path(&allowed_path)
        .await
        .map_err(|e| CentralSkillsError::Remote(e.to_string()))?
        .ok_or_else(|| CentralSkillsError::RemotePathMissing(allowed_path.clone()))?;
    if !remote_file_type_is_dir(&info.file_type) {
        return Err(CentralSkillsError::RemotePathNotDirectory(allowed_path));
    }

    let mut budget = DirectoryTreeBudget::new(ResourceBudget::default_skill());
    let mut root_entries =
        fetch_remote_directory_entries(connection, &allowed_path, &mut budget).await?;
    sort_directory_entries(&mut root_entries);

    let mut queue: VecDeque<(usize, &mut DirectoryTreeEntry)> =
        root_entries.iter_mut().map(|entry| (1, entry)).collect();
    while let Some((depth, entry)) = queue.pop_front() {
        if depth >= budget.limits.tree_depth {
            return Err(CentralSkillsError::TreeDepthExceeded {
                path: entry.path.clone(),
                limit: budget.limits.tree_depth,
            });
        }
        if entry.file_type == "dir" {
            let mut children =
                fetch_remote_directory_entries(connection, &entry.path, &mut budget).await?;
            sort_directory_entries(&mut children);
            entry.children = children;
            for child in &mut entry.children {
                if child.file_type == "dir" {
                    queue.push_back((depth + 1, child));
                }
            }
        }
    }

    Ok(root_entries)
}

async fn fetch_remote_directory_entries(
    connection: &ConnectedRemoteTarget,
    path: &str,
    budget: &mut DirectoryTreeBudget,
) -> Result<Vec<DirectoryTreeEntry>, CentralSkillsError> {
    let entries = connection
        .list_dir(path)
        .await
        .map_err(|e| CentralSkillsError::Remote(e.to_string()))?;
    if entries.len() > budget.remaining_entries {
        return Err(CentralSkillsError::TreeEntriesExceeded {
            path: path.to_string(),
            limit: budget.limits.tree_entries,
        });
    }
    budget.remaining_entries -= entries.len();
    let mut results = Vec::with_capacity(entries.len());
    for entry in entries {
        let child_path = PathBuf::from(path).join(&entry.name);
        results.push(DirectoryTreeEntry {
            name: entry.name,
            path: child_path.to_string_lossy().replace('\\', "/"),
            file_type: entry.file_type,
            symlink_target: entry.symlink_target,
            children: Vec::new(),
        });
    }
    Ok(results)
}

pub async fn open_in_file_manager_for_target_impl(
    pool: &DbPool,
    active_target: ActiveTarget,
    path: &str,
    access: &SkillPathAccessContext,
) -> Result<(), CentralSkillsError> {
    if active_target.is_remote_like() {
        return Err(CentralSkillsError::RemoteOpenInFileManagerUnsupported);
    }
    let access_root = resolve_skill_access_root(pool, access).await?;
    open_in_file_manager_checked_impl(path, &access_root)
}

pub(super) fn open_in_file_manager_checked_impl(
    path: &str,
    access_root: &str,
) -> Result<(), CentralSkillsError> {
    let resolved = resolve_local_allowed_path(access_root, path)?;
    if !resolved.exists() {
        return Err(CentralSkillsError::PathMissing(
            resolved.display().to_string(),
        ));
    }
    open_in_file_manager_impl(&resolved.to_string_lossy())
}

fn open_in_file_manager_impl(path: &str) -> Result<(), CentralSkillsError> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| CentralSkillsError::io("Failed to open", e))?;
    }

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(path)
            .spawn()
            .map_err(|e| CentralSkillsError::io("Failed to open", e))?;
    }

    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|e| CentralSkillsError::io("Failed to open", e))?;
    }

    Ok(())
}

async fn read_remote_file_by_path_impl(
    connection: &ConnectedRemoteTarget,
    path: &str,
    access_root: &str,
) -> Result<String, CentralSkillsError> {
    let budget = ResourceBudget::default_skill();
    let allowed_path = resolve_remote_allowed_path(connection, access_root, path).await?;
    let info = connection
        .inspect_path(&allowed_path)
        .await
        .map_err(|e| CentralSkillsError::Remote(e.to_string()))?
        .ok_or_else(|| CentralSkillsError::RemotePathMissing(allowed_path.clone()))?;
    if info.file_type != "file" {
        return Err(CentralSkillsError::RemotePathNotFile(allowed_path));
    }
    let bytes = connection
        .read_file_bounded(&allowed_path, budget.file_bytes)
        .await
        .map_err(|error| map_remote_file_read_error(error, budget.file_bytes))?;
    String::from_utf8(bytes).map_err(|_| CentralSkillsError::SkillFileNotUtf8 { target: "Remote" })
}

async fn resolve_skill_access_root(
    pool: &DbPool,
    access: &SkillPathAccessContext,
) -> Result<String, CentralSkillsError> {
    let detail = get_skill_detail_with_row_impl(
        pool,
        &access.skill_id,
        access.agent_id.as_deref(),
        access.row_id.as_deref(),
    )
    .await?;
    Ok(detail.dir_path)
}

#[cfg(test)]
mod path_guard_tests {
    use std::sync::Arc;

    use crate::targets::{
        ConnectedRemoteTarget, ConnectedSshTarget, ConnectedWslTarget, RemoteTargetConfig,
        SshAuthMethod, WslTargetConfig,
    };
    use crate::test_support::FakeRunner;

    use super::*;

    fn fake_remote_connection(runner: Arc<FakeRunner>) -> ConnectedRemoteTarget {
        let target = RemoteTargetConfig {
            id: "ssh-test".to_string(),
            label: "SSH test".to_string(),
            host: "example.invalid".to_string(),
            username: "alice".to_string(),
            port: 22,
            auth_method: SshAuthMethod::Key,
            key_path: "~/.ssh/id_ed25519".to_string(),
            credential_key: None,
            protected_password: None,
            password: None,
            remote_home: "/home/alice".to_string(),
            remote_os: "Linux".to_string(),
            symlink_enabled: true,
        };
        ConnectedRemoteTarget::Ssh(ConnectedSshTarget::for_tests_with_runner(target, runner))
    }

    fn fake_wsl_connection(runner: Arc<FakeRunner>) -> ConnectedRemoteTarget {
        ConnectedRemoteTarget::Wsl(ConnectedWslTarget::for_tests_with_runner(
            WslTargetConfig {
                id: "wsl-test".to_string(),
                label: "WSL test".to_string(),
                distribution: "Ubuntu-24.04".to_string(),
                remote_home: "/home/alice".to_string(),
                remote_os: "Linux".to_string(),
                symlink_enabled: true,
            },
            runner,
        ))
    }

    #[tokio::test]
    async fn remote_read_uses_canonical_candidate_for_inspect_and_read() {
        for make_connection in [fake_remote_connection, fake_wsl_connection] {
            let runner = Arc::new(FakeRunner::new());
            runner.push_success("/canonical/skill/docs/README.md\0");
            runner.push_success("file\t\n");
            runner.push_success("canonical content");
            let connection = make_connection(runner.clone());

            let content =
                read_remote_file_by_path_impl(&connection, "docs-link/README.md", "/install/skill")
                    .await
                    .unwrap();

            assert_eq!(content, "canonical content");
            let calls = runner.calls();
            assert_eq!(calls.len(), 3);
            for call in &calls[1..] {
                let command = call.args.last().unwrap();
                assert!(command.contains("/canonical/skill/docs/README.md"));
                assert!(!command.contains("docs-link"));
            }
            let read = calls.last().unwrap();
            assert!(read.args.last().unwrap().contains("wc -c"));
            assert!(read.args.last().unwrap().contains("bs=1048577 count=1"));
        }
    }

    #[tokio::test]
    async fn remote_main_skill_read_has_ssh_wsl_size_and_utf8_parity() {
        for make_connection in [fake_remote_connection, fake_wsl_connection] {
            let runner = Arc::new(FakeRunner::new());
            runner.push_output(44, "", "secret detail");
            runner.push_output_bytes(0, &[0xff, 0xfe], &[]);
            let connection = make_connection(runner);

            assert!(matches!(
                read_remote_skill_content(&connection, "/remote/SKILL.md")
                    .await
                    .unwrap_err(),
                CentralSkillsError::Budget(_)
            ));
            assert!(matches!(
                read_remote_skill_content(&connection, "/remote/SKILL.md")
                    .await
                    .unwrap_err(),
                CentralSkillsError::SkillFileNotUtf8 { target: "Remote" }
            ));
        }
    }

    #[tokio::test]
    async fn remote_directory_entrypoint_uses_canonical_candidate() {
        let runner = Arc::new(FakeRunner::new());
        runner.push_success("/canonical/skill/docs\0");
        runner.push_success("dir\t\n");
        runner.push_success("README.md\tfile\t\n");
        let connection = fake_remote_connection(runner.clone());

        let entries = list_remote_directory_tree_impl(&connection, "docs-link", "/install/skill")
            .await
            .unwrap();

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path, "/canonical/skill/docs/README.md");
        let calls = runner.calls();
        assert_eq!(calls.len(), 3);
        for call in &calls[1..] {
            let command = call.args.last().unwrap();
            assert!(command.contains("/canonical/skill/docs"));
            assert!(!command.contains("docs-link"));
        }
    }

    #[tokio::test]
    async fn remote_canonical_escape_prevents_inspect_and_read() {
        let runner = Arc::new(FakeRunner::new());
        runner.push_output(44, "", "sensitive resolver detail");
        let connection = fake_remote_connection(runner.clone());

        let error = read_remote_file_by_path_impl(&connection, "docs/passwd", "/install/skill")
            .await
            .unwrap_err();

        assert!(matches!(error, CentralSkillsError::RemoteCanonicalEscape));
        assert_eq!(runner.calls().len(), 1);
        assert!(!error.to_string().contains("sensitive"));
    }
}
