//! Localized execution & blocked reason code labels for the Skill Audit
//! Review & Execute dialog (SkillPort 2.11).

use gpui::SharedString;
use skillport_core::services::skill_audit::AuditExecutionItemResult;

use crate::i18n::{keys::skillAudit as k, t};

/// Map a backend snake_case execution/blocked `reason_code` to its localized
/// explanation in EN/ZH.
pub(super) fn localized_reason_code(code: &str) -> Option<SharedString> {
    let key = match code {
        "unsafe_path" => k::review::reason::unsafePath,
        "read_only_plugin" => k::review::reason::readOnlyPlugin,
        "project_readonly" => k::review::reason::projectReadonly,
        "parent_alias" => k::review::reason::parentAlias,
        "unknown_ownership" => k::review::reason::unknownOwnership,
        "skills_cli_managed" => k::review::reason::skillsCliManaged,
        "skills_cli_lock_unreadable" => k::review::reason::skillsCliLockUnreadable,
        "pending_recovery" => k::review::reason::pendingRecovery,
        "unreadable_entry" => k::review::reason::unreadableEntry,
        "archive_required" => k::review::reason::archiveRequired,
        "mount_not_found" => k::review::reason::mountNotFound,
        "entry_missing" => k::review::reason::entryMissing,
        "mount_key_drifted" => k::review::reason::mountKeyDrifted,
        "link_state_drifted" => k::review::reason::linkStateDrifted,
        "broken_link_kind_drifted" => k::review::reason::brokenLinkKindDrifted,
        "symlink_target_drifted" => k::review::reason::symlinkTargetDrifted,
        "link_type_drifted" => k::review::reason::linkTypeDrifted,
        "missing_content_fingerprint" => k::review::reason::missingContentFingerprint,
        "content_hash_drifted" => k::review::reason::contentHashDrifted,
        "not_broken_link" => k::review::reason::notBrokenLink,
        "central_target_missing" => k::review::reason::centralTargetMissing,
        "central_target_invalid" => k::review::reason::centralTargetInvalid,
        "missing_symlink_target" => k::review::reason::missingSymlinkTarget,
        "not_central_backed" => k::review::reason::notCentralBacked,
        "missing_content_hash" => k::review::reason::missingContentHash,
        "central_content_mismatch" => k::review::reason::centralContentMismatch,
        "central_content_diverged" => k::review::reason::centralContentDiverged,
        "central_slot_occupied" => k::review::reason::centralSlotOccupied,
        "unexpected_link_type" => k::review::reason::unexpectedLinkType,
        "not_physical_copy" => k::review::reason::notPhysicalCopy,
        "not_a_link_slot" => k::review::reason::notALinkSlot,
        "hash_read_failed" => k::review::reason::hashReadFailed,
        "missing_parent" => k::review::reason::missingParent,
        "rename_failed" => k::review::reason::renameFailed,
        "link_create_failed_rolled_back" => k::review::reason::linkCreateFailedRolledBack,
        "unlink_failed" => k::review::reason::unlinkFailed,
        "remove_copy_failed" => k::review::reason::removeCopyFailed,
        "archive_create_failed" => k::review::reason::archiveCreateFailed,
        "remove_stage_failed" => k::review::reason::removeStageFailed,
        "remove_failed_rolled_back" => k::review::reason::removeFailedRolledBack,
        "centralize_copy_failed" => k::review::reason::centralizeCopyFailed,
        "centralize_db_failed" => k::review::reason::centralizeDbFailed,
        "centralize_hash_mismatch" => k::review::reason::centralizeHashMismatch,
        "remove_link_failed" => k::review::reason::removeLinkFailed,
        _ => return None,
    };
    Some(t(key))
}

/// Localized compact badge label for blocked preview items.
pub(super) fn blocked_reason_chip(code: &str) -> SharedString {
    match code {
        "read_only_plugin" => t(k::writeBlock::readOnlyPlugin),
        "skills_cli_managed" => t(k::writeBlock::skillsCliManaged),
        "skills_cli_lock_unreadable" => t(k::writeBlock::skillsCliLockUnreadable),
        "parent_alias" => t(k::writeBlock::parentAlias),
        "pending_recovery" => t(k::writeBlock::pendingRecovery),
        "project_readonly" => t(k::writeBlock::projectReadonly),
        "unreadable_entry" => t(k::writeBlock::unreadableEntry),
        "unknown_ownership" => t(k::writeBlock::unknown),
        other => localized_reason_code(other).unwrap_or_else(|| other.to_owned().into()),
    }
}

/// Localized detail message for an execution result row.
pub(super) fn execution_item_detail(item: &AuditExecutionItemResult) -> SharedString {
    if let Some(code) = item.reason_code.as_deref() {
        if let Some(localized) = localized_reason_code(code) {
            return localized;
        }
    }
    item.message.clone().into()
}
