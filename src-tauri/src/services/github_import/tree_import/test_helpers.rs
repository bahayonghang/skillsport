use crate::services::resource_budget::ResourceBudget;

use super::super::*;
use super::update_center::{
    partition_fetched_files, plan_update_center_tree_acquisition, update_center_tree_fallback,
};
use super::{
    validate_tree_file_size, TreeSelectionPlan, UpdateCenterTreeOutcome, UpdateCenterTreePlan,
};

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
