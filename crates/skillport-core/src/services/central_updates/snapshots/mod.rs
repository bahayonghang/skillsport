//! GitHub repository snapshot cache and bulk snapshot preparation.
//!
//! Short-lived snapshots are shared by Central update check and update flows
//! so "check, then update" reuses the archive that was just downloaded
//! without copying credentials into target DBs. `AppState` owns one cache
//! instance for the whole app (re-exported from `lib.rs` as
//! `crate::CentralUpdateSnapshotCache`).

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use futures_util::stream::{FuturesUnordered, StreamExt as _};
use tokio::sync::Semaphore;

#[cfg(test)]
use crate::services::github_import::GitHubRepoSnapshot;
use crate::services::github_import::{self, GitHubRepoRef, GithubImportError};

use super::error::CentralUpdatesError;
use super::types::{PreparedSkillUpdate, SnapshotCachePolicy};

mod cache;
pub use cache::CentralUpdateSnapshotCache;
#[cfg(test)]
pub(crate) use cache::SnapshotCacheInsertOutcome;
#[cfg(test)]
use cache::SnapshotCacheLimits;
pub(crate) use cache::{
    repo_cache_key, snapshot_cache_ttl, CentralUpdateRepositorySnapshot, SharedGitHubSnapshots,
};

const SNAPSHOT_DOWNLOAD_CONCURRENCY: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SnapshotProgressStatus {
    Started,
    RepositoryStarted,
    RepositoryCompleted,
    RepositoryFailed,
    Finalizing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SnapshotProgressEvent {
    pub status: SnapshotProgressStatus,
    pub total: usize,
    pub completed: usize,
    pub repository_key: Option<String>,
    pub repository_name: Option<String>,
}

impl SnapshotProgressEvent {
    pub(crate) fn finalizing(total: usize, completed: usize) -> Self {
        Self {
            status: SnapshotProgressStatus::Finalizing,
            total,
            completed,
            repository_key: None,
            repository_name: None,
        }
    }
}

pub type SnapshotProgressReporter = Arc<dyn Fn(SnapshotProgressEvent) + Send + Sync + 'static>;

fn build_narrow_repo_plans_for_prepared(
    prepared: &[PreparedSkillUpdate],
) -> (Vec<GitHubRepoRef>, HashMap<String, UpdateCenterRepoPlan>) {
    let mut repos = Vec::new();
    let mut plans = HashMap::<String, UpdateCenterRepoPlan>::new();
    for prepared_skill in prepared {
        let Some(source) = &prepared_skill.source else {
            continue;
        };
        let key = repo_cache_key(&source.repo);
        repos.push(source.repo.clone());
        let normalized_path = super::fs::normalize_repo_path(&source.source_path)
            .unwrap_or_else(|_| source.source_path.clone());
        plans
            .entry(key)
            .or_insert_with(|| UpdateCenterRepoPlan {
                include_sync_buckets: false,
                ..Default::default()
            })
            .tracked_source_paths
            .insert(normalized_path);
    }
    (repos, plans)
}

async fn download_full_repository_snapshot(
    client: &reqwest::Client,
    repo: &GitHubRepoRef,
    auth: Option<&str>,
) -> Result<CentralUpdateRepositorySnapshot, GithubImportError> {
    let resolved_commit_sha = github_import::resolve_commit_sha(client, repo, auth).await?;
    let pinned_repo = github_import::pinned_repo_ref(repo, &resolved_commit_sha);
    let snapshot = github_import::download_repo_snapshot(client, &pinned_repo, auth).await?;
    let snapshot_digest = github_import::repository_snapshot_digest_from_local(&snapshot);
    Ok(CentralUpdateRepositorySnapshot::new(
        resolved_commit_sha,
        snapshot_digest,
        snapshot,
    ))
}

pub(crate) async fn prepare_snapshots(
    client: &reqwest::Client,
    auth_token: Option<&str>,
    prepared: &[PreparedSkillUpdate],
    cache: &CentralUpdateSnapshotCache,
) -> Result<SharedGitHubSnapshots, CentralUpdatesError> {
    prepare_snapshots_with_policy_and_progress(
        client,
        auth_token,
        prepared,
        cache,
        SnapshotCachePolicy::UseFresh,
        None,
    )
    .await
}

pub(crate) async fn prepare_snapshots_with_policy_and_progress(
    client: &reqwest::Client,
    auth_token: Option<&str>,
    prepared: &[PreparedSkillUpdate],
    cache: &CentralUpdateSnapshotCache,
    cache_policy: SnapshotCachePolicy,
    progress: Option<SnapshotProgressReporter>,
) -> Result<SharedGitHubSnapshots, CentralUpdatesError> {
    let acquisition =
        acquire_prepared_snapshots(client, auth_token, prepared, cache, cache_policy, progress)
            .await?;
    match acquisition.failures.into_iter().next() {
        Some(failure) => Err(failure.error),
        None => Ok(acquisition.snapshots),
    }
}

pub(crate) async fn acquire_prepared_snapshots(
    client: &reqwest::Client,
    auth_token: Option<&str>,
    prepared: &[PreparedSkillUpdate],
    cache: &CentralUpdateSnapshotCache,
    cache_policy: SnapshotCachePolicy,
    progress: Option<SnapshotProgressReporter>,
) -> Result<SnapshotAcquisition, CentralUpdatesError> {
    let (repos, plans) = build_narrow_repo_plans_for_prepared(prepared);
    let client = client.clone();
    let auth = auth_token.map(str::to_string);
    prepare_update_center_snapshots_collecting_failures_with_acquirer(
        &repos,
        Some(&plans),
        cache,
        cache_policy,
        progress,
        SNAPSHOT_DOWNLOAD_CONCURRENCY,
        move |repo, _plan| {
            let client = client.clone();
            let auth = auth.clone();
            async move {
                download_full_repository_snapshot(&client, &repo, auth.as_deref())
                    .await
                    .map(UpdateCenterRepoAcquireOutcome::Snapshot)
            }
        },
    )
    .await
}

pub(crate) async fn prepare_snapshots_for_repo_refs(
    client: &reqwest::Client,
    auth_token: Option<&str>,
    repos: &[GitHubRepoRef],
    cache: &CentralUpdateSnapshotCache,
) -> Result<SharedGitHubSnapshots, CentralUpdatesError> {
    prepare_snapshots_for_repo_refs_with_policy(
        client,
        auth_token,
        repos,
        cache,
        SnapshotCachePolicy::UseFresh,
    )
    .await
}

#[tracing::instrument(
    skip_all,
    fields(phase = "snapshot_download", repositories = repos.len())
)]
pub(crate) async fn prepare_snapshots_for_repo_refs_with_policy(
    client: &reqwest::Client,
    auth_token: Option<&str>,
    repos: &[GitHubRepoRef],
    cache: &CentralUpdateSnapshotCache,
    cache_policy: SnapshotCachePolicy,
) -> Result<SharedGitHubSnapshots, CentralUpdatesError> {
    prepare_snapshots_for_repo_refs_with_policy_and_progress(
        client,
        auth_token,
        repos,
        cache,
        cache_policy,
        None,
    )
    .await
}

/// One repository whose snapshot could not be acquired, kept alongside the
/// snapshots that did succeed.
pub(crate) struct SnapshotRepositoryFailure {
    pub(crate) repo: GitHubRepoRef,
    pub(crate) error: CentralUpdatesError,
}

/// Per-repository incremental acquisition inputs computed by Update Center.
#[derive(Debug, Clone, Default)]
pub(crate) struct UpdateCenterRepoPlan {
    pub(crate) short_circuit_commit_sha: Option<String>,
    pub(crate) tracked_source_paths: HashSet<String>,
    pub(crate) tracked_skill_ids: HashSet<String>,
    pub(crate) skipped_source_paths: HashSet<String>,
    pub(crate) include_sync_buckets: bool,
}

/// Result of acquiring one repository in Update Center mode.
pub(crate) enum UpdateCenterRepoAcquireOutcome {
    Snapshot(CentralUpdateRepositorySnapshot),
    ShortCircuited(String),
}

/// Outcome of a snapshot acquisition round: every repository either produced a
/// snapshot, short-circuited on commit SHA, or recorded a failure.
pub(crate) struct SnapshotAcquisition {
    pub(crate) snapshots: SharedGitHubSnapshots,
    pub(crate) short_circuited: HashMap<String, String>,
    pub(crate) failures: Vec<SnapshotRepositoryFailure>,
    pub(crate) retry_attempted: usize,
    pub(crate) retry_recovered: usize,
}

/// Fail-fast wrapper kept for callers that treat any repository failure as a
/// failure of the whole batch. Returns the first failure in acquisition order,
/// matching the previous `join_all` + `?` behaviour exactly.
pub(crate) async fn prepare_snapshots_for_repo_refs_with_policy_and_progress(
    client: &reqwest::Client,
    auth_token: Option<&str>,
    repos: &[GitHubRepoRef],
    cache: &CentralUpdateSnapshotCache,
    cache_policy: SnapshotCachePolicy,
    progress: Option<SnapshotProgressReporter>,
) -> Result<SharedGitHubSnapshots, CentralUpdatesError> {
    let acquisition = prepare_snapshots_for_repo_refs_collecting_failures(
        client,
        auth_token,
        repos,
        cache,
        cache_policy,
        progress,
    )
    .await?;
    match acquisition.failures.into_iter().next() {
        Some(failure) => Err(failure.error),
        None => Ok(acquisition.snapshots),
    }
}

/// Acquire every repository snapshot, keeping partial results.
///
/// One unreachable or rejected repository must not discard the snapshots that
/// other repositories already produced: the update check spans every syncable
/// GitHub repository, so aborting on the first failure leaves the whole run
/// with no persisted inventory.
pub(crate) async fn prepare_snapshots_for_repo_refs_collecting_failures(
    client: &reqwest::Client,
    auth_token: Option<&str>,
    repos: &[GitHubRepoRef],
    cache: &CentralUpdateSnapshotCache,
    cache_policy: SnapshotCachePolicy,
    progress: Option<SnapshotProgressReporter>,
) -> Result<SnapshotAcquisition, CentralUpdatesError> {
    let client = client.clone();
    let auth = auth_token.map(str::to_string);
    prepare_snapshots_for_repo_refs_collecting_failures_with_downloader(
        repos,
        cache,
        cache_policy,
        progress,
        SNAPSHOT_DOWNLOAD_CONCURRENCY,
        move |repo| {
            let client = client.clone();
            let auth = auth.clone();
            async move { download_full_repository_snapshot(&client, &repo, auth.as_deref()).await }
        },
    )
    .await
}

/// Acquire Update Center repository snapshots with commit-SHA short-circuiting
/// and bounded TreeRaw incremental downloads, seamlessly falling back to the
/// streaming tarball when needed.
pub(crate) async fn prepare_update_center_snapshots_collecting_failures(
    client: &reqwest::Client,
    auth_token: Option<&str>,
    repos: &[GitHubRepoRef],
    plans: &HashMap<String, UpdateCenterRepoPlan>,
    cache: &CentralUpdateSnapshotCache,
    cache_policy: SnapshotCachePolicy,
    progress: Option<SnapshotProgressReporter>,
) -> Result<SnapshotAcquisition, CentralUpdatesError> {
    let client = client.clone();
    let auth = auth_token.map(str::to_string);
    prepare_update_center_snapshots_collecting_failures_with_acquirer(
        repos,
        Some(plans),
        cache,
        cache_policy,
        progress,
        SNAPSHOT_DOWNLOAD_CONCURRENCY,
        move |repo, plan| {
            let client = client.clone();
            let auth = auth.clone();
            async move {
                let resolved_commit_sha =
                    github_import::resolve_commit_sha(&client, &repo, auth.as_deref()).await?;
                if plan.short_circuit_commit_sha.as_deref() == Some(resolved_commit_sha.as_str()) {
                    return Ok(UpdateCenterRepoAcquireOutcome::ShortCircuited(
                        resolved_commit_sha,
                    ));
                }
                let pinned_repo = github_import::pinned_repo_ref(&repo, &resolved_commit_sha);
                let tree_scope = github_import::UpdateCenterTreeScope {
                    tracked_source_paths: &plan.tracked_source_paths,
                    tracked_skill_ids: &plan.tracked_skill_ids,
                    skipped_source_paths: &plan.skipped_source_paths,
                    include_sync_buckets: plan.include_sync_buckets,
                };
                match github_import::try_acquire_update_center_tree_snapshot(
                    &client,
                    &pinned_repo,
                    &repo,
                    auth.as_deref(),
                    &tree_scope,
                )
                .await?
                {
                    github_import::UpdateCenterTreeOutcome::Ready(tree) => {
                        let snapshot_digest =
                            github_import::repository_snapshot_digest_from_local(&tree.snapshot);
                        Ok(UpdateCenterRepoAcquireOutcome::Snapshot(
                            CentralUpdateRepositorySnapshot::new_partial(
                                resolved_commit_sha,
                                snapshot_digest,
                                tree.snapshot,
                                tree.complete_source_paths,
                            ),
                        ))
                    }
                    github_import::UpdateCenterTreeOutcome::Fallback(reason) => {
                        tracing::debug!(
                            fallback_reason = ?reason,
                            "Update Center falling back from TreeRaw to streaming tarball"
                        );
                        let snapshot = github_import::download_repo_snapshot(
                            &client,
                            &pinned_repo,
                            auth.as_deref(),
                        )
                        .await?;
                        let snapshot_digest =
                            github_import::repository_snapshot_digest_from_local(&snapshot);
                        Ok(UpdateCenterRepoAcquireOutcome::Snapshot(
                            CentralUpdateRepositorySnapshot::new(
                                resolved_commit_sha,
                                snapshot_digest,
                                snapshot,
                            ),
                        ))
                    }
                }
            }
        },
    )
    .await
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn prepare_update_center_snapshots_collecting_failures_with_test_endpoint(
    client: &reqwest::Client,
    auth_token: Option<&str>,
    repos: &[GitHubRepoRef],
    plans: &HashMap<String, UpdateCenterRepoPlan>,
    cache: &CentralUpdateSnapshotCache,
    cache_policy: SnapshotCachePolicy,
    progress: Option<SnapshotProgressReporter>,
    test_base_url: String,
) -> Result<SnapshotAcquisition, CentralUpdatesError> {
    let client = client.clone();
    let auth = auth_token.map(str::to_string);
    prepare_update_center_snapshots_collecting_failures_with_acquirer(
        repos,
        Some(plans),
        cache,
        cache_policy,
        progress,
        SNAPSHOT_DOWNLOAD_CONCURRENCY,
        move |repo, plan| {
            let client = client.clone();
            let auth = auth.clone();
            let base_url = test_base_url.clone();
            async move {
                let resolved_commit_sha = github_import::resolve_commit_sha_with_test_endpoint(
                    &client,
                    &repo,
                    auth.as_deref(),
                    base_url.clone(),
                )
                .await?;
                if plan.short_circuit_commit_sha.as_deref() == Some(resolved_commit_sha.as_str()) {
                    return Ok(UpdateCenterRepoAcquireOutcome::ShortCircuited(
                        resolved_commit_sha,
                    ));
                }
                let pinned_repo = github_import::pinned_repo_ref(&repo, &resolved_commit_sha);
                let tree_scope = github_import::UpdateCenterTreeScope {
                    tracked_source_paths: &plan.tracked_source_paths,
                    tracked_skill_ids: &plan.tracked_skill_ids,
                    skipped_source_paths: &plan.skipped_source_paths,
                    include_sync_buckets: plan.include_sync_buckets,
                };
                match github_import::try_acquire_update_center_tree_snapshot_with_test_endpoint(
                    &client,
                    &pinned_repo,
                    &repo,
                    auth.as_deref(),
                    &tree_scope,
                    base_url.clone(),
                )
                .await?
                {
                    github_import::UpdateCenterTreeOutcome::Ready(tree) => {
                        let snapshot_digest =
                            github_import::repository_snapshot_digest_from_local(&tree.snapshot);
                        Ok(UpdateCenterRepoAcquireOutcome::Snapshot(
                            CentralUpdateRepositorySnapshot::new_partial(
                                resolved_commit_sha,
                                snapshot_digest,
                                tree.snapshot,
                                tree.complete_source_paths,
                            ),
                        ))
                    }
                    github_import::UpdateCenterTreeOutcome::Fallback(reason) => {
                        tracing::debug!(
                            fallback_reason = ?reason,
                            "Update Center (test endpoint) falling back from TreeRaw to tarball"
                        );
                        let snapshot = github_import::download_repo_snapshot_with_test_endpoint(
                            &client,
                            &pinned_repo,
                            auth.as_deref(),
                            base_url.clone(),
                            &base_url,
                        )
                        .await?;
                        let snapshot_digest =
                            github_import::repository_snapshot_digest_from_local(&snapshot);
                        Ok(UpdateCenterRepoAcquireOutcome::Snapshot(
                            CentralUpdateRepositorySnapshot::new(
                                resolved_commit_sha,
                                snapshot_digest,
                                snapshot,
                            ),
                        ))
                    }
                }
            }
        },
    )
    .await
}

async fn prepare_snapshots_for_repo_refs_collecting_failures_with_downloader<D, F>(
    repos: &[GitHubRepoRef],
    cache: &CentralUpdateSnapshotCache,
    cache_policy: SnapshotCachePolicy,
    progress: Option<SnapshotProgressReporter>,
    initial_concurrency: usize,
    downloader: D,
) -> Result<SnapshotAcquisition, CentralUpdatesError>
where
    D: Fn(GitHubRepoRef) -> F + Clone,
    F: Future<Output = Result<CentralUpdateRepositorySnapshot, GithubImportError>>,
{
    prepare_update_center_snapshots_collecting_failures_with_acquirer(
        repos,
        None,
        cache,
        cache_policy,
        progress,
        initial_concurrency,
        move |repo, _plan| {
            let fut = downloader(repo);
            async move { fut.await.map(UpdateCenterRepoAcquireOutcome::Snapshot) }
        },
    )
    .await
}

fn cached_snapshot_satisfies_plan(
    snapshot: &CentralUpdateRepositorySnapshot,
    plan: Option<&UpdateCenterRepoPlan>,
) -> bool {
    if snapshot.complete_repository {
        return true;
    }
    let Some(plan) = plan else {
        return false;
    };
    if plan.include_sync_buckets || plan.tracked_source_paths.is_empty() {
        return false;
    }
    plan.tracked_source_paths
        .iter()
        .all(|source_path| snapshot.complete_source_paths.contains(source_path))
}

struct SnapshotSettlement<'a> {
    cache: &'a CentralUpdateSnapshotCache,
    snapshots: SharedGitHubSnapshots,
    short_circuited: HashMap<String, String>,
    progress: &'a Option<SnapshotProgressReporter>,
    completed: Arc<AtomicUsize>,
    total: usize,
}

impl<'a> SnapshotSettlement<'a> {
    fn settle_success(
        &mut self,
        repo: &GitHubRepoRef,
        outcome: UpdateCenterRepoAcquireOutcome,
    ) -> Result<(), CentralUpdatesError> {
        let key = repo_cache_key(repo);
        match outcome {
            UpdateCenterRepoAcquireOutcome::Snapshot(snapshot) => {
                let snapshot = Arc::new(snapshot);
                let _ = self.cache.insert(key.clone(), Arc::clone(&snapshot))?;
                self.snapshots.insert(key, snapshot);
            }
            UpdateCenterRepoAcquireOutcome::ShortCircuited(commit_sha) => {
                self.short_circuited.insert(key, commit_sha);
            }
        }
        report_repository_settled(
            self.progress,
            &self.completed,
            self.total,
            repo,
            SnapshotProgressStatus::RepositoryCompleted,
        );
        Ok(())
    }

    fn settle_failure(
        &self,
        repo: GitHubRepoRef,
        error: CentralUpdatesError,
    ) -> SnapshotRepositoryFailure {
        report_repository_settled(
            self.progress,
            &self.completed,
            self.total,
            &repo,
            SnapshotProgressStatus::RepositoryFailed,
        );
        SnapshotRepositoryFailure { repo, error }
    }
}

async fn prepare_update_center_snapshots_collecting_failures_with_acquirer<A, F>(
    repos: &[GitHubRepoRef],
    plans: Option<&HashMap<String, UpdateCenterRepoPlan>>,
    cache: &CentralUpdateSnapshotCache,
    cache_policy: SnapshotCachePolicy,
    progress: Option<SnapshotProgressReporter>,
    initial_concurrency: usize,
    acquirer: A,
) -> Result<SnapshotAcquisition, CentralUpdatesError>
where
    A: Fn(GitHubRepoRef, UpdateCenterRepoPlan) -> F + Clone,
    F: Future<Output = Result<UpdateCenterRepoAcquireOutcome, GithubImportError>>,
{
    let mut seen = HashSet::new();
    let mut ordered_repos = Vec::new();
    for repo in repos {
        let key = repo_cache_key(repo);
        if seen.insert(key) {
            ordered_repos.push(repo.clone());
        }
    }
    let total = ordered_repos.len();
    let completed = Arc::new(AtomicUsize::new(0));
    report_progress(
        &progress,
        SnapshotProgressEvent {
            status: SnapshotProgressStatus::Started,
            total,
            completed: 0,
            repository_key: None,
            repository_name: None,
        },
    );

    let mut settlement = SnapshotSettlement {
        cache,
        snapshots: HashMap::new(),
        short_circuited: HashMap::new(),
        progress: &progress,
        completed: Arc::clone(&completed),
        total,
    };
    let mut missing = Vec::new();
    for repo in ordered_repos {
        let key = repo_cache_key(&repo);
        let plan = plans.and_then(|map| map.get(&key));
        #[cfg(feature = "test-support")]
        if let Some(snapshot) = cache.fixture_upstream(&key) {
            settlement.snapshots.insert(key, snapshot);
            report_repository_settled(
                &progress,
                &completed,
                total,
                &repo,
                SnapshotProgressStatus::RepositoryCompleted,
            );
            continue;
        }
        if cache_policy == SnapshotCachePolicy::UseFresh {
            if let Some(snapshot) = cache
                .get_fresh(&key)
                .filter(|cached| cached_snapshot_satisfies_plan(cached, plan))
            {
                settlement.snapshots.insert(key, snapshot);
                report_repository_settled(
                    &progress,
                    &completed,
                    total,
                    &repo,
                    SnapshotProgressStatus::RepositoryCompleted,
                );
            } else {
                missing.push((repo, plan.cloned().unwrap_or_default()));
            }
        } else {
            missing.push((repo, plan.cloned().unwrap_or_default()));
        }
    }

    let semaphore = Arc::new(Semaphore::new(initial_concurrency.max(1)));
    let mut downloads: FuturesUnordered<_> = missing
        .into_iter()
        .enumerate()
        .map(|(position, (repo, plan))| {
            let semaphore = Arc::clone(&semaphore);
            let acquirer = acquirer.clone();
            let progress = progress.clone();
            let completed = Arc::clone(&completed);
            async move {
                let _permit = match semaphore.acquire_owned().await {
                    Ok(permit) => permit,
                    Err(_) => {
                        let error = CentralUpdatesError::SnapshotDownloaderClosed;
                        return (position, Err((repo, plan, error, false)));
                    }
                };
                report_repository(
                    &progress,
                    SnapshotProgressStatus::RepositoryStarted,
                    total,
                    completed.load(Ordering::SeqCst),
                    &repo,
                );
                let result = match acquirer(repo.clone(), plan.clone()).await {
                    Ok(outcome) => Ok((repo, outcome)),
                    Err(error) => {
                        let retryable = error.is_snapshot_retryable();
                        Err((repo, plan, error.into(), retryable))
                    }
                };
                (position, result)
            }
        })
        .collect();

    // Report each repository as it settles. A failure that will be retried is
    // not final yet.
    let mut final_failures = Vec::new();
    let mut retryable_failures = Vec::new();
    while let Some((position, result)) = downloads.next().await {
        match result {
            Ok((repo, outcome)) => settlement.settle_success(&repo, outcome)?,
            Err((repo, plan, _error, true)) => retryable_failures.push((position, repo, plan)),
            Err((repo, _plan, error, false)) => {
                final_failures.push((position, settlement.settle_failure(repo, error)))
            }
        }
    }
    // Fail-fast callers return the first failure, and retries run one by one in
    // this order, so neither may depend on which download finished first.
    final_failures.sort_by_key(|(position, _)| *position);
    retryable_failures.sort_by_key(|(position, ..)| *position);
    let mut failures: Vec<_> = final_failures.into_iter().map(|(_, f)| f).collect();

    let retry_attempted = retryable_failures.len();
    let mut retry_recovered = 0;
    for (_, repo, plan) in retryable_failures {
        match acquirer(repo.clone(), plan).await {
            Ok(outcome) => {
                settlement.settle_success(&repo, outcome)?;
                retry_recovered += 1;
            }
            Err(error) => failures.push(settlement.settle_failure(repo, error.into())),
        }
    }

    Ok(SnapshotAcquisition {
        snapshots: settlement.snapshots,
        short_circuited: settlement.short_circuited,
        failures,
        retry_attempted,
        retry_recovered,
    })
}

fn report_repository_settled(
    progress: &Option<SnapshotProgressReporter>,
    completed: &AtomicUsize,
    total: usize,
    repo: &GitHubRepoRef,
    status: SnapshotProgressStatus,
) {
    let completed = completed.fetch_add(1, Ordering::SeqCst) + 1;
    report_repository(progress, status, total, completed, repo);
}

fn report_repository(
    progress: &Option<SnapshotProgressReporter>,
    status: SnapshotProgressStatus,
    total: usize,
    completed: usize,
    repo: &GitHubRepoRef,
) {
    report_progress(
        progress,
        SnapshotProgressEvent {
            status,
            total,
            completed,
            repository_key: Some(repo_cache_key(repo)),
            repository_name: Some(format!("{}/{}", repo.owner, repo.repo)),
        },
    );
}

fn report_progress(progress: &Option<SnapshotProgressReporter>, event: SnapshotProgressEvent) {
    if let Some(progress) = progress {
        progress(event);
    }
}

#[cfg(test)]
mod settle_tests;
#[cfg(test)]
mod tests;
