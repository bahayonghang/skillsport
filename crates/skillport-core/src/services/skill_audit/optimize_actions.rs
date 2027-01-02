//! Five safety-graded mutation action executors run under `CentralMutationLock`
//! after ownership and TOCTOU verification (TKR-01, TKR-12, TKR-15).

use std::fs;
use std::path::{Path, PathBuf};

use crate::paths::paths_equivalent;
use crate::services::installation::directory_link::{
    create_skills_cli_directory_link, inspect_link_kind_and_target, remove_directory_link_slot,
};

use super::archive::{
    copy_tree_preserving_links, create_archive_from_directory, create_archive_from_symlink,
    ArchiveCreateRequest,
};
use super::disk::{compute_directory_content_sha256, is_regular_skill_md};
use super::host_config::normalize_path_key;
use super::optimize::{
    block_result, drift_result, fail_result, ok_result, LiveSlotState, LockSnapshot,
};
use super::optimize_db::DbSyncAction;
use super::optimize_types::{AuditBatchPlanItem, AuditExecutionItemResult};
use super::types::{AuditEnvironmentConfig, AuditLinkType, BrokenLinkKind};

fn unique_sibling_path(parent: &Path, prefix: &str) -> PathBuf {
    parent.join(format!("{prefix}{}", uuid::Uuid::new_v4().simple()))
}

fn push_cleanup(db_actions: &mut Vec<DbSyncAction>, item: &AuditBatchPlanItem, entry_path: &Path) {
    db_actions.push(DbSyncAction::CleanupRemovedMount {
        entry_path: entry_path.to_path_buf(),
        slug: item.slug.clone(),
        central_skill_id: item.central_skill_id.clone(),
        affected_agents: item.affected_agents.clone(),
        observation_row_ids: item.observation_row_ids.clone(),
    });
}

pub(super) fn exec_repair_broken_link(
    item: &AuditBatchPlanItem,
    entry_path: &Path,
    live: &LiveSlotState,
    snapshot: &LockSnapshot,
    db_actions: &mut Vec<DbSyncAction>,
) -> AuditExecutionItemResult {
    if live.link_type != AuditLinkType::BrokenLink
        || !matches!(
            live.broken_kind,
            Some(BrokenLinkKind::DanglingTarget | BrokenLinkKind::TargetMissingSkillMd)
        )
    {
        return drift_result(item, "not_broken_link", "Slot is no longer a broken link");
    }

    let central_entry = item
        .repairable_central_uid
        .as_deref()
        .and_then(|uid| snapshot.central_index.by_uid(uid))
        .or_else(|| snapshot.central_index.unique_match(&item.slug));
    let Some(central) = central_entry else {
        return drift_result(
            item,
            "central_target_missing",
            "Matching Central skill is no longer available",
        );
    };
    if !central.dir.is_dir() || !is_regular_skill_md(&central.dir.join("SKILL.md")) {
        return drift_result(
            item,
            "central_target_invalid",
            "Central target lacks a regular SKILL.md",
        );
    }

    let Some(parent) = entry_path.parent() else {
        return fail_result(item, "missing_parent", "Link has no parent directory");
    };
    let backup = unique_sibling_path(parent, ".skillport-audit-repair-");
    if let Err(err) = fs::rename(entry_path, &backup) {
        tracing::warn!(mount_key = %item.mount_key, %err, "Failed to stage broken link for repair");
        return fail_result(
            item,
            "rename_failed",
            "Failed to stage broken link for repair",
        );
    }

    match create_skills_cli_directory_link(&central.dir, entry_path) {
        Ok(_) => {
            let _ = remove_directory_link_slot(&backup);
            db_actions.push(DbSyncAction::UpdateLinkedInstallation {
                skill_id: central.uid.clone(),
                affected_agents: item.affected_agents.clone(),
                installed_path: entry_path.to_path_buf(),
                target_dir: central.dir.clone(),
            });
            ok_result(
                item,
                None,
                format!("Repaired broken link to Central `{}`", central.uid),
            )
        }
        Err(err) => {
            tracing::warn!(mount_key = %item.mount_key, %err, "Failed to create repaired link");
            let _ = fs::rename(&backup, entry_path);
            fail_result(
                item,
                "link_create_failed_rolled_back",
                "Failed to create repaired link (original slot rolled back)",
            )
        }
    }
}

pub(super) fn exec_unlink_central_backed(
    item: &AuditBatchPlanItem,
    entry_path: &Path,
    live: &LiveSlotState,
    snapshot: &mut LockSnapshot,
    db_actions: &mut Vec<DbSyncAction>,
) -> AuditExecutionItemResult {
    match live.link_type {
        AuditLinkType::Symlink => {
            let Some(target) = live.symlink_target.as_deref() else {
                return drift_result(
                    item,
                    "missing_symlink_target",
                    "Symlink target could not be inspected",
                );
            };
            let resolved = fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
            if !snapshot
                .central_index
                .is_inside_central(&normalize_path_key(&resolved))
            {
                return drift_result(
                    item,
                    "not_central_backed",
                    "Symlink no longer points inside Central store",
                );
            }
            if let Err(err) = remove_directory_link_slot(entry_path) {
                tracing::warn!(mount_key = %item.mount_key, %err, "Failed to remove Central-backed link");
                return fail_result(
                    item,
                    "unlink_failed",
                    "Failed to remove Central-backed link",
                );
            }
        }
        AuditLinkType::Copy => {
            let Some(live_sha) = live.content_sha256.as_deref() else {
                return drift_result(
                    item,
                    "missing_content_hash",
                    "Missing live content hash for physical copy",
                );
            };
            let central_dir = item
                .central_skill_id
                .as_deref()
                .and_then(|uid| snapshot.central_index.by_uid(uid))
                .or_else(|| snapshot.central_index.unique_match(&item.slug))
                .or_else(|| snapshot.central_index.unique_match(&item.skill_name))
                .map(|c| c.dir.clone());
            let Some(central_dir) = central_dir else {
                return drift_result(
                    item,
                    "central_target_missing",
                    "Matching Central skill no longer exists",
                );
            };
            if snapshot.central_index.content_hash(&central_dir).as_deref() != Some(live_sha) {
                return drift_result(
                    item,
                    "central_content_mismatch",
                    "Copy no longer matches Central SHA-256; archive required",
                );
            }
            if let Err(err) = fs::remove_dir_all(entry_path) {
                tracing::warn!(mount_key = %item.mount_key, %err, "Failed to remove Central-identical copy");
                return fail_result(
                    item,
                    "remove_copy_failed",
                    "Failed to remove Central-identical copy",
                );
            }
        }
        _ => {
            return drift_result(
                item,
                "unexpected_link_type",
                "Slot type does not match UnlinkCentralBacked",
            );
        }
    }

    push_cleanup(db_actions, item, entry_path);
    ok_result(
        item,
        None,
        "Unlinked Central-backed mount (Central preserved)",
    )
}

pub(super) fn exec_archive_and_remove(
    env: &AuditEnvironmentConfig,
    item: &AuditBatchPlanItem,
    entry_path: &Path,
    live: &LiveSlotState,
    db_actions: &mut Vec<DbSyncAction>,
) -> AuditExecutionItemResult {
    match live.link_type {
        AuditLinkType::Copy => {
            let Some(live_sha) = live.content_sha256.clone() else {
                return drift_result(
                    item,
                    "missing_content_hash",
                    "Missing live content hash for physical directory",
                );
            };
            let req = ArchiveCreateRequest {
                primary_agent_id: item.primary_agent_id.clone(),
                mount_key: item.mount_key.clone(),
                affected_agents: item.affected_agents.clone(),
                skill_id: item.slug.clone(),
                skill_name: item.skill_name.clone(),
                original_path: entry_path.to_path_buf(),
                original_link_type: AuditLinkType::Copy,
                symlink_target: None,
                reason: item.reason.clone(),
                expected_sha256: live_sha,
                byte_size: item.disk_bytes,
                catalog_tokens: item.catalog_tokens,
                body_tokens: item.body_tokens,
            };
            let record = match create_archive_from_directory(env, &req) {
                Ok(r) => r,
                Err(err) => {
                    tracing::warn!(mount_key = %item.mount_key, %err, "Failed to archive skill directory");
                    return fail_result(
                        item,
                        "archive_create_failed",
                        "Failed to archive skill directory (original untouched)",
                    );
                }
            };
            let Some(parent) = entry_path.parent() else {
                let _ = fs::remove_dir_all(&record.archive_dir);
                return fail_result(item, "missing_parent", "Path has no parent directory");
            };
            let staged_rm = unique_sibling_path(parent, ".skillport-audit-rm-");
            if let Err(err) = fs::rename(entry_path, &staged_rm) {
                tracing::warn!(mount_key = %item.mount_key, %err, "Failed to stage directory for removal");
                let _ = fs::remove_dir_all(&record.archive_dir);
                return fail_result(
                    item,
                    "remove_stage_failed",
                    "Failed to stage original directory for removal",
                );
            }
            if let Err(err) = fs::remove_dir_all(&staged_rm) {
                tracing::warn!(mount_key = %item.mount_key, %err, "Failed to remove staged directory");
                let _ = fs::rename(&staged_rm, entry_path);
                let _ = fs::remove_dir_all(&record.archive_dir);
                return fail_result(
                    item,
                    "remove_failed_rolled_back",
                    "Failed to remove staged directory (original restored)",
                );
            }
            push_cleanup(db_actions, item, entry_path);
            ok_result(
                item,
                Some(record.manifest.archive_id),
                "Archived directory with verified SHA-256 and removed mount",
            )
        }
        AuditLinkType::Symlink => {
            let req = ArchiveCreateRequest {
                primary_agent_id: item.primary_agent_id.clone(),
                mount_key: item.mount_key.clone(),
                affected_agents: item.affected_agents.clone(),
                skill_id: item.slug.clone(),
                skill_name: item.skill_name.clone(),
                original_path: entry_path.to_path_buf(),
                original_link_type: AuditLinkType::Symlink,
                symlink_target: live
                    .symlink_target
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                reason: item.reason.clone(),
                expected_sha256: String::new(),
                byte_size: 0,
                catalog_tokens: item.catalog_tokens,
                body_tokens: item.body_tokens,
            };
            let record = match create_archive_from_symlink(env, &req) {
                Ok(r) => r,
                Err(err) => {
                    tracing::warn!(mount_key = %item.mount_key, %err, "Failed to archive symlink metadata");
                    return fail_result(
                        item,
                        "archive_create_failed",
                        "Failed to archive symlink metadata",
                    );
                }
            };
            if let Err(err) = remove_directory_link_slot(entry_path) {
                tracing::warn!(mount_key = %item.mount_key, %err, "Failed to unlink archived symlink");
                let _ = fs::remove_dir_all(&record.archive_dir);
                return fail_result(item, "unlink_failed", "Failed to unlink archived symlink");
            }
            push_cleanup(db_actions, item, entry_path);
            ok_result(
                item,
                Some(record.manifest.archive_id),
                "Archived symlink metadata and unlinked slot",
            )
        }
        _ => drift_result(
            item,
            "unexpected_link_type",
            "Slot type does not support ArchiveAndRemove",
        ),
    }
}

pub(super) enum DedupCentralPreflight {
    AlreadyCentral {
        uid: String,
        dir: PathBuf,
    },
    NeedsCentralize {
        target_dir: PathBuf,
        live_sha: String,
    },
    Terminal(AuditExecutionItemResult),
}

pub(super) fn preflight_deduplicate_central(
    item: &AuditBatchPlanItem,
    entry_path: &Path,
    live: &LiveSlotState,
    snapshot: &mut LockSnapshot,
) -> DedupCentralPreflight {
    if live.link_type != AuditLinkType::Copy {
        return DedupCentralPreflight::Terminal(drift_result(
            item,
            "not_physical_copy",
            "Slot is no longer a physical copy",
        ));
    }
    let Some(live_sha) = live.content_sha256.as_deref() else {
        return DedupCentralPreflight::Terminal(drift_result(
            item,
            "missing_content_hash",
            "Missing live content hash",
        ));
    };

    let existing_central = item
        .central_skill_id
        .as_deref()
        .and_then(|uid| snapshot.central_index.by_uid(uid))
        .or_else(|| snapshot.central_index.unique_match(&item.slug))
        .or_else(|| snapshot.central_index.unique_match(&item.skill_name))
        .map(|c| (c.uid.clone(), c.dir.clone()));

    if let Some((uid, dir)) = existing_central {
        if snapshot.central_index.content_hash(&dir).as_deref() != Some(live_sha) {
            return DedupCentralPreflight::Terminal(drift_result(
                item,
                "central_content_diverged",
                "Central copy differs from local copy; archive instead of deduplicating",
            ));
        }
        return DedupCentralPreflight::AlreadyCentral { uid, dir };
    }

    if item.is_platform_leftover || !is_regular_skill_md(&entry_path.join("SKILL.md")) {
        return DedupCentralPreflight::Terminal(block_result(
            item,
            "archive_required",
            "Leftover or invalid directory cannot be centralized",
        ));
    }
    let target_dir = snapshot.central_dir.join(&item.slug);
    if fs::symlink_metadata(&target_dir).is_ok() {
        return DedupCentralPreflight::Terminal(drift_result(
            item,
            "central_slot_occupied",
            "Central destination slot already exists",
        ));
    }
    DedupCentralPreflight::NeedsCentralize {
        target_dir,
        live_sha: live_sha.to_string(),
    }
}

/// Swap a verified physical copy slot to a Central-backed directory link with
/// atomic same-parent rename and lossless rollback on fault (`TKR-15`).
///
/// `remove_central_on_fault` controls whether `target_central_dir` is deleted
/// when link creation fails (true for pure-FS copies and newly seeded rows,
/// false when an existing DB row was already monotonically promoted to Central).
#[allow(clippy::too_many_arguments)]
pub(super) fn finalize_deduplicate_to_symlink_slot(
    item: &AuditBatchPlanItem,
    entry_path: &Path,
    expected_sha: Option<&str>,
    central_uid: String,
    target_central_dir: PathBuf,
    created_central_now: bool,
    remove_central_on_fault: bool,
    snapshot: &mut LockSnapshot,
    db_actions: &mut Vec<DbSyncAction>,
) -> (AuditExecutionItemResult, bool) {
    if created_central_now {
        if let Some(live_sha) = expected_sha {
            match compute_directory_content_sha256(&target_central_dir) {
                Ok(copied_sha) if copied_sha == live_sha => {}
                Ok(_) => {
                    if remove_central_on_fault {
                        let _ = fs::remove_dir_all(&target_central_dir);
                    } else {
                        snapshot
                            .central_index
                            .register_central_entry(central_uid, target_central_dir);
                    }
                    return (
                        fail_result(
                            item,
                            "centralize_hash_mismatch",
                            "Centralized copy hash verification failed",
                        ),
                        remove_central_on_fault,
                    );
                }
                Err(err) => {
                    tracing::warn!(mount_key = %item.mount_key, %err, "Failed to hash centralized copy");
                    if remove_central_on_fault {
                        let _ = fs::remove_dir_all(&target_central_dir);
                    } else {
                        snapshot
                            .central_index
                            .register_central_entry(central_uid, target_central_dir);
                    }
                    return (
                        fail_result(
                            item,
                            "centralize_hash_mismatch",
                            "Centralized copy hash verification failed",
                        ),
                        remove_central_on_fault,
                    );
                }
            }
        }
    }

    let Some(parent) = entry_path.parent() else {
        if remove_central_on_fault {
            let _ = fs::remove_dir_all(&target_central_dir);
        } else if created_central_now {
            snapshot
                .central_index
                .register_central_entry(central_uid, target_central_dir);
        }
        return (
            fail_result(item, "missing_parent", "Entry path has no parent directory"),
            remove_central_on_fault,
        );
    };

    // Atomic same-parent temp rename -> create link -> lossless rollback on fault (TKR-15)
    let backup = unique_sibling_path(parent, ".skillport-audit-dedup-");
    if let Err(err) = fs::rename(entry_path, &backup) {
        tracing::warn!(mount_key = %item.mount_key, %err, "Failed to stage copy for symlink conversion");
        if remove_central_on_fault {
            let _ = fs::remove_dir_all(&target_central_dir);
        } else if created_central_now {
            snapshot
                .central_index
                .register_central_entry(central_uid, target_central_dir);
        }
        return (
            fail_result(
                item,
                "rename_failed",
                "Failed to stage copy for symlink conversion",
            ),
            remove_central_on_fault,
        );
    }

    let link_ok = create_skills_cli_directory_link(&target_central_dir, entry_path).and_then(|_| {
        let (_, resolved) = inspect_link_kind_and_target(entry_path)?;
        if paths_equivalent(&resolved, &target_central_dir) {
            Ok(())
        } else {
            let _ = remove_directory_link_slot(entry_path);
            Err(crate::services::installation::InstallationError::ManagedDirectoryLinkTargetMismatch)
        }
    });

    match link_ok {
        Ok(()) => {
            let _ = fs::remove_dir_all(&backup);
            if created_central_now {
                snapshot
                    .central_index
                    .register_central_entry(central_uid.clone(), target_central_dir.clone());
            }
            db_actions.push(DbSyncAction::UpdateLinkedInstallation {
                skill_id: central_uid,
                affected_agents: item.affected_agents.clone(),
                installed_path: entry_path.to_path_buf(),
                target_dir: target_central_dir,
            });
            (
                ok_result(
                    item,
                    None,
                    "Converted physical copy to Central-backed directory link",
                ),
                false,
            )
        }
        Err(err) => {
            tracing::warn!(mount_key = %item.mount_key, %err, "Directory link creation failed; rolling back");
            let _ = fs::rename(&backup, entry_path);
            if remove_central_on_fault {
                let _ = fs::remove_dir_all(&target_central_dir);
            } else if created_central_now {
                snapshot
                    .central_index
                    .register_central_entry(central_uid, target_central_dir);
            }
            (
                fail_result(
                    item,
                    "link_create_failed_rolled_back",
                    "Directory link creation failed; original directory rolled back",
                ),
                remove_central_on_fault,
            )
        }
    }
}

pub(super) fn exec_deduplicate_to_symlink(
    item: &AuditBatchPlanItem,
    entry_path: &Path,
    live: &LiveSlotState,
    snapshot: &mut LockSnapshot,
    db_actions: &mut Vec<DbSyncAction>,
) -> AuditExecutionItemResult {
    match preflight_deduplicate_central(item, entry_path, live, snapshot) {
        DedupCentralPreflight::Terminal(res) => res,
        DedupCentralPreflight::AlreadyCentral { uid, dir } => {
            finalize_deduplicate_to_symlink_slot(
                item, entry_path, None, uid, dir, false, false, snapshot, db_actions,
            )
            .0
        }
        DedupCentralPreflight::NeedsCentralize {
            target_dir,
            live_sha,
        } => {
            if let Err(err) = copy_tree_preserving_links(entry_path, &target_dir, 0) {
                tracing::warn!(mount_key = %item.mount_key, %err, "Failed to copy skill into Central");
                let _ = fs::remove_dir_all(&target_dir);
                return fail_result(
                    item,
                    "centralize_copy_failed",
                    "Failed to copy skill into Central store",
                );
            }
            finalize_deduplicate_to_symlink_slot(
                item,
                entry_path,
                Some(&live_sha),
                item.slug.clone(),
                target_dir,
                true,
                true,
                snapshot,
                db_actions,
            )
            .0
        }
    }
}

pub(super) fn exec_clean_broken_link(
    item: &AuditBatchPlanItem,
    entry_path: &Path,
    live: &LiveSlotState,
    db_actions: &mut Vec<DbSyncAction>,
) -> AuditExecutionItemResult {
    if live.link_type != AuditLinkType::BrokenLink
        || !matches!(
            live.broken_kind,
            Some(BrokenLinkKind::DanglingTarget | BrokenLinkKind::TargetMissingSkillMd)
        )
    {
        return drift_result(
            item,
            "not_broken_link",
            "Slot is no longer an unrepairable broken link",
        );
    }

    match remove_directory_link_slot(entry_path) {
        Ok(true) => {
            push_cleanup(db_actions, item, entry_path);
            ok_result(
                item,
                None,
                "Removed broken link slot only (target files preserved)",
            )
        }
        Ok(false) => drift_result(
            item,
            "not_a_link_slot",
            "Entry is not a link slot; nothing removed",
        ),
        Err(err) => {
            tracing::warn!(mount_key = %item.mount_key, %err, "Failed to remove broken link slot");
            fail_result(
                item,
                "remove_link_failed",
                "Failed to remove broken link slot",
            )
        }
    }
}
