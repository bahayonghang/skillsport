//! Selected-subtree TreeRaw acquisition for local GitHub imports.

use futures_util::{stream, StreamExt};
use std::collections::BTreeMap;

use crate::services::resource_budget::ResourceBudget;

use super::*;

const TREE_RAW_DOWNLOAD_CONCURRENCY: usize = 8;
const TREE_RAW_MAX_REQUESTS: usize = 64;
const TREE_RAW_MAX_SELECTED_BYTES: u64 = 8 * 1024 * 1024;

pub(super) struct TreeSelectionPlan {
    pub(super) mode: tree_manifest::AcquisitionMode,
    pub(super) fallback_reason: Option<tree_manifest::FallbackReason>,
    pub(super) files: Vec<tree_manifest::RepositoryFileMeta>,
    pub(super) selected_bytes: u64,
}

pub(super) enum TreeImportOutcome {
    Ready {
        snapshot: GitHubRepoSnapshot,
        inspected: InspectedGitHubRepoSkills,
    },
    Fallback(tree_manifest::FallbackReason),
}

pub(crate) enum UpdateCenterTreeOutcome {
    Ready(GitHubRepoSnapshot),
    Fallback(tree_manifest::FallbackReason),
}

enum UpdateCenterTreePlan {
    Plan(TreeSelectionPlan),
    Fallback(tree_manifest::FallbackReason),
}

/// Which repository subtrees the caller needs retained.
///
/// `AllCandidates` is used by preview, which must retain every byte it shows so
/// the confirmed import never re-resolves the branch. `Selected` is used by the
/// non-preview import paths, which only need the chosen subtrees.
pub(super) enum TreeSelectionScope<'a> {
    AllCandidates,
    Selected(&'a [GitHubSkillImportSelection]),
}

/// Acquire the selected repository subtrees through the recursive Git tree API.
///
/// `pinned_repo` supplies the acquisition ref (a resolved commit for preview);
/// `display_repo` supplies the user-facing branch used for candidate
/// `downloadUrl` values so pinned acquisition never leaks into display data.
pub(super) async fn try_prepare_tree_import(
    client: &reqwest::Client,
    pinned_repo: &GitHubRepoRef,
    display_repo: &GitHubRepoRef,
    source_path: Option<&str>,
    scope: TreeSelectionScope<'_>,
    auth: Option<&str>,
    allow_invalid_candidates: bool,
) -> Result<TreeImportOutcome, GithubImportError> {
    let started = Instant::now();
    let manifest = match tree_manifest::try_fetch_tree_manifest(client, pinned_repo, auth).await {
        Ok(manifest) => manifest,
        Err(error) => return tree_import_fallback(error, "tree_manifest", started),
    };
    let inspection = match preview::inspect_tree_candidates_from_manifest(
        client,
        &manifest,
        pinned_repo,
        display_repo,
        source_path,
        auth,
    )
    .await
    {
        Ok(inspection) => inspection,
        Err(error) => return tree_import_fallback(error, "candidate_metadata", started),
    };
    if !allow_invalid_candidates {
        if let Some(invalid) = inspection.inspected.invalid_candidates.first() {
            return Err(GithubImportError::InvalidCandidate(invalid.detail.clone()));
        }
    }
    if inspection.inspected.valid_candidates.is_empty()
        && inspection.inspected.invalid_candidates.is_empty()
    {
        return Err(GithubImportError::NoImportableSkills);
    }

    let planned_selections = match scope {
        TreeSelectionScope::AllCandidates => inspection
            .inspected
            .valid_candidates
            .iter()
            .map(|candidate| GitHubSkillImportSelection {
                source_path: candidate.source_path.clone(),
                resolution: DuplicateResolution::Overwrite,
                renamed_skill_id: None,
            })
            .collect::<Vec<_>>(),
        TreeSelectionScope::Selected(selections) if allow_invalid_candidates => {
            let valid_paths = inspection
                .inspected
                .valid_candidates
                .iter()
                .map(|candidate| candidate.source_path.as_str())
                .collect::<HashSet<_>>();
            selections
                .iter()
                .filter(|selection| valid_paths.contains(selection.source_path.as_str()))
                .cloned()
                .collect::<Vec<_>>()
        }
        TreeSelectionScope::Selected(selections) => selections.to_vec(),
    };

    let plan = match plan_tree_selection(
        &manifest,
        &inspection.inspected.valid_candidates,
        &planned_selections,
    ) {
        Ok(plan) => plan,
        Err(error) => return tree_import_fallback(error, "selection_plan", started),
    };
    if plan.mode == tree_manifest::AcquisitionMode::Archive {
        let reason = plan
            .fallback_reason
            .unwrap_or(tree_manifest::FallbackReason::Threshold);
        tracing::debug!(
            acquisition_mode = "archive",
            fallback_reason = ?reason,
            request_count = plan.files.len(),
            transferred_bytes = plan.selected_bytes,
            elapsed_ms = started.elapsed().as_millis(),
            "GitHub import acquisition selected archive fallback"
        );
        return Ok(TreeImportOutcome::Fallback(reason));
    }

    let snapshot =
        match download_tree_selection(client, pinned_repo, &plan, auth, inspection.fetched_files)
            .await
        {
            Ok(snapshot) => snapshot,
            Err(error) => return tree_import_fallback(error, "raw_download", started),
        };
    tracing::debug!(
        acquisition_mode = "tree_raw",
        request_count = plan.files.len(),
        transferred_bytes = plan.selected_bytes,
        elapsed_ms = started.elapsed().as_millis(),
        "GitHub import acquisition prepared selected repository files"
    );
    Ok(TreeImportOutcome::Ready {
        snapshot,
        inspected: inspection.inspected,
    })
}

fn tree_import_fallback(
    error: GithubImportError,
    stage: &'static str,
    started: Instant,
) -> Result<TreeImportOutcome, GithubImportError> {
    match tree_manifest::fallback_reason_for(&error) {
        Some(reason) => {
            tracing::debug!(
                acquisition_mode = "archive",
                fallback_reason = ?reason,
                fallback_stage = stage,
                elapsed_ms = started.elapsed().as_millis(),
                "GitHub import tree acquisition fell back to archive"
            );
            Ok(TreeImportOutcome::Fallback(reason))
        }
        None => Err(error),
    }
}

pub(super) fn plan_tree_selection(
    manifest: &tree_manifest::RepositoryManifest,
    candidates: &[RemoteSkillCandidate],
    selections: &[GitHubSkillImportSelection],
) -> Result<TreeSelectionPlan, GithubImportError> {
    let mut selected_paths = HashSet::new();
    let mut files_by_path = BTreeMap::new();
    let mut includes_root = false;

    for selection in selections {
        let candidate = candidates
            .iter()
            .find(|candidate| candidate.source_path == selection.source_path)
            .ok_or_else(|| {
                GithubImportError::SelectionUnavailable(selection.source_path.clone())
            })?;
        if !selected_paths.insert(candidate.source_path.clone()) {
            return Err(GithubImportError::DuplicateSelection(
                candidate.source_path.clone(),
            ));
        }
        if selection.resolution == DuplicateResolution::Skip {
            continue;
        }
        includes_root |= candidate.source_path == ".";
        let mut candidate_file_count = 0;
        for file in &manifest.regular_files {
            if repo_file_relative_to_source(&file.repo_path, &candidate.source_path).is_some() {
                files_by_path
                    .entry(file.repo_path.clone())
                    .or_insert_with(|| file.clone());
                candidate_file_count += 1;
            }
        }
        if candidate_file_count == 0 {
            return Err(GithubImportError::RepoPathGone(
                candidate.source_path.clone(),
            ));
        }
    }

    let files = files_by_path.into_values().collect::<Vec<_>>();
    let selected_bytes = files.iter().try_fold(0_u64, |total, file| {
        total
            .checked_add(file.byte_len)
            .ok_or(GithubImportError::TreeManifestSizeOverflow)
    })?;
    ResourceBudget::default_skill()
        .reject_archive_expanded_size(selected_bytes)
        .map_err(GithubImportError::Budget)?;
    let threshold_exceeded = includes_root
        || files.len() > TREE_RAW_MAX_REQUESTS
        || selected_bytes > TREE_RAW_MAX_SELECTED_BYTES;

    Ok(TreeSelectionPlan {
        mode: if threshold_exceeded {
            tree_manifest::AcquisitionMode::Archive
        } else {
            tree_manifest::AcquisitionMode::TreeRaw
        },
        fallback_reason: threshold_exceeded.then_some(tree_manifest::FallbackReason::Threshold),
        files,
        selected_bytes,
    })
}

pub(super) async fn download_tree_selection(
    client: &reqwest::Client,
    repo: &GitHubRepoRef,
    plan: &TreeSelectionPlan,
    auth: Option<&str>,
    fetched_files: HashMap<String, Vec<u8>>,
) -> Result<GitHubRepoSnapshot, GithubImportError> {
    let planned_paths = plan
        .files
        .iter()
        .map(|file| file.repo_path.as_str())
        .collect::<HashSet<_>>();
    let expected_by_path = plan
        .files
        .iter()
        .map(|file| (file.repo_path.as_str(), file.byte_len))
        .collect::<HashMap<_, _>>();
    let mut files = HashMap::new();
    for (path, bytes) in fetched_files {
        if !planned_paths.contains(path.as_str()) {
            continue;
        }
        let expected = expected_by_path[&path.as_str()];
        validate_tree_file_size(&path, expected, bytes.len() as u64)?;
        files.insert(path, bytes);
    }

    let missing = plan
        .files
        .iter()
        .filter(|file| !files.contains_key(&file.repo_path))
        .cloned()
        .collect::<Vec<_>>();
    let auth = auth.map(str::to_string);
    let downloads = stream::iter(missing.into_iter().map(|file| {
        let client = client.clone();
        let repo = repo.clone();
        let auth = auth.clone();
        async move {
            let bytes =
                fetch_raw_repo_file(&client, &repo, &file.repo_path, auth.as_deref()).await?;
            validate_tree_file_size(&file.repo_path, file.byte_len, bytes.len() as u64)?;
            Ok::<_, GithubImportError>((file.repo_path, bytes))
        }
    }))
    .buffer_unordered(TREE_RAW_DOWNLOAD_CONCURRENCY)
    .collect::<Vec<_>>()
    .await;
    for download in downloads {
        let (path, bytes) = download?;
        files.insert(path, bytes);
    }

    let actual_bytes = files.values().try_fold(0_u64, |total, bytes| {
        total
            .checked_add(bytes.len() as u64)
            .ok_or(GithubImportError::TreeManifestSizeOverflow)
    })?;
    if actual_bytes != plan.selected_bytes {
        return Err(GithubImportError::RepoFileSizeMismatch {
            path: "selected repository files".to_string(),
            expected: plan.selected_bytes,
            actual: actual_bytes,
        });
    }
    Ok(GitHubRepoSnapshot { files })
}

fn validate_tree_file_size(
    path: &str,
    expected: u64,
    actual: u64,
) -> Result<(), GithubImportError> {
    if expected != actual {
        return Err(GithubImportError::RepoFileSizeMismatch {
            path: path.to_string(),
            expected,
            actual,
        });
    }
    Ok(())
}

/// Acquire a partial repository snapshot for Update Center checks using the
/// recursive Git tree API and bounded raw blob downloads.
///
/// Only tracked skills (and relocation candidates matching `tracked_skill_ids`)
/// have their full subtrees downloaded. All inspected candidate `SKILL.md` and
/// `.claude-plugin/*` files are merged into the returned snapshot so downstream
/// candidate inspection and relocation keep archive parity.
///
/// In Sync mode (`include_sync_buckets == true`), discovering invalid candidates
/// or any new unskipped remote addition falls back to `Fallback(Threshold)` so
/// the caller acquires the full streaming tarball and persists a full-repository
/// `snapshot_digest` verifiable by both Local and SSH/WSL Apply paths.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn try_acquire_update_center_tree_snapshot(
    client: &reqwest::Client,
    pinned_repo: &GitHubRepoRef,
    display_repo: &GitHubRepoRef,
    auth: Option<&str>,
    tracked_source_paths: &HashSet<String>,
    tracked_skill_ids: &HashSet<String>,
    skipped_source_paths: &HashSet<String>,
    include_sync_buckets: bool,
) -> Result<UpdateCenterTreeOutcome, GithubImportError> {
    let started = Instant::now();
    let manifest = match tree_manifest::try_fetch_tree_manifest(client, pinned_repo, auth).await {
        Ok(manifest) => manifest,
        Err(error) => return update_center_tree_fallback(error, "tree_manifest", started),
    };
    let inspection = match preview::inspect_tree_candidates_from_manifest(
        client,
        &manifest,
        pinned_repo,
        display_repo,
        None,
        auth,
    )
    .await
    {
        Ok(inspection) => inspection,
        Err(error) => return update_center_tree_fallback(error, "candidate_metadata", started),
    };
    let plan = match plan_update_center_tree_acquisition(
        &manifest,
        &inspection.inspected,
        tracked_source_paths,
        tracked_skill_ids,
        skipped_source_paths,
        include_sync_buckets,
        started,
    )? {
        UpdateCenterTreePlan::Plan(plan) => plan,
        UpdateCenterTreePlan::Fallback(reason) => {
            return Ok(UpdateCenterTreeOutcome::Fallback(reason));
        }
    };
    let (selected_fetched, extra_metadata_files) =
        partition_fetched_files(&plan, inspection.fetched_files);
    let mut snapshot =
        match download_tree_selection(client, pinned_repo, &plan, auth, selected_fetched).await {
            Ok(snapshot) => snapshot,
            Err(error) => return update_center_tree_fallback(error, "raw_download", started),
        };
    for (path, bytes) in extra_metadata_files {
        snapshot.files.entry(path).or_insert(bytes);
    }
    tracing::debug!(
        acquisition_mode = "tree_raw",
        request_count = plan.files.len(),
        transferred_bytes = plan.selected_bytes,
        elapsed_ms = started.elapsed().as_millis(),
        "Update Center TreeRaw acquisition prepared tracked repository files"
    );
    Ok(UpdateCenterTreeOutcome::Ready(snapshot))
}

fn plan_update_center_tree_acquisition(
    manifest: &tree_manifest::RepositoryManifest,
    inspected: &InspectedGitHubRepoSkills,
    tracked_source_paths: &HashSet<String>,
    tracked_skill_ids: &HashSet<String>,
    skipped_source_paths: &HashSet<String>,
    include_sync_buckets: bool,
    started: Instant,
) -> Result<UpdateCenterTreePlan, GithubImportError> {
    if include_sync_buckets && !inspected.invalid_candidates.is_empty() {
        tracing::debug!(
            acquisition_mode = "archive",
            fallback_reason = ?tree_manifest::FallbackReason::Threshold,
            elapsed_ms = started.elapsed().as_millis(),
            "Update Center Sync tree acquisition fell back due to invalid candidates"
        );
        return Ok(UpdateCenterTreePlan::Fallback(
            tree_manifest::FallbackReason::Threshold,
        ));
    }

    let mut normalized_candidates = Vec::with_capacity(inspected.valid_candidates.len());
    let mut count_by_skill_id = HashMap::<&str, usize>::new();
    let mut tracked_present_skill_ids = HashSet::<&str>::new();
    for candidate in &inspected.valid_candidates {
        let normalized_path = match normalize_repo_path(&candidate.source_path) {
            Ok(path) => path,
            Err(error) => {
                return match tree_manifest::fallback_reason_for(&error) {
                    Some(reason) => Ok(UpdateCenterTreePlan::Fallback(reason)),
                    None => Err(error),
                };
            }
        };
        *count_by_skill_id
            .entry(candidate.skill_id.as_str())
            .or_default() += 1;
        if tracked_source_paths.contains(&normalized_path) {
            tracked_present_skill_ids.insert(candidate.skill_id.as_str());
        }
        normalized_candidates.push((candidate, normalized_path));
    }

    if include_sync_buckets {
        let has_new_unskipped_addition =
            normalized_candidates
                .iter()
                .any(|(candidate, normalized_path)| {
                    if tracked_source_paths.contains(normalized_path)
                        || skipped_source_paths.contains(normalized_path)
                    {
                        return false;
                    }
                    let is_unique_relocation_target = tracked_skill_ids
                        .contains(&candidate.skill_id)
                        && !tracked_present_skill_ids.contains(candidate.skill_id.as_str())
                        && count_by_skill_id.get(candidate.skill_id.as_str()).copied() == Some(1);
                    !is_unique_relocation_target
                });
        if has_new_unskipped_addition {
            tracing::debug!(
                acquisition_mode = "archive",
                fallback_reason = ?tree_manifest::FallbackReason::Threshold,
                elapsed_ms = started.elapsed().as_millis(),
                "Update Center Sync tree acquisition fell back due to new unskipped remote addition"
            );
            return Ok(UpdateCenterTreePlan::Fallback(
                tree_manifest::FallbackReason::Threshold,
            ));
        }
    }

    let planned_selections = normalized_candidates
        .iter()
        .filter(|(candidate, normalized_path)| {
            tracked_source_paths.contains(normalized_path)
                || tracked_skill_ids.contains(&candidate.skill_id)
        })
        .map(|(candidate, _)| GitHubSkillImportSelection {
            source_path: candidate.source_path.clone(),
            resolution: DuplicateResolution::Overwrite,
            renamed_skill_id: None,
        })
        .collect::<Vec<_>>();

    let plan = match plan_tree_selection(manifest, &inspected.valid_candidates, &planned_selections)
    {
        Ok(plan) => plan,
        Err(error) => {
            return match tree_manifest::fallback_reason_for(&error) {
                Some(reason) => Ok(UpdateCenterTreePlan::Fallback(reason)),
                None => Err(error),
            };
        }
    };
    if plan.mode == tree_manifest::AcquisitionMode::Archive {
        let reason = plan
            .fallback_reason
            .unwrap_or(tree_manifest::FallbackReason::Threshold);
        tracing::debug!(
            acquisition_mode = "archive",
            fallback_reason = ?reason,
            request_count = plan.files.len(),
            transferred_bytes = plan.selected_bytes,
            elapsed_ms = started.elapsed().as_millis(),
            "Update Center TreeRaw acquisition selected archive fallback"
        );
        return Ok(UpdateCenterTreePlan::Fallback(reason));
    }
    Ok(UpdateCenterTreePlan::Plan(plan))
}

fn partition_fetched_files(
    plan: &TreeSelectionPlan,
    fetched_files: HashMap<String, Vec<u8>>,
) -> (HashMap<String, Vec<u8>>, HashMap<String, Vec<u8>>) {
    let planned_paths = plan
        .files
        .iter()
        .map(|file| file.repo_path.as_str())
        .collect::<HashSet<_>>();
    let mut selected = HashMap::new();
    let mut extra = HashMap::new();
    for (path, bytes) in fetched_files {
        if planned_paths.contains(path.as_str()) {
            selected.insert(path, bytes);
        } else {
            extra.insert(path, bytes);
        }
    }
    (selected, extra)
}

fn update_center_tree_fallback(
    error: GithubImportError,
    stage: &'static str,
    started: Instant,
) -> Result<UpdateCenterTreeOutcome, GithubImportError> {
    match tree_manifest::fallback_reason_for(&error) {
        Some(reason) => {
            tracing::debug!(
                acquisition_mode = "archive",
                fallback_reason = ?reason,
                fallback_stage = stage,
                elapsed_ms = started.elapsed().as_millis(),
                "Update Center tree acquisition fell back to archive"
            );
            Ok(UpdateCenterTreeOutcome::Fallback(reason))
        }
        None => Err(error),
    }
}

#[cfg(test)]
pub(crate) async fn resolve_commit_sha_with_test_endpoint(
    client: &reqwest::Client,
    repo: &GitHubRepoRef,
    auth: Option<&str>,
    direct_base_url: String,
) -> Result<String, GithubImportError> {
    let direct_base_url: &'static str = Box::leak(direct_base_url.into_boxed_str());
    let endpoints = [GitHubMirrorEndpoint {
        label: "github",
        api_base: direct_base_url,
        raw_base: direct_base_url,
    }];
    snapshot::resolve_commit_sha_with_test_endpoints(client, repo, &endpoints, auth).await
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn try_acquire_update_center_tree_snapshot_with_test_endpoint(
    client: &reqwest::Client,
    pinned_repo: &GitHubRepoRef,
    display_repo: &GitHubRepoRef,
    auth: Option<&str>,
    tracked_source_paths: &HashSet<String>,
    tracked_skill_ids: &HashSet<String>,
    skipped_source_paths: &HashSet<String>,
    include_sync_buckets: bool,
    direct_base_url: String,
) -> Result<UpdateCenterTreeOutcome, GithubImportError> {
    let started = Instant::now();
    let direct_base_url: &'static str = Box::leak(direct_base_url.into_boxed_str());
    let endpoints = [GitHubMirrorEndpoint {
        label: "github",
        api_base: direct_base_url,
        raw_base: direct_base_url,
    }];

    let manifest = match fetch_tree_manifest_with_test_endpoints(
        client,
        pinned_repo,
        &endpoints,
        auth,
    )
    .await
    {
        Ok(manifest) => manifest,
        Err(error) => return update_center_tree_fallback(error, "tree_manifest", started),
    };
    let inspection = match inspect_tree_candidates_with_test_endpoints(
        client,
        &manifest,
        pinned_repo,
        display_repo,
        &endpoints,
        auth,
    )
    .await
    {
        Ok(inspection) => inspection,
        Err(error) => return update_center_tree_fallback(error, "candidate_metadata", started),
    };
    let plan = match plan_update_center_tree_acquisition(
        &manifest,
        &inspection.inspected,
        tracked_source_paths,
        tracked_skill_ids,
        skipped_source_paths,
        include_sync_buckets,
        started,
    )? {
        UpdateCenterTreePlan::Plan(plan) => plan,
        UpdateCenterTreePlan::Fallback(reason) => {
            return Ok(UpdateCenterTreeOutcome::Fallback(reason));
        }
    };
    let (selected_fetched, extra_metadata_files) =
        partition_fetched_files(&plan, inspection.fetched_files);
    let mut snapshot = match download_tree_selection_with_test_endpoints(
        client,
        pinned_repo,
        &plan,
        &endpoints,
        auth,
        selected_fetched,
    )
    .await
    {
        Ok(snapshot) => snapshot,
        Err(error) => return update_center_tree_fallback(error, "raw_download", started),
    };
    for (path, bytes) in extra_metadata_files {
        snapshot.files.entry(path).or_insert(bytes);
    }
    Ok(UpdateCenterTreeOutcome::Ready(snapshot))
}

#[cfg(test)]
async fn fetch_tree_manifest_with_test_endpoints(
    client: &reqwest::Client,
    repo: &GitHubRepoRef,
    endpoints: &[GitHubMirrorEndpoint],
    auth_token: Option<&str>,
) -> Result<tree_manifest::RepositoryManifest, GithubImportError> {
    let response = send_github_request_with_test_endpoints(
        client,
        GitHubFetchSurface::Api,
        endpoints,
        |endpoint| {
            github_endpoint_url(
                endpoint,
                GitHubFetchSurface::Api,
                &format!(
                    "/repos/{}/{}/git/trees/{}?recursive=1",
                    repo.owner, repo.repo, repo.branch
                ),
            )
        },
        "Failed to fetch GitHub repository tree",
        auth_token,
    )
    .await?;

    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(GithubImportError::RepoNotFound);
    }
    if !response.status().is_success() {
        let status = response.status();
        return Err(
            classify_github_denial_response(response, "fetching the repository tree")
                .await
                .unwrap_or_else(|| GithubImportError::HttpStatus {
                    message: format!("Failed to fetch GitHub repository tree: HTTP {}", status),
                    status: status.as_u16(),
                }),
        );
    }
    tree_manifest::read_tree_response_with_budget(response, repo, ResourceBudget::default_skill())
        .await
}

#[cfg(test)]
async fn fetch_raw_with_test_endpoints(
    client: &reqwest::Client,
    repo: &GitHubRepoRef,
    file_path: &str,
    endpoints: &[GitHubMirrorEndpoint],
    auth_token: Option<&str>,
    budget_kind: RawBytesBudget,
) -> Result<Vec<u8>, GithubImportError> {
    validate_repo_ref(repo)?;
    let file_path = normalize_repo_path(file_path)?;
    let response = send_github_request_with_test_endpoints(
        client,
        GitHubFetchSurface::Raw,
        endpoints,
        |endpoint| raw_file_url(endpoint, repo, &file_path),
        "Failed to download repository file",
        auth_token,
    )
    .await?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(GithubImportError::RepoFileGone(file_path));
    }
    if !response.status().is_success() {
        let status = response.status();
        return Err(GithubImportError::HttpStatus {
            message: format!("Failed to download repository file: HTTP {}", status),
            status: status.as_u16(),
        });
    }
    read_raw_response_with_budget(
        response,
        ResourceBudget::default_skill(),
        budget_kind,
        &file_path,
    )
    .await
}

#[cfg(test)]
async fn inspect_tree_candidates_with_test_endpoints(
    client: &reqwest::Client,
    manifest: &tree_manifest::RepositoryManifest,
    pinned_repo: &GitHubRepoRef,
    display_repo: &GitHubRepoRef,
    endpoints: &[GitHubMirrorEndpoint],
    auth: Option<&str>,
) -> Result<preview::TreeCandidateInspection, GithubImportError> {
    let base_path = effective_source_root(None)?;
    let plugin_json_path = join_repo_path(&base_path, ".claude-plugin/plugin.json")?;
    let marketplace_json_path = join_repo_path(&base_path, ".claude-plugin/marketplace.json")?;
    let plugin_json = if manifest.regular_paths().any(|p| p == plugin_json_path) {
        Some(
            fetch_raw_with_test_endpoints(
                client,
                pinned_repo,
                &plugin_json_path,
                endpoints,
                auth,
                RawBytesBudget::Metadata,
            )
            .await?,
        )
    } else {
        None
    };
    let marketplace_json = if manifest.regular_paths().any(|p| p == marketplace_json_path) {
        Some(
            fetch_raw_with_test_endpoints(
                client,
                pinned_repo,
                &marketplace_json_path,
                endpoints,
                auth,
                RawBytesBudget::Metadata,
            )
            .await?,
        )
    } else {
        None
    };
    let plugin_discovery = plugin_manifest_discovery_from_manifest_bytes(
        &base_path,
        plugin_json.as_deref(),
        marketplace_json.as_deref(),
    );
    let mut fetched_files = HashMap::new();
    if let Some(bytes) = plugin_json {
        fetched_files.insert(plugin_json_path, bytes);
    }
    if let Some(bytes) = marketplace_json {
        fetched_files.insert(marketplace_json_path, bytes);
    }

    let manifests = discover_skill_manifests_from_paths_with_plugin_discovery(
        manifest.regular_paths(),
        None,
        &plugin_discovery,
    )?;
    let direct_endpoint = GITHUB_MIRROR_ENDPOINTS.first().expect("github endpoint");
    let mut valid_candidates = Vec::with_capacity(manifests.len());
    let mut invalid_candidates = Vec::new();
    let mut seen_names = HashSet::new();

    for skill_manifest in manifests {
        let raw = if let Some(bytes) = fetched_files.get(&skill_manifest.skill_md_path) {
            bytes.clone()
        } else {
            let bytes = fetch_raw_with_test_endpoints(
                client,
                pinned_repo,
                &skill_manifest.skill_md_path,
                endpoints,
                auth,
                RawBytesBudget::Metadata,
            )
            .await?;
            fetched_files.insert(skill_manifest.skill_md_path.clone(), bytes.clone());
            bytes
        };
        ResourceBudget::default_skill()
            .reject_file_read_size(&skill_manifest.skill_md_path, raw.len() as u64)
            .map_err(GithubImportError::Budget)?;

        match build_remote_skill_candidate(display_repo, &skill_manifest, raw, direct_endpoint) {
            Ok(candidate) => {
                if is_generic_remote_skill_candidate(&candidate) {
                    continue;
                }
                if seen_names.insert(candidate.skill_name.clone()) {
                    valid_candidates.push(candidate);
                }
            }
            Err(invalid) if skill_manifest.from_manifest_hint => {
                let _ = invalid;
            }
            Err(invalid) => invalid_candidates.push(invalid_candidate_from_manifest(
                &skill_manifest,
                &invalid.detail,
            )),
        }
    }

    Ok(preview::TreeCandidateInspection {
        inspected: InspectedGitHubRepoSkills {
            repo: display_repo.clone(),
            valid_candidates,
            invalid_candidates,
        },
        fetched_files,
    })
}

#[cfg(test)]
async fn download_tree_selection_with_test_endpoints(
    client: &reqwest::Client,
    repo: &GitHubRepoRef,
    plan: &TreeSelectionPlan,
    endpoints: &[GitHubMirrorEndpoint],
    auth: Option<&str>,
    fetched_files: HashMap<String, Vec<u8>>,
) -> Result<GitHubRepoSnapshot, GithubImportError> {
    let planned_paths = plan
        .files
        .iter()
        .map(|file| file.repo_path.as_str())
        .collect::<HashSet<_>>();
    let expected_by_path = plan
        .files
        .iter()
        .map(|file| (file.repo_path.as_str(), file.byte_len))
        .collect::<HashMap<_, _>>();
    let mut files = HashMap::new();
    for (path, bytes) in fetched_files {
        if !planned_paths.contains(path.as_str()) {
            continue;
        }
        let expected = expected_by_path[&path.as_str()];
        validate_tree_file_size(&path, expected, bytes.len() as u64)?;
        files.insert(path, bytes);
    }

    let missing = plan
        .files
        .iter()
        .filter(|file| !files.contains_key(&file.repo_path))
        .cloned()
        .collect::<Vec<_>>();
    for file in missing {
        let bytes = fetch_raw_with_test_endpoints(
            client,
            repo,
            &file.repo_path,
            endpoints,
            auth,
            RawBytesBudget::RepositoryFile,
        )
        .await?;
        validate_tree_file_size(&file.repo_path, file.byte_len, bytes.len() as u64)?;
        files.insert(file.repo_path, bytes);
    }

    let actual_bytes = files.values().try_fold(0_u64, |total, bytes| {
        total
            .checked_add(bytes.len() as u64)
            .ok_or(GithubImportError::TreeManifestSizeOverflow)
    })?;
    if actual_bytes != plan.selected_bytes {
        return Err(GithubImportError::RepoFileSizeMismatch {
            path: "selected repository files".to_string(),
            expected: plan.selected_bytes,
            actual: actual_bytes,
        });
    }
    Ok(GitHubRepoSnapshot { files })
}
