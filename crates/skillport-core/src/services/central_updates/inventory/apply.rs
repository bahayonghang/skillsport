use std::sync::atomic::{AtomicBool, Ordering};

use crate::events::EventSink;

use crate::db::repos::pending_additions_repo;
use crate::db::repos::repositories_repo;
use crate::db::DbPool;
use crate::services::github_import;
use crate::targets::ActiveTarget;

use super::super::error::CentralUpdatesError;
use super::super::fs::{normalize_repo_path, CentralFs};
use super::super::snapshots::CentralUpdateSnapshotCache;
use super::super::types::CentralUpdateFailurePhase;
use super::additions;
use super::apply_steps::{
    apply_delete_missing_step_with_progress, apply_keep_missing_step_with_progress,
    apply_remove_platform_duplicates_step_with_progress, apply_skip_addition_step_with_progress,
    apply_unskip_addition_step_with_progress,
};
use super::leftover_cleanup::apply_remove_deleted_platform_copies_step_with_progress;
use super::persistence::prune_applied_inventory_entries;
use super::progress::{
    UpdateCenterJobKind, UpdateCenterJobPhase, UpdateCenterProgressSink,
    UpdateCenterProgressTracker,
};
use super::{normalize_ids, writes};
use super::{
    normalize_optional_id_set, repository_repo_ref, SkillUpdateApplyFailure,
    SkillUpdateApplyResult, SkillUpdateDecisions,
};

/// 内核版本：把面板决策一次性应用（无外部进度回调的兼容入口）。
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn apply_skill_update_decisions_impl(
    events: Option<&dyn EventSink>,
    job_id: &str,
    pool: &DbPool,
    active_target: &ActiveTarget,
    fs: &CentralFs,
    cancel: &AtomicBool,
    auth_token: Option<&str>,
    client: &reqwest::Client,
    snapshots_cache: &CentralUpdateSnapshotCache,
    decisions: SkillUpdateDecisions,
) -> Result<SkillUpdateApplyResult, CentralUpdatesError> {
    apply_skill_update_decisions_with_progress(
        events,
        job_id,
        pool,
        active_target,
        fs,
        cancel,
        auth_token,
        client,
        snapshots_cache,
        decisions,
        None,
    )
    .await
}

fn is_leftover_only_decisions(decisions: &SkillUpdateDecisions) -> bool {
    !decisions.remove_deleted_platform_copies.is_empty()
        && decisions.keep_missing.is_empty()
        && decisions.delete_missing.is_empty()
        && decisions.skip_additions.is_empty()
        && decisions.unskip_additions.is_empty()
        && decisions.import_additions.is_empty()
        && decisions.updates.is_empty()
        && decisions.remove_platform_duplicates.is_empty()
}

fn count_planned_apply_steps(decisions: &SkillUpdateDecisions) -> usize {
    let mut steps = 0usize;
    if !decisions.keep_missing.is_empty() {
        steps += 1;
    }
    if !decisions.delete_missing.is_empty() {
        steps += 1;
    }
    if !decisions.skip_additions.is_empty() {
        steps += 1;
    }
    if !decisions.unskip_additions.is_empty() {
        steps += 1;
    }
    if !decisions.import_additions.is_empty() {
        steps += 1;
    }
    if !decisions.updates.is_empty() {
        steps += 1;
    }
    if !decisions.remove_platform_duplicates.is_empty() {
        steps += 1;
    }
    if !decisions.remove_deleted_platform_copies.is_empty() {
        steps += 1;
    }
    if steps > 0 {
        steps += 1; // pruning_inventory
    }
    steps
}

fn count_planned_apply_items(decisions: &SkillUpdateDecisions) -> usize {
    let import_count: usize = decisions
        .import_additions
        .iter()
        .map(|entry| entry.selections.len())
        .sum();
    let duplicate_count: usize = decisions
        .remove_platform_duplicates
        .iter()
        .map(|entry| entry.paths.len().max(1))
        .sum();
    let leftover_count: usize = decisions
        .remove_deleted_platform_copies
        .iter()
        .map(|entry| entry.paths.len().max(1))
        .sum();
    decisions.keep_missing.len()
        + decisions
            .delete_missing
            .iter()
            .map(|r| &r.skill_id)
            .collect::<std::collections::HashSet<_>>()
            .len()
        + decisions.skip_additions.len()
        + decisions.unskip_additions.len()
        + import_count
        + decisions.updates.len()
        + duplicate_count
        + leftover_count
}

/// 内核版本（带节流进度追踪与步骤间取消）：把面板决策一次性应用。
#[allow(clippy::too_many_arguments)]
pub(crate) async fn apply_skill_update_decisions_with_progress(
    events: Option<&dyn EventSink>,
    job_id: &str,
    pool: &DbPool,
    active_target: &ActiveTarget,
    fs: &CentralFs,
    cancel: &AtomicBool,
    auth_token: Option<&str>,
    client: &reqwest::Client,
    snapshots_cache: &CentralUpdateSnapshotCache,
    decisions: SkillUpdateDecisions,
    progress_sink: Option<UpdateCenterProgressSink>,
) -> Result<SkillUpdateApplyResult, CentralUpdatesError> {
    /*
     * ========================================================================
     * 顺序：keep_missing → delete_missing → skip/unskip → import → updates
     *      → remove_platform_duplicates → remove_deleted_platform_copies
     * ========================================================================
     * 每一步独立 partial success：单项失败不中断其他步骤，只记 failures；
     * 取消标志在步骤边界与批次边界检查，已提交项照常 prune 清单。
     */
    let mut decisions = decisions;
    decisions.updates = normalize_ids(decisions.updates);
    decisions.keep_missing = normalize_ids(decisions.keep_missing);
    let mut seen = std::collections::HashSet::new();
    decisions.remove_platform_duplicates.retain_mut(|r| {
        r.paths
            .retain(|p| seen.insert((r.agent_id.clone(), r.skill_id.clone(), p.clone())));
        !r.paths.is_empty()
    });
    seen.clear();
    decisions.remove_deleted_platform_copies.retain_mut(|r| {
        r.paths
            .retain(|p| seen.insert((r.agent_id.clone(), r.skill_id.clone(), p.clone())));
        !r.paths.is_empty()
    });
    let mut skip = std::collections::HashSet::new();
    decisions
        .skip_additions
        .retain(|a| skip.insert((a.repository_id.clone(), a.source_path.clone())));
    let mut unskip = std::collections::HashSet::new();
    decisions
        .unskip_additions
        .retain(|a| unskip.insert((a.repository_id.clone(), a.source_path.clone())));
    decisions.import_additions =
        additions::group_repository_import_additions(decisions.import_additions);
    for group in &mut decisions.import_additions {
        let mut seen = std::collections::HashSet::new();
        group
            .selections
            .retain(|s| seen.insert(s.source_path.clone()));
    }
    let kind = if is_leftover_only_decisions(&decisions) {
        UpdateCenterJobKind::CleanupLeftovers
    } else {
        UpdateCenterJobKind::Apply
    };
    let step_total = count_planned_apply_steps(&decisions);
    let total_items = count_planned_apply_items(&decisions);
    let tracker =
        UpdateCenterProgressTracker::new(job_id, kind, step_total, total_items, progress_sink);
    tracker.emit_started();

    let mut result = SkillUpdateApplyResult::default();
    let allowed_agent_ids = normalize_optional_id_set(decisions.allowed_agent_ids.as_deref());

    // 步骤1：keep_missing
    if cancel.load(Ordering::SeqCst) {
        result.cancelled = true;
    } else {
        apply_keep_missing_step_with_progress(
            pool,
            &decisions.keep_missing,
            &mut result,
            Some(&tracker),
        )
        .await;
    }

    // 步骤2：delete_missing
    if !result.cancelled
        && (cancel.load(Ordering::SeqCst)
            || apply_delete_missing_step_with_progress(
                pool,
                active_target,
                &decisions.delete_missing,
                &mut result,
                Some(cancel),
                Some(&tracker),
            )
            .await)
    {
        result.cancelled = true;
    }

    // 步骤3：skip/unskip pending_additions
    if !result.cancelled
        && (cancel.load(Ordering::SeqCst)
            || apply_skip_addition_step_with_progress(
                pool,
                decisions.skip_additions,
                &mut result,
                Some(cancel),
                Some(&tracker),
            )
            .await)
    {
        result.cancelled = true;
    }
    if !result.cancelled
        && (cancel.load(Ordering::SeqCst)
            || apply_unskip_addition_step_with_progress(
                pool,
                decisions.unskip_additions,
                &mut result,
                Some(cancel),
                Some(&tracker),
            )
            .await)
    {
        result.cancelled = true;
    }

    /*
     * ========================================================================
     * 步骤4：import additions —— 只使用 Refresh 持久化的固定提交与摘要
     * ========================================================================
     */
    if !result.cancelled && !decisions.import_additions.is_empty() {
        let grouped_additions = decisions.import_additions;
        tracker.start_step(UpdateCenterJobPhase::ImportAdditions, None);
        for addition in grouped_additions {
            if cancel.load(Ordering::SeqCst) {
                result.cancelled = true;
                break;
            }
            let repository_id = addition.repository_id;
            let mut import_selections = Vec::new();
            for selection in addition.selections {
                if cancel.load(Ordering::SeqCst) {
                    result.cancelled = true;
                    break;
                }
                if selection.resolution == github_import::DuplicateResolution::Skip {
                    let saved = async {
                        let source_path = normalize_repo_path(&selection.source_path)?;
                        repositories_repo::upsert_skill_repository_sync_skip(
                            pool,
                            &repository_id,
                            &source_path,
                            &source_path,
                            &source_path,
                        )
                        .await?;
                        pending_additions_repo::delete_pending_addition(
                            pool,
                            &repository_id,
                            &source_path,
                        )
                        .await?;
                        Ok::<_, CentralUpdatesError>(())
                    }
                    .await;
                    if let Err(error) = saved {
                        result
                            .failures
                            .push(SkillUpdateApplyFailure::from_central_error(
                                "skip_addition",
                                repository_id.clone(),
                                CentralUpdateFailurePhase::DecisionApply,
                                error,
                            ));
                        tracker.record_outcome(0, 1, 0, None);
                    } else {
                        result.remainder.skipped_count += 1;
                        tracker.record_outcome(0, 0, 1, None);
                    }
                } else {
                    import_selections.push(selection);
                }
            }
            if result.cancelled {
                break;
            }
            if import_selections.is_empty() {
                continue;
            }
            let selection_count = import_selections.len();
            let fail = |result: &mut SkillUpdateApplyResult,
                        phase: CentralUpdateFailurePhase,
                        error: CentralUpdatesError| {
                let mut failure = match error {
                    CentralUpdatesError::GithubImport(error) => {
                        SkillUpdateApplyFailure::from_github_import(repository_id.clone(), error)
                    }
                    error => SkillUpdateApplyFailure::from_central_error(
                        "import_addition",
                        repository_id.clone(),
                        phase,
                        error,
                    ),
                };
                failure.phase = Some(phase.as_str().to_string());
                result
                    .failures
                    .extend(std::iter::repeat_n(failure, selection_count));
                tracker.record_outcome(0, selection_count, 0, None);
            };
            let repository =
                match additions::load_repository_for_import_addition(pool, &repository_id).await {
                    Ok(Some(repository)) => repository,
                    Ok(None) => {
                        result.remainder.skipped_count += selection_count;
                        tracker.record_outcome(0, 0, selection_count, None);
                        continue;
                    }
                    Err(error) => {
                        fail(&mut result, CentralUpdateFailurePhase::Prepare, error);
                        continue;
                    }
                };
            let Some(repo) = repository_repo_ref(&repository) else {
                fail(
                    &mut result,
                    CentralUpdateFailurePhase::Prepare,
                    CentralUpdatesError::InventoryRefreshRequired,
                );
                continue;
            };
            let repo_label = format!("{}/{}", repo.owner, repo.repo);
            let identity = match additions::load_pending_addition_snapshot_identity(
                pool,
                &repository_id,
                &import_selections,
            )
            .await
            {
                Ok(identity) => identity,
                Err(error) => {
                    fail(&mut result, CentralUpdateFailurePhase::Prepare, error);
                    continue;
                }
            };

            tracker.set_subphase(
                UpdateCenterJobPhase::ImportAdditions,
                Some(&repo_label),
                None,
                None,
            );
            let outcome = additions::apply_pinned_repository_additions(
                events,
                pool,
                active_target,
                auth_token,
                client,
                snapshots_cache,
                &repo,
                &identity,
                import_selections,
            )
            .await;

            match outcome {
                Ok(run) => {
                    let import_result = run.completed;
                    let failed_count = usize::from(run.interruption.is_some());
                    let unstarted = run.interruption.map_or(0, |failure| {
                        result
                            .failures
                            .push(SkillUpdateApplyFailure::from_github_import(
                                failure.skill_id,
                                failure.error,
                            ));
                        failure.unstarted
                    });
                    result.remainder.unstarted += unstarted;
                    let imported_count = import_result.imported_skills.len();
                    let skipped_count = import_result.skipped_skills.len();
                    for imported in import_result.imported_skills {
                        result.imported_skill_ids.push(imported.imported_skill_id);
                        let cleanup = async {
                            let path = normalize_repo_path(&imported.source_path)?;
                            repositories_repo::delete_skill_repository_sync_skip(
                                pool,
                                &repository_id,
                                &path,
                            )
                            .await?;
                            pending_additions_repo::delete_pending_addition(
                                pool,
                                &repository_id,
                                &path,
                            )
                            .await?;
                            Ok::<_, CentralUpdatesError>(())
                        }
                        .await;
                        if let Err(error) = cleanup {
                            writes::batch_error(
                                &mut result.remainder,
                                "import_addition",
                                CentralUpdateFailurePhase::ResultFinalization,
                                error,
                            );
                        }
                    }
                    if imported_count + skipped_count + failed_count + unstarted != selection_count
                    {
                        writes::batch_error(
                            &mut result.remainder,
                            "import_addition",
                            CentralUpdateFailurePhase::ResultFinalization,
                            CentralUpdatesError::InventoryInvariant,
                        );
                    }
                    result.remainder.skipped_count += skipped_count;
                    tracker.record_outcome(
                        imported_count,
                        failed_count,
                        skipped_count,
                        Some(&repo_label),
                    );
                }
                Err(error) => {
                    let phase = if matches!(error, CentralUpdatesError::SnapshotChanged) {
                        CentralUpdateFailurePhase::Fingerprint
                    } else {
                        CentralUpdateFailurePhase::SourceFetch
                    };
                    fail(&mut result, phase, error);
                }
            }
        }
    }

    /*
     * ========================================================================
     * 步骤5：updates —— 复用批处理内核并桥接 Update Center 进度追踪器
     * ========================================================================
     */
    if !result.cancelled && !decisions.updates.is_empty() {
        if cancel.load(Ordering::SeqCst) {
            result.cancelled = true;
        } else {
            tracker.start_step(
                UpdateCenterJobPhase::UpdatingSkills,
                decisions.updates.first().map(String::as_str),
            );
            let written = writes::selected(
                pool,
                fs,
                cancel,
                auth_token,
                client,
                snapshots_cache,
                super::super::SnapshotCachePolicy::UseFresh,
                &decisions.updates,
                false,
                true,
                &tracker,
            )
            .await;
            result.updated_skill_ids = written
                .overwritten
                .into_iter()
                .map(|f| f.skill_id)
                .collect();
            result
                .failures
                .extend(written.failed.into_iter().map(|f| f.diagnostic));
            result.remainder.skipped_count += written.skipped.len();
            result
                .remainder
                .batch_failures
                .extend(written.remainder.batch_failures);
            result.cancelled = written.cancelled;
        }
    }

    // 步骤6：remove_platform_duplicates
    if !result.cancelled
        && (cancel.load(Ordering::SeqCst)
            || apply_remove_platform_duplicates_step_with_progress(
                pool,
                decisions.remove_platform_duplicates,
                &mut result,
                allowed_agent_ids.as_ref(),
                Some(cancel),
                Some(&tracker),
            )
            .await)
    {
        result.cancelled = true;
    }

    // 步骤7：remove_deleted_platform_copies
    if !result.cancelled
        && (cancel.load(Ordering::SeqCst)
            || apply_remove_deleted_platform_copies_step_with_progress(
                pool,
                active_target,
                decisions.remove_deleted_platform_copies,
                &mut result,
                allowed_agent_ids.as_ref(),
                Some(cancel),
                Some(&tracker),
            )
            .await)
    {
        result.cancelled = true;
    }

    // 即便已取消，也对已实际提交的项执行清单裁剪，保持状态一致
    if step_total > 0 {
        tracker.start_step(UpdateCenterJobPhase::PruningInventory, None);
    }
    if let Err(error) = prune_applied_inventory_entries(pool, &result).await {
        writes::batch_error(
            &mut result.remainder,
            "update",
            CentralUpdateFailurePhase::ResultFinalization,
            error,
        );
    }

    tracker.settle(result.summary(), &mut result.remainder);
    Ok(result)
}
