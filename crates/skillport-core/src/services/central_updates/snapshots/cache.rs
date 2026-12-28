use std::collections::{HashMap, HashSet};
use std::ops::Deref;
use std::sync::{Arc, Mutex};

use crate::services::github_import::{GitHubRepoRef, GitHubRepoSnapshot, GithubImportError};

const DEFAULT_SNAPSHOT_CACHE_MAX_ENTRIES: usize = 8;
const DEFAULT_SNAPSHOT_CACHE_MAX_BYTES: u64 = 256 * 1024 * 1024;

pub(crate) fn snapshot_cache_ttl() -> chrono::Duration {
    chrono::Duration::minutes(10)
}

pub(crate) type SharedGitHubSnapshots = HashMap<String, Arc<CentralUpdateRepositorySnapshot>>;

/// Immutable repository identity plus the bounded bytes acquired for one
/// Central Update refresh. The display branch remains in the cache key; this
/// value proves which commit and repository digest produced the inventory.
#[derive(Debug)]
pub(crate) struct CentralUpdateRepositorySnapshot {
    pub(crate) resolved_commit_sha: String,
    pub(crate) snapshot_digest: String,
    pub(crate) complete_repository: bool,
    pub(crate) complete_source_paths: HashSet<String>,
    snapshot: Arc<GitHubRepoSnapshot>,
}

impl CentralUpdateRepositorySnapshot {
    pub(crate) fn new(
        resolved_commit_sha: String,
        snapshot_digest: String,
        snapshot: impl Into<Arc<GitHubRepoSnapshot>>,
    ) -> Self {
        Self {
            resolved_commit_sha,
            snapshot_digest,
            complete_repository: true,
            complete_source_paths: HashSet::new(),
            snapshot: snapshot.into(),
        }
    }

    pub(crate) fn new_partial(
        resolved_commit_sha: String,
        snapshot_digest: String,
        snapshot: impl Into<Arc<GitHubRepoSnapshot>>,
        complete_source_paths: HashSet<String>,
    ) -> Self {
        Self {
            resolved_commit_sha,
            snapshot_digest,
            complete_repository: false,
            complete_source_paths,
            snapshot: snapshot.into(),
        }
    }

    pub(crate) fn matches_identity(&self, commit_sha: &str, snapshot_digest: &str) -> bool {
        self.complete_repository
            && self.resolved_commit_sha == commit_sha
            && self.snapshot_digest == snapshot_digest
    }
}

impl Deref for CentralUpdateRepositorySnapshot {
    type Target = GitHubRepoSnapshot;

    fn deref(&self) -> &Self::Target {
        &self.snapshot
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct SnapshotCacheLimits {
    pub(super) max_entries: usize,
    pub(super) max_bytes: u64,
    pub(super) ttl: chrono::Duration,
}

impl Default for SnapshotCacheLimits {
    fn default() -> Self {
        Self {
            max_entries: DEFAULT_SNAPSHOT_CACHE_MAX_ENTRIES,
            max_bytes: DEFAULT_SNAPSHOT_CACHE_MAX_BYTES,
            ttl: snapshot_cache_ttl(),
        }
    }
}

pub struct CentralUpdateSnapshotCache {
    limits: SnapshotCacheLimits,
    state: Mutex<SnapshotCacheState>,
}

#[derive(Default)]
struct SnapshotCacheState {
    #[cfg(feature = "test-support")]
    upstream: SharedGitHubSnapshots,
    snapshots: HashMap<String, CachedGitHubSnapshot>,
    retained_bytes: u64,
    next_access_seq: u64,
}

struct CachedGitHubSnapshot {
    snapshot: Arc<CentralUpdateRepositorySnapshot>,
    retained_bytes: u64,
    cached_at: chrono::DateTime<chrono::Utc>,
    last_access_seq: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SnapshotCacheInsertOutcome {
    Cached,
    CurrentUseOnly,
}

impl Default for CentralUpdateSnapshotCache {
    fn default() -> Self {
        Self {
            limits: SnapshotCacheLimits::default(),
            state: Mutex::new(SnapshotCacheState::default()),
        }
    }
}

impl CentralUpdateSnapshotCache {
    /// 挂载测试的隔离上游，替代下载而非改变生产缓存策略。
    #[cfg(feature = "test-support")]
    pub fn set_fixture_upstream(
        &self,
        repo: GitHubRepoRef,
        sha: String,
        files: HashMap<String, Vec<u8>>,
    ) {
        let snapshot = GitHubRepoSnapshot { files };
        let digest =
            crate::services::github_import::repository_snapshot_digest_from_local(&snapshot);
        self.state.lock().unwrap().upstream.insert(
            repo_cache_key(&repo),
            Arc::new(CentralUpdateRepositorySnapshot::new(sha, digest, snapshot)),
        );
    }

    #[cfg(feature = "test-support")]
    pub fn clear_fixture_upstream(&self) {
        self.state.lock().unwrap().upstream.clear();
    }
    #[cfg(feature = "test-support")]
    pub(super) fn fixture_upstream(
        &self,
        key: &str,
    ) -> Option<Arc<CentralUpdateRepositorySnapshot>> {
        let state = self.state.lock().unwrap();
        if state.upstream.is_empty() {
            return None;
        }
        Some(
            state
                .upstream
                .get(key)
                .expect("unconfigured isolated source")
                .clone(),
        )
    }
    pub(crate) fn get_fresh(&self, key: &str) -> Option<Arc<CentralUpdateRepositorySnapshot>> {
        self.get_fresh_at(key, chrono::Utc::now())
    }

    pub(super) fn get_fresh_at(
        &self,
        key: &str,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Option<Arc<CentralUpdateRepositorySnapshot>> {
        match self.state.lock() {
            Ok(mut state) => {
                prune_expired_cache_entries(&mut state, self.limits.ttl, now);
                let access_seq = next_access_seq(&mut state);
                state.snapshots.get_mut(key).map(|cached| {
                    cached.last_access_seq = access_seq;
                    Arc::clone(&cached.snapshot)
                })
            }
            Err(_error) => {
                tracing::warn!("Central update snapshot cache lock is poisoned during read");
                None
            }
        }
    }

    pub(crate) fn insert(
        &self,
        key: String,
        snapshot: impl Into<Arc<CentralUpdateRepositorySnapshot>>,
    ) -> Result<SnapshotCacheInsertOutcome, GithubImportError> {
        self.insert_at(key, snapshot.into(), chrono::Utc::now())
    }

    pub(super) fn insert_at(
        &self,
        key: String,
        snapshot: Arc<CentralUpdateRepositorySnapshot>,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<SnapshotCacheInsertOutcome, GithubImportError> {
        let retained_bytes = snapshot.retained_bytes()?;
        if retained_bytes > self.limits.max_bytes || self.limits.max_entries == 0 {
            if let Ok(mut state) = self.state.lock() {
                prune_expired_cache_entries(&mut state, self.limits.ttl, now);
                remove_cache_entry(&mut state, &key);
            }
            tracing::debug!(
                retained_bytes,
                reason = "oversized",
                "Central update snapshot is available for the current request but not cached"
            );
            return Ok(SnapshotCacheInsertOutcome::CurrentUseOnly);
        }

        match self.state.lock() {
            Ok(mut state) => {
                prune_expired_cache_entries(&mut state, self.limits.ttl, now);
                remove_cache_entry(&mut state, &key);

                while state.snapshots.len() >= self.limits.max_entries
                    || state
                        .retained_bytes
                        .checked_add(retained_bytes)
                        .is_none_or(|total| total > self.limits.max_bytes)
                {
                    let Some(victim_key) = state
                        .snapshots
                        .iter()
                        .min_by(|(left_key, left), (right_key, right)| {
                            left.last_access_seq
                                .cmp(&right.last_access_seq)
                                .then_with(|| left_key.cmp(right_key))
                        })
                        .map(|(victim_key, _)| victim_key.clone())
                    else {
                        break;
                    };
                    if let Some(victim) = state.snapshots.remove(&victim_key) {
                        state.retained_bytes =
                            state.retained_bytes.saturating_sub(victim.retained_bytes);
                    }
                }

                let access_seq = next_access_seq(&mut state);
                state.retained_bytes = state
                    .retained_bytes
                    .checked_add(retained_bytes)
                    .ok_or(GithubImportError::SnapshotSizeOverflow)?;
                state.snapshots.insert(
                    key,
                    CachedGitHubSnapshot {
                        snapshot,
                        retained_bytes,
                        cached_at: now,
                        last_access_seq: access_seq,
                    },
                );
                tracing::debug!(
                    entries = state.snapshots.len(),
                    retained_bytes = state.retained_bytes,
                    reason = "insert",
                    "Central update snapshot cache state changed"
                );
                Ok(SnapshotCacheInsertOutcome::Cached)
            }
            Err(_error) => {
                tracing::warn!("Central update snapshot cache lock is poisoned during insert");
                Ok(SnapshotCacheInsertOutcome::CurrentUseOnly)
            }
        }
    }

    pub fn clear(&self) {
        match self.state.lock() {
            Ok(mut state) => *state = SnapshotCacheState::default(),
            Err(_error) => {
                tracing::warn!("Central update snapshot cache lock is poisoned during clear");
            }
        }
    }

    #[cfg(test)]
    pub(super) fn with_limits(limits: SnapshotCacheLimits) -> Self {
        Self {
            limits,
            state: Mutex::new(SnapshotCacheState::default()),
        }
    }

    #[cfg(test)]
    pub(super) fn metrics(&self) -> (usize, u64) {
        let state = self.state.lock().expect("snapshot cache state");
        (state.snapshots.len(), state.retained_bytes)
    }
}

fn next_access_seq(state: &mut SnapshotCacheState) -> u64 {
    let next = state.next_access_seq;
    state.next_access_seq = state.next_access_seq.wrapping_add(1);
    next
}

fn prune_expired_cache_entries(
    state: &mut SnapshotCacheState,
    ttl: chrono::Duration,
    now: chrono::DateTime<chrono::Utc>,
) {
    let expired_keys = state
        .snapshots
        .iter()
        .filter(|(_, cached)| now.signed_duration_since(cached.cached_at) > ttl)
        .map(|(key, _)| key.clone())
        .collect::<Vec<_>>();
    for key in expired_keys {
        remove_cache_entry(state, &key);
    }
}

fn remove_cache_entry(state: &mut SnapshotCacheState, key: &str) {
    if let Some(removed) = state.snapshots.remove(key) {
        state.retained_bytes = state.retained_bytes.saturating_sub(removed.retained_bytes);
    }
}

pub fn repo_cache_key(repo: &GitHubRepoRef) -> String {
    format!("{}/{}/{}", repo.owner, repo.repo, repo.branch)
}
