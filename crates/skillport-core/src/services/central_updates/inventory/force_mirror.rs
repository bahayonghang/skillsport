use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::events::EventSink;

use super::writes;
use crate::db::repos::repositories_repo;
use crate::db::repos::skills_repo;
use crate::db::repos::update_inventory_repo;
use crate::db::{self, DbPool};
use crate::services::central_skills::{
    self, BatchDeleteCentralSkillRequest, BatchDeleteCentralSkillResult,
};
use crate::services::central_updates::{
    collect_remote_added_skills, load_remote_skill_content, prepare_skill_updates,
    prepare_snapshots_for_repo_refs_with_policy_and_progress, repo_cache_key, CentralFs,
    CentralUpdateFailurePhase, CentralUpdateSnapshotCache, CentralUpdatesError,
    RemoteSkillLoadError, SnapshotCachePolicy,
};
use crate::services::github_import::{
    self, DuplicateResolution, GitHubSkillImportSelection, ImportedGitHubSkillSummary,
};
use crate::targets::ActiveTarget;

use super::mirror_review::{MirrorMode, MirrorOutcome, MirrorPlan, Tracked};
use super::progress::{
    UpdateCenterJobKind, UpdateCenterJobPhase, UpdateCenterJobStatus, UpdateCenterProgressSink,
    UpdateCenterProgressTracker,
};
use super::reference::WriteRequest;
use super::SkillUpdateApplyFailure;
use super::{
    load_syncable_github_repositories, normalize_ids, repository_import_url,
    ForceRepositoryMirrorRequest, ForceRepositoryMirrorResult, ForceSkillUpdateFailure,
    ForceSkillUpdateSkip,
};

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn force_mirror_central_repositories_impl(
    events: Option<&dyn EventSink>,
    pool: &DbPool,
    active_target: &ActiveTarget,
    fs: &CentralFs,
    auth_token: Option<&str>,
    client: &reqwest::Client,
    snapshots_cache: &CentralUpdateSnapshotCache,
    cache_policy: SnapshotCachePolicy,
    request: ForceRepositoryMirrorRequest,
) -> Result<ForceRepositoryMirrorResult, CentralUpdatesError> {
    let cancel = AtomicBool::new(false);
    force_mirror_central_repositories_with_progress(
        events,
        pool,
        active_target,
        fs,
        "force-mirror",
        &cancel,
        auth_token,
        client,
        snapshots_cache,
        cache_policy,
        request,
        None,
        MirrorMode::Legacy,
    )
    .await?
    .applied()
}

struct PlannedAddition {
    source_path: String,
    skill_id: String,
}

fn stopped_mirror(
    mode: &MirrorMode,
    tracker: &UpdateCenterProgressTracker,
    error: Option<CentralUpdatesError>,
) -> MirrorOutcome {
    let mut result = ForceRepositoryMirrorResult {
        overwritten: vec![],
        imported: vec![],
        deleted: BatchDeleteCentralSkillResult {
            succeeded: vec![],
            failed: vec![],
        },
        skipped: vec![],
        failed_repositories: vec![],
        failed_items: vec![],
        cancelled: error.is_none(),
        remainder: Default::default(),
    };
    if let MirrorMode::Confirm(plan) = mode {
        tracker.set_total(plan.updates().len() + plan.additions().len() + plan.deletions().len());
        if let Some(error) = &error {
            let mut fail = |step: &str, id: &str, repo: Option<&str>, path: Option<&str>| {
                let mut diagnostic = SkillUpdateApplyFailure::source(step, id.to_string());
                diagnostic.error_category = Some(error.snapshot_diagnostic_category().to_string());
                if let Some((code, _)) = error.reviewed_operation_failure() {
                    diagnostic.error_code = Some(code.to_string());
                }
                result.failed_items.push(ForceSkillUpdateFailure::new(
                    diagnostic,
                    repo.map(str::to_owned),
                    path.map(str::to_owned),
                ));
            };
            for (id, tracked) in &plan.tracked {
                fail("mirror", id, Some(&tracked.repository), None);
            }
            for (repo, path, id) in plan.additions() {
                fail("import_addition", id, Some(repo), Some(path));
            }
            for deleted in plan.deletions() {
                fail("delete_missing", &deleted.skill_id, None, None);
            }
        }
    }
    if result.failed_items.is_empty() {
        if let Some(error) = error {
            writes::batch_error(
                &mut result.remainder,
                "mirror",
                CentralUpdateFailurePhase::SourceFetch,
                error,
            );
        }
    }
    tracker.settle(result.summary(), &mut result.remainder);
    MirrorOutcome::Applied(Box::new(result))
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn force_mirror_central_repositories_with_progress(
    events: Option<&dyn EventSink>,
    pool: &DbPool,
    active_target: &ActiveTarget,
    fs: &CentralFs,
    job_id: &str,
    cancel: &AtomicBool,
    auth_token: Option<&str>,
    client: &reqwest::Client,
    snapshots_cache: &CentralUpdateSnapshotCache,
    cache_policy: SnapshotCachePolicy,
    request: ForceRepositoryMirrorRequest,
    progress_sink: Option<UpdateCenterProgressSink>,
    mode: MirrorMode,
) -> Result<MirrorOutcome, CentralUpdatesError> {
    if !request.delete_missing && !request.import_added && !request.overwrite_tracked {
        return Err(CentralUpdatesError::NoMirrorOperation);
    }
    let repository_ids = normalize_ids(request.repository_ids.clone());
    if repository_ids.is_empty() {
        return Err(CentralUpdatesError::NoMirrorRepositorySelection);
    }

    let tracker = UpdateCenterProgressTracker::new(
        job_id,
        UpdateCenterJobKind::ForceMirror,
        2,
        0,
        progress_sink,
    );
    tracker.emit_started();

    let mut overwritten = Vec::new();
    let mut skipped = Vec::new();
    let mut failed_items = Vec::new();
    let mut remote_missing_skill_ids = Vec::new();
    let mut cancelled = false;

    if cancel.load(Ordering::SeqCst) {
        return Ok(stopped_mirror(&mode, &tracker, None));
    }

    let valid_repositories =
        load_syncable_github_repositories(pool, &repository_ids, auth_token).await?;
    let repo_refs = valid_repositories
        .iter()
        .map(|(_, repo)| repo.clone())
        .collect::<Vec<_>>();
    tracker.start_step(UpdateCenterJobPhase::DownloadingSnapshots, None);
    let snapshots = prepare_snapshots_for_repo_refs_with_policy_and_progress(
        client,
        auth_token,
        &repo_refs,
        snapshots_cache,
        cache_policy,
        Some(tracker.snapshot_reporter()),
    )
    .await;
    #[cfg(test)]
    let snapshots =
        if super::super::write_fault::current() == Some(super::super::write_fault::Fault::Fetch) {
            Err(CentralUpdatesError::SnapshotDownloaderClosed)
        } else {
            snapshots
        };
    let snapshots = match snapshots {
        Ok(s) => s,
        Err(error) if matches!(mode, MirrorMode::Preview) => return Err(error),
        Err(error) => return Ok(stopped_mirror(&mode, &tracker, Some(error))),
    };

    if cancel.load(Ordering::SeqCst) {
        return Ok(stopped_mirror(&mode, &tracker, None));
    }

    let mut plan = match &mode {
        MirrorMode::Legacy => None,
        _ => Some(
            MirrorPlan::new(
                pool,
                active_target,
                &valid_repositories,
                &snapshots,
                &request,
            )
            .await?,
        ),
    };
    let mut skill_ids = Vec::new();
    for repository_id in &repository_ids {
        skill_ids.extend(
            repositories_repo::get_central_skill_ids_by_repository(pool, repository_id).await?,
        );
    }
    let skills = if skill_ids.is_empty() {
        Vec::new()
    } else {
        skills_repo::get_central_skills_by_ids(pool, &normalize_ids(skill_ids)).await?
    };
    let prepared = prepare_skill_updates(pool, fs, skills, auth_token, false).await?;
    let mut pending_overwrites = Vec::new();
    let original = WriteRequest::new(fs, UpdateCenterJobKind::ForceMirror, true);
    for (index, prepared_skill) in prepared.into_iter().enumerate() {
        let skill = &prepared_skill.skill;
        match load_remote_skill_content(&prepared_skill, &snapshots) {
            Ok(Some(remote)) if request.overwrite_tracked => {
                if let Some(plan) = &mut plan {
                    plan.tracked.insert(
                        skill.id.clone(),
                        Tracked {
                            uid: skill.uid.clone(),
                            repository: prepared_skill.assignment.repository.id.clone(),
                            path: prepared_skill.assignment.source_path.clone(),
                            directory: prepared_skill.target_dir.clone(),
                            local_hash: prepared_skill.local_hash.clone(),
                        },
                    );
                }
                pending_overwrites.push(writes::Overwrite {
                    index,
                    prepared: prepared_skill,
                    remote,
                });
            }
            Ok(Some(_)) => {}
            Ok(None) => skipped.push(ForceSkillUpdateSkip {
                skill_id: skill.id.clone(),
                reason: "Unsupported source".to_string(),
            }),
            Err(RemoteSkillLoadError::RemoteMissing(_reason)) if request.delete_missing => {
                if let Some(plan) = &mut plan {
                    plan.missing_hashes
                        .insert(skill.id.clone(), prepared_skill.local_hash);
                }
                remote_missing_skill_ids.push(skill.id.clone());
            }
            Err(RemoteSkillLoadError::RemoteMissing(reason)) => {
                skipped.push(ForceSkillUpdateSkip {
                    skill_id: skill.id.clone(),
                    reason,
                });
            }
            Err(RemoteSkillLoadError::Other(_)) => failed_items.push(writes::source_failure(
                &original,
                "mirror",
                index,
                &prepared_skill,
                None,
            )),
        }
    }

    let mut planned_additions_by_repo: BTreeMap<String, Vec<PlannedAddition>> = BTreeMap::new();
    let mut pre_import_failures = Vec::new();
    if request.import_added {
        let mut failed = Vec::new();
        let collection = collect_remote_added_skills(
            pool,
            &repository_ids,
            &valid_repositories,
            &snapshots,
            &mut failed,
        )
        .await?;
        for item in collection
            .remote_added
            .into_iter()
            .chain(collection.skipped_remote_added)
        {
            if let Some(plan) = &mut plan {
                // An apparent addition must not overwrite another Central skill.
                if item.preview.conflict.is_some()
                    || skills_repo::get_skill_by_id(pool, &item.preview.skill_id)
                        .await?
                        .is_some_and(|skill| skill.is_central)
                {
                    return Err(CentralUpdatesError::SnapshotChanged);
                }
                plan.added.insert(
                    (item.repository_id.clone(), item.preview.source_path.clone()),
                    item.preview.skill_id.clone(),
                );
            }
            planned_additions_by_repo
                .entry(item.repository_id)
                .or_default()
                .push(PlannedAddition {
                    source_path: item.preview.source_path,
                    skill_id: item.preview.skill_id,
                });
        }
        pre_import_failures = failed
            .into_iter()
            .map(|failure| super::FailedRepository {
                repository_id: super::types::safe_logical_identifier(failure.repository_id),
                error: super::repository_check_failed_message(),
                error_code: Some(super::REPOSITORY_CHECK_FAILED_CODE.into()),
                diagnostic_category: Some("central_updates.remote_skill_load".into()),
                retry: super::FailedRepositoryRetry::Retryable,
                diagnostics: None,
            })
            .collect();
    }
    let reviewed = if let Some(mut plan) = plan {
        if cancel.load(Ordering::SeqCst) {
            return Ok(stopped_mirror(&mode, &tracker, None));
        }
        if !pre_import_failures.is_empty() || !failed_items.is_empty() {
            return Err(CentralUpdatesError::SnapshotChanged);
        }
        plan.deleted =
            central_skills::review_deletes(pool, active_target, &remote_missing_skill_ids).await?;
        match mode {
            MirrorMode::Preview => {
                tracker.finish(UpdateCenterJobStatus::Completed);
                return Ok(MirrorOutcome::Preview(std::sync::Arc::new(plan)));
            }
            MirrorMode::Confirm(expected) if *expected == plan => Some(expected),
            _ => return Err(CentralUpdatesError::SnapshotChanged),
        }
    } else {
        None
    };
    let planned_import_count: usize = planned_additions_by_repo.values().map(Vec::len).sum();
    let planned_total = pending_overwrites.len()
        + planned_import_count
        + remote_missing_skill_ids.len()
        + skipped.len()
        + failed_items.len()
        + pre_import_failures.len();
    let mut planned_steps = 2usize; // downloading_snapshots + pruning_inventory
    if !pending_overwrites.is_empty() {
        planned_steps += 1;
    }
    if !planned_additions_by_repo.is_empty() {
        planned_steps += 1;
    }
    if !remote_missing_skill_ids.is_empty() {
        planned_steps += 1;
    }
    tracker.set_step_total(planned_steps);
    tracker.set_total(planned_total);
    if !skipped.is_empty() || !failed_items.is_empty() || !pre_import_failures.is_empty() {
        tracker.record_outcome(
            0,
            failed_items.len() + pre_import_failures.len(),
            skipped.len(),
            None,
        );
    }

    let mut written = super::ForceSkillUpdateResult::default();
    if !pending_overwrites.is_empty() {
        tracker.start_step(
            UpdateCenterJobPhase::UpdatingSkills,
            pending_overwrites
                .first()
                .map(|w| w.prepared.skill.id.as_str()),
        );
        writes::overwrite(
            pool,
            fs,
            cancel,
            &original,
            "mirror",
            pending_overwrites,
            true,
            &tracker,
            &mut written,
        )
        .await;
        cancelled |= written.cancelled;
        overwritten = written.overwritten;
        failed_items.extend(written.failed);
        failed_items.sort_by_key(|f| {
            f.diagnostic
                .reference
                .as_ref()
                .map(super::WriteReference::index)
        });
    }
    let mut remainder = written.remainder;

    let (imported, import_cancelled) = if !cancelled && !planned_additions_by_repo.is_empty() {
        tracker.start_step(UpdateCenterJobPhase::ImportAdditions, None);
        force_import_planned_additions(
            events,
            pool,
            active_target,
            auth_token,
            &valid_repositories,
            &snapshots,
            planned_additions_by_repo,
            reviewed.is_some(),
            cancel,
            &tracker,
            &mut remainder,
            &mut failed_items,
        )
        .await
    } else {
        (Vec::new(), false)
    };
    cancelled |= import_cancelled;

    let (deleted, delete_cancelled) =
        if !cancelled && request.delete_missing && !remote_missing_skill_ids.is_empty() {
            if cancel.load(Ordering::SeqCst) {
                (
                    BatchDeleteCentralSkillResult {
                        succeeded: Vec::new(),
                        failed: Vec::new(),
                    },
                    true,
                )
            } else {
                tracker.start_step(
                    UpdateCenterJobPhase::DeleteMissing,
                    remote_missing_skill_ids.first().map(String::as_str),
                );
                force_delete_remote_missing(
                    pool,
                    active_target,
                    &remote_missing_skill_ids,
                    request.remove_copy_installations_for_deleted,
                    reviewed.as_deref(),
                    cancel,
                    &tracker,
                )
                .await
                .unwrap_or_else(|error| {
                    writes::batch_error(
                        &mut remainder,
                        "delete_missing",
                        CentralUpdateFailurePhase::DecisionApply,
                        error,
                    );
                    (
                        BatchDeleteCentralSkillResult {
                            succeeded: Vec::new(),
                            failed: Vec::new(),
                        },
                        cancel.load(Ordering::SeqCst),
                    )
                })
            }
        } else {
            (
                BatchDeleteCentralSkillResult {
                    succeeded: Vec::new(),
                    failed: Vec::new(),
                },
                false,
            )
        };
    cancelled |= delete_cancelled;

    tracker.start_step(UpdateCenterJobPhase::PruningInventory, None);
    let mut affected = overwritten
        .iter()
        .map(|item| item.skill_id.clone())
        .collect::<Vec<_>>();
    affected.extend(imported.iter().map(|item| item.imported_skill_id.clone()));
    affected.extend(deleted.succeeded.iter().map(|item| item.skill_id.clone()));
    if let Err(error) = update_inventory_repo::delete_skill_update_inventory_entries_for_skills(
        pool,
        &normalize_ids(affected),
    )
    .await
    {
        writes::batch_error(
            &mut remainder,
            "mirror",
            CentralUpdateFailurePhase::ResultFinalization,
            error.into(),
        );
    }
    let mut result = ForceRepositoryMirrorResult {
        overwritten,
        imported,
        deleted,
        skipped,
        failed_repositories: pre_import_failures,
        failed_items,
        cancelled,
        remainder,
    };
    tracker.settle(result.summary(), &mut result.remainder);
    Ok(MirrorOutcome::Applied(Box::new(result)))
}

#[allow(clippy::too_many_arguments)]
async fn force_import_planned_additions(
    events: Option<&dyn EventSink>,
    pool: &DbPool,
    active_target: &ActiveTarget,
    auth_token: Option<&str>,
    valid_repositories: &[(db::SkillRepository, github_import::GitHubRepoRef)],
    snapshots: &super::super::snapshots::SharedGitHubSnapshots,
    by_repository: BTreeMap<String, Vec<PlannedAddition>>,
    pinned: bool,
    cancel: &AtomicBool,
    tracker: &UpdateCenterProgressTracker,
    remainder: &mut super::WriteRemainder,
    failures: &mut Vec<ForceSkillUpdateFailure>,
) -> (Vec<ImportedGitHubSkillSummary>, bool) {
    let mut imported = Vec::new();
    for (repository_id, planned) in by_repository {
        if cancel.load(Ordering::SeqCst) {
            return (imported, true);
        }
        let Some((repository, repo)) = valid_repositories
            .iter()
            .find(|(r, _)| r.id == repository_id)
        else {
            remainder.skipped_count += planned.len();
            tracker.record_outcome(0, 0, planned.len(), None);
            continue;
        };
        let repo_label = format!("{}/{}", repo.owner, repo.repo);
        tracker.set_current_item(Some(&repo_label));
        let outcome = async {
            let snapshot = snapshots
                .get(&repo_cache_key(repo))
                .ok_or(CentralUpdatesError::SnapshotChanged)?;
            let selections = planned
                .iter()
                .map(|item| GitHubSkillImportSelection {
                    source_path: item.source_path.clone(),
                    // 已确认的预览使用显式目标，不覆盖后来出现的目录。
                    resolution: if pinned {
                        DuplicateResolution::Rename
                    } else {
                        DuplicateResolution::Overwrite
                    },
                    renamed_skill_id: pinned.then(|| item.skill_id.clone()),
                })
                .collect::<Vec<_>>();
            let result = match active_target {
                ActiveTarget::Local => {
                    let inspected =
                        github_import::inspect_repo_skill_candidates_from_snapshot_at_path(
                            repo, snapshot, None,
                        )?;
                    #[cfg(test)]
                    let (inspected, selections) = if super::super::write_fault::current()
                        == Some(super::super::write_fault::Fault::MirrorImports)
                    {
                        let mut inspected = inspected;
                        let mut selections = selections;
                        inspected
                            .valid_candidates
                            .retain(|c| c.source_path != "skills/rejected");
                        for selection in &mut selections {
                            if selection.source_path == "skills/kept-new" {
                                selection.resolution = DuplicateResolution::Skip;
                            }
                        }
                        (inspected, selections)
                    } else {
                        (inspected, selections)
                    };
                    let central_root = github_import::central_skills_root(pool).await?;
                    std::fs::create_dir_all(&central_root).map_err(|error| {
                        CentralUpdatesError::io("Failed to create central skills directory", error)
                    })?;
                    let partial = github_import::import_github_repo_skills_from_snapshot_partially(
                        pool,
                        repo,
                        snapshot,
                        inspected,
                        selections,
                        &central_root,
                        events,
                    )
                    .await?;
                    let count = partial.failed_skills.len();
                    if count != 0 {
                        // 候选检查、文件收集和写入可能分别失败，按原计划顺序回传。
                        let mut errors = partial
                            .failed_skills
                            .into_iter()
                            .map(|failure| (failure.source_path, failure.error))
                            .collect::<HashMap<_, _>>();
                        for item in &planned {
                            if let Some((path, error)) = errors.remove_entry(&item.source_path) {
                                failures.push(ForceSkillUpdateFailure::new(
                                    SkillUpdateApplyFailure::from_github_import(
                                        item.skill_id.clone(),
                                        error,
                                    ),
                                    Some(repository_id.clone()),
                                    Some(path),
                                ));
                            }
                        }
                    }
                    return Ok::<_, CentralUpdatesError>((
                        partial.imported_skills,
                        count,
                        partial.skipped_skills.len(),
                    ));
                }
                ActiveTarget::Ssh(_) | ActiveTarget::Wsl(_) if pinned => {
                    github_import::import_github_repo_skills_remote_from_pinned_snapshot(
                        pool,
                        active_target,
                        repo,
                        &snapshot.resolved_commit_sha,
                        &snapshot.snapshot_digest,
                        selections,
                        events,
                        auth_token,
                    )
                    .await?
                }
                ActiveTarget::Ssh(_) | ActiveTarget::Wsl(_) => {
                    let url = repository_import_url(repository)
                        .ok_or(CentralUpdatesError::SnapshotChanged)?;
                    github_import::run_remote_import_with_auth(
                        pool,
                        active_target,
                        &url,
                        selections,
                        events,
                        auth_token,
                    )
                    .await?
                }
            };
            let count = usize::from(result.interruption.is_some());
            if let Some(failure) = result.interruption {
                remainder.unstarted += failure.unstarted;
                failures.push(ForceSkillUpdateFailure::new(
                    SkillUpdateApplyFailure::from_github_import(failure.skill_id, failure.error),
                    Some(repository_id.clone()),
                    Some(failure.source_path),
                ));
            }
            Ok((
                result.completed.imported_skills,
                count,
                result.completed.skipped_skills.len(),
            ))
        }
        .await;
        match outcome {
            Ok((items, errors, skips)) => {
                super::additions::prune_imported_additions(pool, &repository_id, &items, remainder)
                    .await;
                tracker.record_outcome(items.len(), errors, skips, Some(&repo_label));
                remainder.skipped_count += skips;
                imported.extend(items);
            }
            Err(error) => {
                let reason = match error {
                    CentralUpdatesError::GithubImport(e) => {
                        SkillUpdateApplyFailure::from_github_import("batch", e)
                    }
                    e => SkillUpdateApplyFailure::from_central_error(
                        "import_addition",
                        "batch",
                        CentralUpdateFailurePhase::Prepare,
                        e,
                    ),
                };
                tracker.record_outcome(0, planned.len(), 0, Some(&repo_label));
                failures.extend(planned.into_iter().map(|item| {
                    ForceSkillUpdateFailure::new(
                        SkillUpdateApplyFailure {
                            identifier: item.skill_id,
                            ..reason.clone()
                        },
                        Some(repository_id.clone()),
                        Some(item.source_path),
                    )
                }));
            }
        }
    }
    (imported, cancel.load(Ordering::SeqCst))
}

async fn force_delete_remote_missing(
    pool: &DbPool,
    active_target: &ActiveTarget,
    skill_ids: &[String],
    remove_copy_installations: bool,
    reviewed: Option<&MirrorPlan>,
    cancel: &AtomicBool,
    tracker: &UpdateCenterProgressTracker,
) -> Result<(BatchDeleteCentralSkillResult, bool), CentralUpdatesError> {
    if skill_ids.is_empty() {
        return Ok((
            BatchDeleteCentralSkillResult {
                succeeded: Vec::new(),
                failed: Vec::new(),
            },
            false,
        ));
    }
    let progress_cb = |skill_id: &str, outcome: Option<bool>| match outcome {
        None => tracker.set_current_item(Some(skill_id)),
        Some(true) => tracker.record_outcome(1, 0, 0, Some(skill_id)),
        Some(false) => tracker.record_outcome(0, 1, 0, Some(skill_id)),
    };
    if let Some(plan) = reviewed {
        return Ok(central_skills::delete_reviewed(
            pool,
            active_target,
            &plan.deleted,
            cancel,
            &progress_cb,
        )
        .await?);
    }
    let preview = central_skills::preview_delete_central_skills_impl(pool, skill_ids).await?;
    let requests = preview
        .previews
        .into_iter()
        .map(|preview| BatchDeleteCentralSkillRequest {
            skill_id: preview.skill_id,
            remove_agent_ids: if remove_copy_installations {
                preview
                    .copy_installations
                    .into_iter()
                    .map(|installation| installation.agent_id)
                    .collect()
            } else {
                Vec::new()
            },
            force: false,
        })
        .collect::<Vec<_>>();

    Ok(
        central_skills::delete_central_skills_for_target_cancellable(
            pool,
            active_target,
            &requests,
            Some(cancel),
            Some(&progress_cb),
        )
        .await?,
    )
}
