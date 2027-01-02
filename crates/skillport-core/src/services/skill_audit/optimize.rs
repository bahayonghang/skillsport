//! Lock-protected, TOCTOU-verified batch execution coordinator for Skill Audit
//! (TKR-01, TKR-02, TKR-03, TKR-12, TKR-15).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::db::DbPool;
use crate::fs_util::run_blocking_fs_with;
use crate::paths::{path_is_within, paths_equivalent, slot_paths_equivalent};
use crate::services::central_mutation::{
    acquire_central_mutation_guard, acquire_central_mutation_guard_at, CentralMutationError,
    CentralMutationGuard, DEFAULT_CENTRAL_MUTATION_TIMEOUT,
};
use crate::services::installation::directory_link::{
    inspect_link_kind_and_target, is_reparse_or_symlink,
};
use crate::services::skills_cli::{
    classify_local_path_origin, is_mapped_agent_lock_copy, load_cli_lock_ownership,
    skills_cli_lock_path_from_env, CliLockOwnership, LinkOrigin,
};

use super::disk::{
    canonical_mount_key, compute_directory_content_sha256, is_regular_skill_md,
    root_has_symlink_ancestor, CentralIndex,
};
use super::host_config::load_host_overrides;
use super::optimize_actions::{
    exec_archive_and_remove, exec_clean_broken_link, exec_deduplicate_to_symlink,
    exec_repair_broken_link, exec_unlink_central_backed, finalize_deduplicate_to_symlink_slot,
    preflight_deduplicate_central, DedupCentralPreflight,
};
use super::optimize_db::{
    apply_db_sync_actions, centralize_via_ensure_centralized, rollback_centralize_db, DbSyncAction,
};
use super::optimize_types::{
    AuditBatchPlan, AuditBatchPlanItem, AuditBatchResult, AuditExecutionItemResult,
    AuditExecutionStatus, AuditOptimizationAction,
};
use super::roots::build_agent_scan_specs;
use super::types::{
    AuditEnvironmentConfig, AuditLinkType, AuditSourceKind, BrokenLinkKind, SkillAuditError,
};
use super::usage_map::{load_db_audit_context, DbAuditContext};

pub(super) struct LockSnapshot {
    pub(super) central_index: CentralIndex,
    lock_ownership: Option<CliLockOwnership>,
    universal_dir: PathBuf,
    pub(super) central_dir: PathBuf,
    archive_dir: PathBuf,
    known_user_roots: Vec<PathBuf>,
    known_plugin_roots: Vec<PathBuf>,
    known_project_roots: Vec<PathBuf>,
}

pub(super) struct LiveSlotState {
    pub(super) link_type: AuditLinkType,
    pub(super) broken_kind: Option<BrokenLinkKind>,
    pub(super) symlink_target: Option<PathBuf>,
    pub(super) content_sha256: Option<String>,
}

pub(super) fn ok_result(
    item: &AuditBatchPlanItem,
    archive_id: Option<String>,
    message: impl Into<String>,
) -> AuditExecutionItemResult {
    make_result(
        item,
        AuditExecutionStatus::Succeeded,
        archive_id,
        None,
        message,
    )
}

pub(super) fn drift_result(
    item: &AuditBatchPlanItem,
    code: &str,
    message: impl Into<String>,
) -> AuditExecutionItemResult {
    make_result(
        item,
        AuditExecutionStatus::SkippedDrift,
        None,
        Some(code),
        message,
    )
}

pub(super) fn block_result(
    item: &AuditBatchPlanItem,
    code: &str,
    message: impl Into<String>,
) -> AuditExecutionItemResult {
    make_result(
        item,
        AuditExecutionStatus::Blocked,
        None,
        Some(code),
        message,
    )
}

pub(super) fn fail_result(
    item: &AuditBatchPlanItem,
    code: &str,
    message: impl Into<String>,
) -> AuditExecutionItemResult {
    make_result(
        item,
        AuditExecutionStatus::Failed,
        None,
        Some(code),
        message,
    )
}

fn make_result(
    item: &AuditBatchPlanItem,
    status: AuditExecutionStatus,
    archive_id: Option<String>,
    reason_code: Option<&str>,
    message: impl Into<String>,
) -> AuditExecutionItemResult {
    AuditExecutionItemResult {
        mount_key: item.mount_key.clone(),
        path: item.path.clone(),
        slug: item.slug.clone(),
        affected_agents: item.affected_agents.clone(),
        action: item.action,
        status,
        archive_id,
        reason_code: reason_code.map(str::to_string),
        message: message.into(),
    }
}

/// Acquire the shared Central mutation lock (or isolated lock file when `env`
/// targets a non-process `app_data_dir`, such as isolated tests).
pub(crate) async fn acquire_audit_mutation_lock(
    env: &AuditEnvironmentConfig,
    operation: &'static str,
) -> Result<CentralMutationGuard, SkillAuditError> {
    let guard_res = if paths_equivalent(&env.app_data_dir, &crate::paths::app_data_dir()) {
        acquire_central_mutation_guard(operation, DEFAULT_CENTRAL_MUTATION_TIMEOUT).await
    } else {
        let lock_path = env.app_data_dir.join("locks").join("central-mutation.lock");
        acquire_central_mutation_guard_at(lock_path, operation, DEFAULT_CENTRAL_MUTATION_TIMEOUT)
            .await
    };
    guard_res.map_err(|err| match err {
        CentralMutationError::Busy { .. } | CentralMutationError::Timeout { .. } => {
            SkillAuditError::LockBusy
        }
        CentralMutationError::Io { source, .. } => SkillAuditError::Io(source),
        CentralMutationError::TaskJoin { message, .. } => SkillAuditError::TaskJoin(message),
    })
}

#[cfg(test)]
struct TestLinkFaultGuard;

#[cfg(test)]
impl Drop for TestLinkFaultGuard {
    fn drop(&mut self) {
        crate::services::installation::directory_link::set_create_fault_after_dir(false);
    }
}

#[cfg(test)]
fn arm_test_link_fault(inject: bool) -> TestLinkFaultGuard {
    if inject {
        crate::services::installation::directory_link::set_create_fault_after_dir(true);
    }
    TestLinkFaultGuard
}

/// Execute a simulated `AuditBatchPlan` under `CentralMutationLock` with full
/// under-lock ownership re-check and TOCTOU verification (TKR-02, TKR-03,
/// TKR-12, TKR-15).
pub async fn execute_batch_plan(
    pool: Option<&DbPool>,
    env: &AuditEnvironmentConfig,
    plan: &AuditBatchPlan,
) -> Result<AuditBatchResult, SkillAuditError> {
    let _guard = acquire_audit_mutation_lock(env, "skill_audit_optimize").await?;

    let db_ctx = Arc::new(match pool {
        Some(p) => load_db_audit_context(p).await?,
        None => DbAuditContext::default(),
    });

    #[cfg(test)]
    let inject_link_fault = crate::services::installation::directory_link::create_fault_after_dir();

    let env_arc = Arc::new(env.clone());
    let env_for_snap = env_arc.clone();
    let db_for_snap = db_ctx.clone();
    let mut snapshot = run_blocking_fs_with(
        "skill audit lock snapshot",
        move || Ok(build_lock_snapshot(&env_for_snap, &db_for_snap)),
        |_, msg| SkillAuditError::TaskJoin(msg),
    )
    .await?;

    let mut results = Vec::with_capacity(plan.items.len());
    for item in &plan.items {
        if item.action == AuditOptimizationAction::DeduplicateToSymlink {
            if let Some(p) = pool {
                let (res, next_snapshot) = execute_deduplicate_with_db(
                    p,
                    env_arc.clone(),
                    item.clone(),
                    db_ctx.clone(),
                    snapshot,
                    #[cfg(test)]
                    inject_link_fault,
                )
                .await?;
                snapshot = next_snapshot;
                results.push(res);
                continue;
            }
        }

        let env_item = env_arc.clone();
        let db_item = db_ctx.clone();
        let item_clone = item.clone();
        let (res, db_actions, next_snapshot) = run_blocking_fs_with(
            "skill audit execute item",
            move || {
                #[cfg(test)]
                let _fault_guard = arm_test_link_fault(inject_link_fault);
                let mut db_actions = Vec::new();
                let res = execute_single_item(
                    &env_item,
                    &item_clone,
                    &db_item,
                    &mut snapshot,
                    &mut db_actions,
                );
                Ok((res, db_actions, snapshot))
            },
            |_, msg| SkillAuditError::TaskJoin(msg),
        )
        .await?;
        snapshot = next_snapshot;
        if let Some(p) = pool {
            if !db_actions.is_empty() {
                apply_db_sync_actions(p, db_actions).await?;
            }
        }
        results.push(res);
    }

    let count = |st: AuditExecutionStatus| results.iter().filter(|r| r.status == st).count();
    Ok(AuditBatchResult {
        succeeded_count: count(AuditExecutionStatus::Succeeded),
        skipped_drift_count: count(AuditExecutionStatus::SkippedDrift),
        blocked_count: count(AuditExecutionStatus::Blocked),
        failed_count: count(AuditExecutionStatus::Failed),
        items: results,
    })
}

enum DedupStep {
    Done(AuditExecutionItemResult, Vec<DbSyncAction>),
    NeedsCentralize {
        entry_path: PathBuf,
        target_dir: PathBuf,
        live_sha: String,
    },
}

async fn execute_deduplicate_with_db(
    pool: &DbPool,
    env: Arc<AuditEnvironmentConfig>,
    item: AuditBatchPlanItem,
    db_ctx: Arc<DbAuditContext>,
    mut snapshot: LockSnapshot,
    #[cfg(test)] inject_link_fault: bool,
) -> Result<(AuditExecutionItemResult, LockSnapshot), SkillAuditError> {
    let item_for_pre = item.clone();
    let (step, mut snapshot) = run_blocking_fs_with(
        "skill audit dedup preflight",
        move || {
            #[cfg(test)]
            let _fault_guard = arm_test_link_fault(inject_link_fault);
            let entry_path = PathBuf::from(&item_for_pre.path);
            if let Err((code, msg)) =
                verify_server_ownership_guards(&env, &item_for_pre, &entry_path, &db_ctx, &snapshot)
            {
                return Ok((
                    DedupStep::Done(block_result(&item_for_pre, code, msg), Vec::new()),
                    snapshot,
                ));
            }
            let live = match inspect_live_slot_and_check_drift(&item_for_pre, &entry_path) {
                Ok(state) => state,
                Err((status, code, msg)) => {
                    return Ok((
                        DedupStep::Done(
                            make_result(&item_for_pre, status, None, Some(code), msg),
                            Vec::new(),
                        ),
                        snapshot,
                    ));
                }
            };
            match preflight_deduplicate_central(&item_for_pre, &entry_path, &live, &mut snapshot) {
                DedupCentralPreflight::Terminal(res) => {
                    Ok((DedupStep::Done(res, Vec::new()), snapshot))
                }
                DedupCentralPreflight::AlreadyCentral { uid, dir } => {
                    let mut db_actions = Vec::new();
                    let (res, _) = finalize_deduplicate_to_symlink_slot(
                        &item_for_pre,
                        &entry_path,
                        None,
                        uid,
                        dir,
                        false,
                        false,
                        &mut snapshot,
                        &mut db_actions,
                    );
                    Ok((DedupStep::Done(res, db_actions), snapshot))
                }
                DedupCentralPreflight::NeedsCentralize {
                    target_dir,
                    live_sha,
                } => Ok((
                    DedupStep::NeedsCentralize {
                        entry_path,
                        target_dir,
                        live_sha,
                    },
                    snapshot,
                )),
            }
        },
        |_, msg| SkillAuditError::TaskJoin(msg),
    )
    .await?;

    let (entry_path, target_dir, live_sha) = match step {
        DedupStep::Done(res, db_actions) => {
            if !db_actions.is_empty() {
                apply_db_sync_actions(pool, db_actions).await?;
            }
            return Ok((res, snapshot));
        }
        DedupStep::NeedsCentralize {
            entry_path,
            target_dir,
            live_sha,
        } => (entry_path, target_dir, live_sha),
    };

    let (central_uid, rollback) = match centralize_via_ensure_centralized(
        pool,
        &item.slug,
        &item.skill_name,
        &entry_path,
        &target_dir,
    )
    .await
    {
        Ok(pair) => pair,
        Err((code, msg)) => return Ok((fail_result(&item, code, msg), snapshot)),
    };

    let remove_central_on_fault = rollback.can_remove_central_dir_on_link_fault();
    let item_for_fin = item.clone();
    let (res, rolled_back_central, db_actions, next_snapshot) = run_blocking_fs_with(
        "skill audit dedup finalize",
        move || {
            #[cfg(test)]
            let _fault_guard = arm_test_link_fault(inject_link_fault);
            let mut db_actions = Vec::new();
            let (res, rolled_back) = finalize_deduplicate_to_symlink_slot(
                &item_for_fin,
                &entry_path,
                Some(&live_sha),
                central_uid,
                target_dir,
                true,
                remove_central_on_fault,
                &mut snapshot,
                &mut db_actions,
            );
            Ok((res, rolled_back, db_actions, snapshot))
        },
        |_, msg| SkillAuditError::TaskJoin(msg),
    )
    .await?;

    if rolled_back_central {
        rollback_centralize_db(pool, &rollback).await;
    } else if !db_actions.is_empty() {
        apply_db_sync_actions(pool, db_actions).await?;
    }
    Ok((res, next_snapshot))
}

fn load_lock_fail_closed(lock_path: &Path) -> Option<CliLockOwnership> {
    match fs::symlink_metadata(lock_path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Some(CliLockOwnership::default());
        }
        Err(err) => {
            tracing::warn!(%err, "Failed to inspect Skills CLI lock under mutation lock");
            return None;
        }
        Ok(_) => {}
    }
    let raw = match fs::read_to_string(lock_path) {
        Ok(content) => content,
        Err(err) => {
            tracing::warn!(%err, "Failed to read Skills CLI lock under mutation lock");
            return None;
        }
    };
    match serde_json::from_str::<serde_json::Value>(&raw) {
        Ok(val) if val.is_object() => {}
        Ok(_) => {
            tracing::warn!("Skills CLI lock root is not a JSON object under mutation lock");
            return None;
        }
        Err(err) => {
            tracing::warn!(%err, "Failed to parse Skills CLI lock JSON under mutation lock");
            return None;
        }
    }
    match load_cli_lock_ownership(lock_path) {
        Ok(lock) => Some(lock),
        Err(err) => {
            tracing::warn!(%err, "Failed to load Skills CLI lock ownership under mutation lock");
            None
        }
    }
}

fn build_lock_snapshot(env: &AuditEnvironmentConfig, db_ctx: &DbAuditContext) -> LockSnapshot {
    let mut scratch_warnings = Vec::new();
    let host_overrides = load_host_overrides(&env.home_dir, &mut scratch_warnings);
    let lock_path = skills_cli_lock_path_from_env(env.xdg_state_home.as_deref(), &env.home_dir);
    let lock_ownership = load_lock_fail_closed(&lock_path);
    let central_dir = env.central_skills_dir();
    let universal_dir = env.universal_skills_dir();
    let archive_dir = env.archive_skills_dir();
    let central_index = CentralIndex::build(&central_dir, &db_ctx.central_ids_by_norm);
    let specs = build_agent_scan_specs(
        &env.home_dir,
        &db_ctx.agents,
        &host_overrides,
        &mut scratch_warnings,
    );

    let mut known_user_roots = vec![universal_dir.clone()];
    let mut known_plugin_roots = vec![
        env.home_dir.join(".claude").join("plugins"),
        env.home_dir.join(".codex").join("plugins"),
    ];
    for spec in specs {
        if spec.is_project {
            continue;
        }
        for root in spec.roots {
            match root.source_kind {
                AuditSourceKind::User => known_user_roots.push(root.path),
                AuditSourceKind::Plugin => known_plugin_roots.push(root.path),
            }
        }
    }
    let known_project_roots = db_ctx.projects.iter().map(|(_, p)| p.clone()).collect();

    LockSnapshot {
        central_index,
        lock_ownership,
        universal_dir,
        central_dir,
        archive_dir,
        known_user_roots,
        known_plugin_roots,
        known_project_roots,
    }
}

fn verify_server_ownership_guards(
    env: &AuditEnvironmentConfig,
    item: &AuditBatchPlanItem,
    entry_path: &Path,
    db_ctx: &DbAuditContext,
    snapshot: &LockSnapshot,
) -> Result<(), (&'static str, &'static str)> {
    if item.path.trim().is_empty()
        || entry_path.parent().is_none()
        || paths_equivalent(entry_path, &env.home_dir)
        || paths_equivalent(entry_path, &env.app_data_dir)
        || path_is_within(&snapshot.central_dir, entry_path)
        || path_is_within(&snapshot.archive_dir, entry_path)
    {
        return Err((
            "unsafe_path",
            "Refused mutation targeting protected or Central/archive path",
        ));
    }
    if snapshot
        .known_plugin_roots
        .iter()
        .any(|r| path_is_within(r, entry_path))
    {
        return Err((
            "read_only_plugin",
            "Plugin-provided skills cannot be mutated",
        ));
    }
    if snapshot
        .known_project_roots
        .iter()
        .any(|r| path_is_within(r, entry_path))
    {
        return Err((
            "project_readonly",
            "Project skills are read-only in Skill Audit",
        ));
    }
    let parent = entry_path
        .parent()
        .ok_or(("unsafe_path", "Path has no parent"))?;
    if root_has_symlink_ancestor(parent, &env.home_dir) {
        return Err((
            "parent_alias",
            "Entry resides under a parent-directory symlink alias",
        ));
    }
    let in_known_user_root = snapshot
        .known_user_roots
        .iter()
        .any(|r| slot_paths_equivalent(parent, r) || paths_equivalent(parent, r));
    if !in_known_user_root {
        return Err((
            "unknown_ownership",
            "Entry path is outside all known writable agent skill roots",
        ));
    }
    let Some(lock_ownership) = snapshot.lock_ownership.as_ref() else {
        return Err((
            "skills_cli_lock_unreadable",
            "Skills CLI .skill-lock.json is unreadable or corrupt; mutation refused",
        ));
    };
    if classify_local_path_origin(entry_path, &snapshot.universal_dir, lock_ownership)
        == LinkOrigin::SkillsCli
    {
        return Err((
            "skills_cli_managed",
            "Entry is owned by Skills CLI .skill-lock.json",
        ));
    }
    let mut check_agents: BTreeSet<&str> = BTreeSet::new();
    check_agents.insert(item.primary_agent_id.as_str());
    for ag in &item.affected_agents {
        check_agents.insert(ag.as_str());
    }
    if check_agents.into_iter().any(|ag| {
        is_mapped_agent_lock_copy(entry_path, &snapshot.universal_dir, ag, lock_ownership)
    }) {
        return Err((
            "skills_cli_managed",
            "Entry is owned by Skills CLI .skill-lock.json",
        ));
    }
    if db_ctx.has_pending_recovery(&item.slug, item.central_skill_id.as_deref())
        || db_ctx.has_pending_recovery(&item.slug, item.repairable_central_uid.as_deref())
    {
        return Err((
            "pending_recovery",
            "Skill has a pending Central recovery operation",
        ));
    }
    if matches!(
        item.expected_fingerprint.link_type,
        AuditLinkType::UnreadableEntry | AuditLinkType::Alias
    ) {
        return Err(("unreadable_entry", "Entry type cannot be mutated"));
    }
    Ok(())
}

fn inspect_live_slot_and_check_drift(
    item: &AuditBatchPlanItem,
    entry_path: &Path,
) -> Result<LiveSlotState, (AuditExecutionStatus, &'static str, String)> {
    let meta = match fs::symlink_metadata(entry_path) {
        Ok(m) => m,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err((
                AuditExecutionStatus::SkippedDrift,
                "entry_missing",
                "Target mount no longer exists".to_string(),
            ));
        }
        Err(err) => {
            tracing::warn!(mount_key = %item.mount_key, %err, "Entry metadata unreadable under lock");
            return Err((
                AuditExecutionStatus::Blocked,
                "unreadable_entry",
                "Entry metadata could not be read under lock".to_string(),
            ));
        }
    };

    if canonical_mount_key(entry_path) != item.mount_key {
        return Err((
            AuditExecutionStatus::SkippedDrift,
            "mount_key_drifted",
            "Canonical mount path drifted since preview".to_string(),
        ));
    }

    let is_link = is_reparse_or_symlink(&meta);
    if !is_link && !meta.is_dir() {
        return Err((
            AuditExecutionStatus::Blocked,
            "unreadable_entry",
            "Entry is neither a directory nor a directory link".to_string(),
        ));
    }

    if is_link {
        let (_, live_target) = inspect_link_kind_and_target(entry_path).map_err(|err| {
            tracing::warn!(mount_key = %item.mount_key, %err, "Unable to inspect link target under lock");
            (
                AuditExecutionStatus::Blocked,
                "unreadable_entry",
                "Unable to inspect link target under lock".to_string(),
            )
        })?;
        let broken_kind = if !live_target.exists() {
            Some(BrokenLinkKind::DanglingTarget)
        } else if !live_target.is_dir() || !is_regular_skill_md(&live_target.join("SKILL.md")) {
            Some(BrokenLinkKind::TargetMissingSkillMd)
        } else {
            None
        };
        let live_type = if broken_kind.is_some() {
            AuditLinkType::BrokenLink
        } else {
            AuditLinkType::Symlink
        };
        if item.expected_fingerprint.link_type != live_type {
            return Err((
                AuditExecutionStatus::SkippedDrift,
                "link_state_drifted",
                "Link validity changed externally since preview (e.g., self-healed)".to_string(),
            ));
        }
        if item.expected_fingerprint.broken_link_kind != broken_kind {
            return Err((
                AuditExecutionStatus::SkippedDrift,
                "broken_link_kind_drifted",
                "Broken link classification changed externally since preview".to_string(),
            ));
        }
        if let Some(expected_target) = item.expected_fingerprint.symlink_target.as_deref() {
            if !paths_equivalent(&live_target, Path::new(expected_target)) {
                return Err((
                    AuditExecutionStatus::SkippedDrift,
                    "symlink_target_drifted",
                    "Symlink target changed externally since preview".to_string(),
                ));
            }
        }
        return Ok(LiveSlotState {
            link_type: live_type,
            broken_kind,
            symlink_target: Some(live_target),
            content_sha256: None,
        });
    }

    if item.expected_fingerprint.link_type != AuditLinkType::Copy {
        return Err((
            AuditExecutionStatus::SkippedDrift,
            "link_type_drifted",
            "Slot changed from link to ordinary directory since preview".to_string(),
        ));
    }
    let Some(expected_sha) = item.expected_fingerprint.content_sha256.as_deref() else {
        return Err((
            AuditExecutionStatus::SkippedDrift,
            "missing_content_fingerprint",
            "Plan item is missing required directory SHA-256 fingerprint".to_string(),
        ));
    };
    let live_sha = compute_directory_content_sha256(entry_path).map_err(|err| {
        tracing::warn!(mount_key = %item.mount_key, %err, "Failed to hash directory under lock");
        (
            AuditExecutionStatus::Failed,
            "hash_read_failed",
            "Failed to compute directory content hash under lock".to_string(),
        )
    })?;
    if live_sha != expected_sha {
        return Err((
            AuditExecutionStatus::SkippedDrift,
            "content_hash_drifted",
            "Directory contents changed externally since preview".to_string(),
        ));
    }

    Ok(LiveSlotState {
        link_type: AuditLinkType::Copy,
        broken_kind: None,
        symlink_target: None,
        content_sha256: Some(live_sha),
    })
}

fn execute_single_item(
    env: &AuditEnvironmentConfig,
    item: &AuditBatchPlanItem,
    db_ctx: &DbAuditContext,
    snapshot: &mut LockSnapshot,
    db_actions: &mut Vec<DbSyncAction>,
) -> AuditExecutionItemResult {
    let entry_path = PathBuf::from(&item.path);
    if let Err((code, msg)) =
        verify_server_ownership_guards(env, item, &entry_path, db_ctx, snapshot)
    {
        return block_result(item, code, msg);
    }
    let live = match inspect_live_slot_and_check_drift(item, &entry_path) {
        Ok(state) => state,
        Err((status, code, msg)) => return make_result(item, status, None, Some(code), msg),
    };
    match item.action {
        AuditOptimizationAction::RepairBrokenLinkToCentral => {
            exec_repair_broken_link(item, &entry_path, &live, snapshot, db_actions)
        }
        AuditOptimizationAction::UnlinkCentralBacked => {
            exec_unlink_central_backed(item, &entry_path, &live, snapshot, db_actions)
        }
        AuditOptimizationAction::ArchiveAndRemove => {
            exec_archive_and_remove(env, item, &entry_path, &live, db_actions)
        }
        AuditOptimizationAction::DeduplicateToSymlink => {
            exec_deduplicate_to_symlink(item, &entry_path, &live, snapshot, db_actions)
        }
        AuditOptimizationAction::CleanBrokenLink => {
            exec_clean_broken_link(item, &entry_path, &live, db_actions)
        }
    }
}
