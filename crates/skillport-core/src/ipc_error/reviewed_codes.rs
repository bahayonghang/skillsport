/// Complete allowlist of locale-neutral IPC error codes that may cross into
/// structured Runtime diagnostics. Adding a code is an explicit review point;
/// syntax validity alone is never sufficient.
pub const REVIEWED_IPC_ERROR_CODES: &[&str] = &[
    "rules.invalid_name",
    "rules.revision_conflict",
    "rules.target_conflict",
    "rules.permission_denied",
    "rules.lock_busy",
    "rules.local_only",
    "rules.unsupported",
    "rules.recovery_blocked",
    "rules.budget_exceeded",
    "rules.io",
    "rules.not_found",
    "ai.client_build_failed",
    "ai.connect",
    "ai.dns",
    "ai.empty_response",
    "ai.invalid_api_key",
    "ai.missing_api_key",
    "ai.network",
    "ai.proxy",
    "ai.rate_limit",
    "ai.request_failed",
    "ai.response_error",
    "ai.response_parse_failed",
    "ai.response_read_failed",
    "ai.timeout",
    "ai.tls",
    "central.clear_failed",
    "central.reset_failed",
    "central_operation.delete_restore_collision",
    "central_skills.budget_exceeded",
    "central_skills.database_failed",
    "central_skills.delete_failed",
    "central_skills.delete_preview_failed",
    "central_skills.force_delete_blocked",
    "central_skills.mutation_lock_failed",
    "central_skills.remote_failed",
    "central_updates.inventory_invariant",
    "central_updates.inventory_refresh_required",
    "central_updates.relocation_failed",
    "central_updates.repository_check_failed",
    "central_updates.skill_source_missing",
    "central_updates.snapshot_changed",
    "credential.ssh_password_unavailable",
    "github_import.access_denied",
    "github_import.archive_redirect_rejected",
    "github_import.archive_unavailable",
    "github_import.branch_conflict",
    "github_import.branch_invalid",
    "github_import.branch_not_found",
    "github_import.budget_exceeded",
    "github_import.configured_token_failed",
    "github_import.credential_unavailable",
    "github_import.duplicate_selection",
    "github_import.invalid_candidate",
    "github_import.invalid_url",
    "github_import.no_importable_skills",
    "github_import.preview_busy",
    "github_import.preview_capacity",
    "github_import.preview_cleanup_pending",
    "github_import.preview_commit_unresolved",
    "github_import.preview_expired",
    "github_import.preview_integrity",
    "github_import.preview_mismatch",
    "github_import.preview_missing",
    "github_import.rate_limited",
    "github_import.rename_conflict",
    "github_import.repo_not_found",
    "github_import.request_rejected",
    "github_import.response_invalid",
    "github_import.selection_unavailable",
    "github_import.source_path_missing",
    "github_import.target_exists",
    "github_import.transport_failed",
    "input.invalid",
    "installation.pending_central_recovery",
    "internal.unexpected",
    "job.central_clear_busy",
    "job.central_update_busy",
    "job.id_mismatch",
    "job.invalid_id",
    "job.portability_busy",
    "job.registry_unavailable",
    "local_archive.ambiguous_archive_layout",
    "local_archive.archive_changed_since_preview",
    "local_archive.archive_not_found",
    "local_archive.archive_read_failed",
    "local_archive.budget_exceeded",
    "local_archive.central_mutation",
    "local_archive.db",
    "local_archive.internal",
    "local_archive.invalid_archive_entry",
    "local_archive.invalid_skill_identifier",
    "local_archive.io",
    "local_archive.no_skill_manifest",
    "local_archive.path_conflict",
    "local_archive.remote_target_unsupported",
    "local_archive.rollback_failed",
    "local_archive.skill_frontmatter_missing",
    "local_archive.unsupported_archive_entry",
    "marketplace.identity_ambiguous",
    "marketplace.install_failed",
    "marketplace.install_unavailable",
    "marketplace.registry_disabled",
    "marketplace.registry_stale",
    "marketplace.source_unsupported",
    "operation.cancelled",
    "permission.denied",
    "portable_bundle.budget_exceeded",
    "portable_bundle.decision_required",
    "portable_bundle.integrity_mismatch",
    "portable_bundle.internal",
    "portable_bundle.invalid_path",
    "portable_bundle.io",
    "portable_bundle.legacy_v1",
    "portable_bundle.manifest_encoding",
    "portable_bundle.manifest_invalid",
    "portable_bundle.manifest_missing",
    "portable_bundle.not_a_bundle",
    "portable_bundle.preview_expired",
    "portable_bundle.preview_stale",
    "portable_bundle.rename_invalid",
    "portable_bundle.target_changed",
    "portable_bundle.target_io",
    "portable_bundle.unsafe_entry",
    "portable_bundle.unsupported_version",
    "projects.location_changed",
    "projects.skill_file_invalid_utf8",
    "projects.skill_file_missing",
    "projects.skill_file_too_large",
    "projects.skill_path_refused",
    "projects.skill_tree_too_large",
    "recovery.reconcile_guard_unavailable",
    "recovery.reconcile_preflight_blocked",
    "resource.conflict",
    "resource.not_found",
    "runtime.desktop_required",
    "skills_cli.agent_unmapped",
    "skills_cli.busy",
    "skills_cli.cancelled",
    "skills_cli.canonical_missing",
    "skills_cli.cli_failed",
    "skills_cli.cli_unavailable",
    "skills_cli.direct_copy_not_toggleable",
    "skills_cli.export_failed",
    "skills_cli.export_invalid",
    "skills_cli.local_target_only",
    "skills_cli.node_missing",
    "skills_cli.placement_conflict",
    "skills_cli.placement_unavailable",
    "skills_cli.preview_unparsed",
    "skills_cli.recovery_required",
    "skills_cli.remote_unavailable",
    "skills_cli.reveal_failed",
    "skills_cli.selection_empty",
    "skills_cli.skill_doc_invalid_utf8",
    "skills_cli.skill_doc_missing",
    "skills_cli.skill_doc_too_large",
    "skills_cli.skill_not_owned",
    "skills_cli.source_invalid",
    "skills_cli.timeout",
    "skills_cli.update_baseline_required",
    "skills_cli.update_check_failed",
    "skills_cli.update_integrity",
    "skills_cli.update_local_modified",
    "skills_cli.update_migration",
    "skills_cli.update_rate_limited",
    "skills_cli.update_recovery_required",
    "skills_cli.update_stale",
    "skills_cli.update_topology_conflict",
    "skills_cli.update_unsupported",
    "skill_audit.archive_not_found",
    "skill_audit.db",
    "skill_audit.destination_exists",
    "skill_audit.invalid_archive_id",
    "skill_audit.invalid_archive_manifest",
    "skill_audit.invalid_unused_days",
    "skill_audit.io",
    "skill_audit.local_only",
    "skill_audit.lock_busy",
    "skill_audit.trash_failed",
    "skill_audit.unsafe_path",
    "startup.rebuild_unavailable",
    "storage.unavailable",
    "usage.remote_permission",
    "usage.remote_protocol",
    "usage.remote_transport",
];

pub fn is_reviewed_ipc_code(code: &str) -> bool {
    REVIEWED_IPC_ERROR_CODES.contains(&code)
}

pub(super) fn direct_public_message(code: &str) -> Option<&'static str> {
    match code {
        "rules.invalid_name" => Some("The rule filename is invalid."),
        "rules.revision_conflict" => {
            Some("The rule changed outside SkillPort. Reload before saving.")
        }
        "rules.target_conflict" => Some("The tool entry contains conflicting data."),
        "rules.permission_denied" => {
            Some("Permission to access the rule or create a file link was denied.")
        }
        "rules.lock_busy" => Some("Another local file operation is running. Try again."),
        "rules.local_only" => Some("Rules are available for the Local target only."),
        "rules.unsupported" => Some("The rule format or tool configuration is not supported."),
        "rules.recovery_blocked" => Some("Rule recovery was blocked by external changes."),
        "rules.budget_exceeded" => Some("The rules resource budget was exceeded."),
        "rules.io" => Some("The rule file operation failed."),
        "rules.not_found" => Some("The rule was not found."),
        "credential.ssh_password_unavailable" => {
            Some("The SSH password is unavailable. Open Settings, save it, and retry.")
        }
        "input.invalid" => Some("The request is invalid."),
        "internal.unexpected" => Some("The operation failed. See runtime logs for details."),
        "job.central_update_busy" => Some("A Central update job is already running."),
        "job.id_mismatch" => Some("The cancellation request does not match the active job."),
        "job.invalid_id" => Some("The job identifier is invalid."),
        "job.registry_unavailable" => Some("The job registry is unavailable."),
        "marketplace.identity_ambiguous" => {
            Some("The Marketplace registry contains an ambiguous skill identity.")
        }
        "marketplace.install_failed" => Some("The Marketplace skill could not be installed."),
        "marketplace.install_unavailable" => {
            Some("Marketplace installation is unavailable for the selected target.")
        }
        "marketplace.registry_disabled" => Some("The Marketplace registry is disabled."),
        "marketplace.registry_stale" => {
            Some("The Marketplace cache is stale. Sync the registry and try again.")
        }
        "marketplace.source_unsupported" => {
            Some("The Marketplace registry source is not supported.")
        }
        "operation.cancelled" => Some("The operation was cancelled."),
        "permission.denied" => Some("Permission was denied."),
        "portable_bundle.budget_exceeded" => Some("The bundle exceeds the portable bundle size limits."),
        "portable_bundle.decision_required" => Some("Choose overwrite, skip, or rename for every conflicting skill."),
        "portable_bundle.integrity_mismatch" => Some("The bundle is damaged: file contents do not match its manifest."),
        "portable_bundle.internal" => Some("The portable bundle operation failed."),
        "portable_bundle.invalid_path" => Some("Choose a file with the .skillport or .zip extension."),
        "portable_bundle.io" => Some("The bundle file could not be read or written."),
        "portable_bundle.legacy_v1" => Some("This is a legacy SkillPort state export. Upgrade SkillPort on the source machine and export again."),
        "portable_bundle.manifest_encoding" => Some("The bundle manifest is not UTF-8 encoded."),
        "portable_bundle.manifest_invalid" => Some("The bundle manifest is malformed."),
        "portable_bundle.manifest_missing" => Some("The bundle has no manifest."),
        "portable_bundle.not_a_bundle" => Some("The selected file is not a SkillPort bundle."),
        "portable_bundle.preview_expired" => Some("The import preview expired. Select the bundle again."),
        "portable_bundle.preview_stale" => Some("The bundle file changed after it was previewed. Select it again."),
        "portable_bundle.rename_invalid" => Some("The new skill id is invalid or already in use."),
        "portable_bundle.target_changed" => Some("The active target changed after the preview. Select the bundle again."),
        "portable_bundle.target_io" => Some("Skill files on the active target could not be read or written."),
        "portable_bundle.unsafe_entry" => Some("The bundle contains an unsafe or unsupported entry."),
        "portable_bundle.unsupported_version" => Some("The bundle was created by a newer SkillPort version."),
        "projects.location_changed" => Some("This location has changed: a real folder or file is there instead of a link. Nothing was removed. Rescan the project and try again."),
        "projects.skill_file_invalid_utf8" => Some("The file is not UTF-8 text."),
        "projects.skill_file_missing" => {
            Some("There is no such file or folder in the skill directory.")
        }
        "projects.skill_file_too_large" => Some("The file is too large to open."),
        "projects.skill_path_refused" => {
            Some("The path leads outside the skill directory and was not opened.")
        }
        "projects.skill_tree_too_large" => {
            Some("The skill directory has too many files or levels to list.")
        }
        "resource.conflict" => Some("The requested resource conflicts with existing data."),
        "resource.not_found" => Some("The requested resource was not found."),
        "runtime.desktop_required" => Some("This operation requires the Tauri desktop runtime."),
        "skill_audit.archive_not_found" => Some("The requested skill archive was not found."),
        "skill_audit.db" => Some("The skill audit database query failed."),
        "skill_audit.destination_exists" => {
            Some("The original skill path already exists and cannot be overwritten.")
        }
        "skill_audit.invalid_archive_id" => Some("The skill archive identifier is invalid."),
        "skill_audit.invalid_archive_manifest" => {
            Some("The skill archive manifest is invalid or corrupted.")
        }
        "skill_audit.invalid_unused_days" => {
            Some("The unused days threshold must be 30, 60, or 90.")
        }
        "skill_audit.io" => Some("The skill audit file operation failed."),
        "skill_audit.local_only" => Some("Skill audit is available for the Local target only."),
        "skill_audit.lock_busy" => Some("Another local skill operation is running. Try again."),
        "skill_audit.trash_failed" => {
            Some("The skill archive could not be moved to the system trash.")
        }
        "skill_audit.unsafe_path" => {
            Some("The target path is outside the allowed skill or archive directory.")
        }
        "storage.unavailable" => Some("Storage is unavailable."),
        "usage.remote_permission" => Some("Remote usage refresh failed because access was denied."),
        "usage.remote_protocol" => {
            Some("Remote usage refresh failed because the target protocol is invalid.")
        }
        "usage.remote_transport" => {
            Some("Remote usage refresh failed because the target is unavailable.")
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::REVIEWED_IPC_ERROR_CODES;

    #[test]
    fn reviewed_codes_are_unique_and_have_public_messages() {
        assert_eq!(
            REVIEWED_IPC_ERROR_CODES
                .iter()
                .copied()
                .collect::<HashSet<_>>()
                .len(),
            REVIEWED_IPC_ERROR_CODES.len()
        );
        let missing = REVIEWED_IPC_ERROR_CODES
            .iter()
            .copied()
            .filter(|code| crate::ipc_error::public_message_for_code(code).is_none())
            .collect::<Vec<_>>();
        assert!(
            missing.is_empty(),
            "reviewed codes without messages: {missing:?}"
        );
    }
}
