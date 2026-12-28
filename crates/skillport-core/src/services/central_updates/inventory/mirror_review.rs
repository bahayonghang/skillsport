//! A mirror always uses complete repository snapshots. The inventory may be
//! partial or stale, so it is never authority for this destructive operation.
use super::super::{repo_cache_key, snapshots::SharedGitHubSnapshots, CentralUpdatesError};
use super::{ForceRepositoryMirrorRequest, ForceRepositoryMirrorResult};
use crate::{
    db::{self, repos::agents_repo, DbPool},
    services::{central_skills, github_import::GitHubRepoRef},
    targets::ActiveTarget,
};
use std::{collections::BTreeMap, sync::Arc};

pub(crate) enum MirrorMode {
    Legacy,
    Preview,
    Confirm(Arc<MirrorPlan>),
}
pub(crate) enum MirrorOutcome {
    Preview(Arc<MirrorPlan>),
    Applied(Box<ForceRepositoryMirrorResult>),
}

impl MirrorOutcome {
    pub(crate) fn applied(self) -> Result<ForceRepositoryMirrorResult, CentralUpdatesError> {
        match self {
            Self::Applied(result) => Ok(*result),
            Self::Preview(_) => Err(CentralUpdatesError::SnapshotChanged),
        }
    }
}

#[derive(PartialEq, Eq)]
struct Repository {
    key: String,
    commit: String,
    digest: String,
}

#[derive(PartialEq, Eq)]
pub(super) struct Tracked {
    pub uid: String,
    pub repository: String,
    pub path: Option<String>,
    pub directory: Option<std::path::PathBuf>,
    pub local_hash: Option<String>,
}

/// Process-only authority. Callers can inspect the affected items but cannot
/// invent a plan, replace paths, or submit different deletion flags.
#[derive(PartialEq, Eq)]
pub struct MirrorPlan {
    target: String,
    root: String,
    repositories: BTreeMap<String, Repository>,
    pub(super) tracked: BTreeMap<String, Tracked>,
    pub(super) added: BTreeMap<(String, String), String>,
    pub(super) missing_hashes: BTreeMap<String, Option<String>>,
    pub(super) deleted: central_skills::ReviewedDeletes,
}

impl MirrorPlan {
    pub fn updates(&self) -> impl ExactSizeIterator<Item = &str> {
        self.tracked.keys().map(String::as_str)
    }
    pub fn additions(&self) -> impl ExactSizeIterator<Item = (&str, &str, &str)> {
        self.added
            .iter()
            .map(|((repo, path), id)| (repo.as_str(), path.as_str(), id.as_str()))
    }
    pub fn deletions(&self) -> impl ExactSizeIterator<Item = &central_skills::ReviewedDelete> {
        self.deleted.values()
    }
    pub fn repositories(&self) -> impl ExactSizeIterator<Item = &str> {
        self.repositories.keys().map(String::as_str)
    }
    pub(crate) fn request(&self) -> ForceRepositoryMirrorRequest {
        ForceRepositoryMirrorRequest {
            repository_ids: self.repositories.keys().cloned().collect(),
            delete_missing: true,
            import_added: true,
            overwrite_tracked: true,
            remove_copy_installations_for_deleted: true,
        }
    }
    pub(super) async fn new(
        pool: &DbPool,
        target: &ActiveTarget,
        repos: &[(db::SkillRepository, GitHubRepoRef)],
        snapshots: &SharedGitHubSnapshots,
        request: &ForceRepositoryMirrorRequest,
    ) -> Result<Self, CentralUpdatesError> {
        if repos.len() != request.repository_ids.len()
            || !request.delete_missing
            || !request.remove_copy_installations_for_deleted
            || !request.import_added
            || !request.overwrite_tracked
        {
            return Err(CentralUpdatesError::SnapshotChanged);
        }
        let mut repositories = BTreeMap::new();
        for (repo, reference) in repos {
            let key = repo_cache_key(reference);
            let snapshot = snapshots
                .get(&key)
                .filter(|s| s.complete_repository)
                .ok_or(CentralUpdatesError::SnapshotChanged)?;
            repositories.insert(
                repo.id.clone(),
                Repository {
                    key,
                    commit: snapshot.resolved_commit_sha.clone(),
                    digest: snapshot.snapshot_digest.clone(),
                },
            );
        }
        let root = agents_repo::get_agent_by_id(pool, "central")
            .await?
            .ok_or(CentralUpdatesError::SnapshotChanged)?
            .global_skills_dir;
        Ok(Self {
            target: target.id().to_owned(),
            root,
            repositories,
            tracked: BTreeMap::new(),
            added: BTreeMap::new(),
            missing_hashes: BTreeMap::new(),
            deleted: BTreeMap::new(),
        })
    }
}
