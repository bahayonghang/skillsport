//! Desktop-only source actions. Keep 1.x commands intact, including their
//! OperationRunner audit boundaries. A qualified key alone cannot authorize a
//! different source if a higher-priority folder appeared after the scan.
use super::*;
use crate::{
    fs_util::run_blocking_fs_with,
    ipc_error::{IpcError, IpcResult},
    services::{
        bounded_ingestion::{read_file_text_bounded, ReadLimit},
        central_mutation::{acquire_central_mutation_guard, DEFAULT_CENTRAL_MUTATION_TIMEOUT},
        installation::{
            install::reject_pending_recovery, local_dir_import::reject_nested_symlinks,
        },
        resource_budget::DEFAULT_FILE_BYTES,
    },
};

#[derive(Clone, Debug)]
pub struct SourceKey {
    pub vault: String,
    pub id: String,
    directory: String,
}

impl SourceKey {
    pub fn from_skill(vault: &str, skill: &ObsidianSkill) -> Self {
        Self {
            vault: vault.into(),
            id: skill.id.clone(),
            directory: skill.dir_path.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Destination {
    Central,
    Platform { agent: String, symlink: bool },
}

fn unavailable() -> IpcError {
    IpcError::new(
        "internal.unexpected",
        "The selected source is unavailable.",
        true,
    )
}

async fn current(state: &AppState, key: &SourceKey) -> IpcResult<ObsidianSkill> {
    get_obsidian_vault_skills(state, key.vault.clone())
        .await?
        .into_iter()
        .find(|s| s.id == key.id && s.dir_path == key.directory)
        .ok_or_else(unavailable)
}

fn checked_document(row: &ObsidianSkill) -> IpcResult<PathBuf> {
    let root = Path::new(&row.project_path)
        .canonicalize()
        .map_err(|_| unavailable())?;
    let directory = Path::new(&row.dir_path)
        .canonicalize()
        .map_err(|_| unavailable())?;
    let path = Path::new(&row.file_path)
        .canonicalize()
        .map_err(|_| unavailable())?;
    if !directory.starts_with(&root) || path != directory.join("SKILL.md") || !path.is_file() {
        return Err(unavailable());
    }
    Ok(path)
}

pub async fn read_source(state: &AppState, key: &SourceKey) -> IpcResult<String> {
    let row = current(state, key).await?;
    run_blocking_fs_with(
        "Vault document",
        move || {
            read_file_text_bounded(
                &checked_document(&row)?,
                ReadLimit::new("Vault SKILL.md", DEFAULT_FILE_BYTES),
            )
            .map_err(|_| unavailable())
        },
        |_, _| unavailable(),
    )
    .await
}

pub async fn import_source(
    state: &AppState,
    key: &SourceKey,
    destination: Destination,
) -> IpcResult<()> {
    let guard = acquire_central_mutation_guard("obsidian_import", DEFAULT_CENTRAL_MUTATION_TIMEOUT)
        .await
        .map_err(|_| unavailable())?;
    let row = current(state, key).await?;
    let (directory, id) = run_blocking_fs_with(
        "Vault import source",
        move || {
            checked_document(&row)?;
            reject_nested_symlinks(Path::new(&row.dir_path)).map_err(|_| unavailable())?;
            let id = Path::new(&row.dir_path)
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(unavailable)?
                .to_owned();
            Ok((row.dir_path, id))
        },
        |_, _| unavailable(),
    )
    .await?;
    let context = state
        .resolve_target_context()
        .await
        .map_err(|_| unavailable())?;
    if context.target().is_remote_like() {
        return Err(unavailable());
    }
    reject_pending_recovery(context.db(), context.target(), &id)
        .await
        .map_err(|_| unavailable())?;
    match destination {
        Destination::Platform { agent, symlink } => {
            if agent == "central"
                || !crate::db::get_agent_by_id(context.db(), &agent)
                    .await
                    .map_err(|_| unavailable())?
                    .is_some_and(|a| a.is_enabled)
            {
                return Err(unavailable());
            }
            let method = if symlink { "symlink" } else { "copy" };
            import_obsidian_skill_to_platform(state, directory, agent.clone(), Some(method.into()))
                .await?;
            let installed = crate::db::get_skill_installations(context.db(), &id)
                .await
                .map_err(|_| unavailable())?;
            if !installed
                .iter()
                .any(|i| i.agent_id == agent && i.link_type == method)
            {
                return Err(unavailable());
            }
        }
        Destination::Central => {
            let target = obsidian::central_root(context.db())
                .await
                .map_err(|_| unavailable())?
                .join(&id);
            import_central(state, directory, Some(&guard)).await?;
            let stored = crate::db::get_skill_by_id(context.db(), &id)
                .await
                .map_err(|_| unavailable())?;
            if !stored.is_some_and(|s| {
                s.is_central
                    && s.canonical_path.as_deref().map(Path::new) == Some(target.as_path())
                    && Path::new(&s.file_path) == target.join("SKILL.md")
            }) {
                return Err(unavailable());
            }
        }
    }
    Ok(())
}
