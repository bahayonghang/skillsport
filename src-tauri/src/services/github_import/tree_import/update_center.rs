use super::super::*;
use super::{
    download_tree_selection, plan_tree_selection, TreeSelectionPlan, UpdateCenterTreeOutcome,
    UpdateCenterTreePlan,
};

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

pub(super) fn plan_update_center_tree_acquisition(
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

pub(super) fn partition_fetched_files(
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

pub(super) fn update_center_tree_fallback(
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
