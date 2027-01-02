//! Registered operations for Local Skill Audit: scanning, deterministic
//! batch simulation, lock-protected optimization execution, and Skill Archive
//! management.
//!
//! Resolves one request-scoped [`TargetContext`] via
//! `state.resolve_target_context().await` and rejects SSH/WSL targets before
//! touching the Local filesystem.

use crate::ipc_error::{public_message_for_code, IpcError, IpcResult};
use crate::observability::{
    OperationContext, OperationDefinition, OperationTarget, OperationTargetKind,
    ReviewedDiagnostic, ReviewedFailure, SafeDetailKey, SafeOperationResult,
};
use crate::services::skill_audit::{
    execute_batch_plan, list_archives, optimize::acquire_audit_mutation_lock, restore_archive,
    run_local_skill_audit, simulate_batch_plan, trash_archive, AuditBatchPlan, AuditBatchResult,
    AuditBatchSelection, AuditEnvironmentConfig, AuditOptions, SkillArchiveRecord,
    SkillArchiveRestoreResult, SkillAuditError, SkillAuditReport,
};
use crate::{AppState, OperationRunner};

fn to_ipc_error(error: &SkillAuditError) -> IpcError {
    let code = error.ipc_code();
    let message = public_message_for_code(code)
        .unwrap_or("The operation failed. See runtime logs for details.");
    IpcError::new(code, message, error.retryable())
}

fn reviewed_failure(definition: OperationDefinition, error: &SkillAuditError) -> ReviewedFailure {
    let code = error.ipc_code();
    let message = public_message_for_code(code)
        .unwrap_or("The operation failed. See runtime logs for details.");
    ReviewedFailure::new(ReviewedDiagnostic::new(
        code,
        definition.category().as_str(),
        definition.default_phase(),
        message,
        error.retryable(),
    ))
}

async fn resolve_local_context(state: &AppState) -> IpcResult<crate::targets::TargetContext> {
    let context = state
        .resolve_target_context()
        .await
        .map_err(IpcError::from_display)?;
    if !matches!(context.target(), crate::targets::ActiveTarget::Local) {
        return Err(to_ipc_error(&SkillAuditError::LocalOnly));
    }
    Ok(context)
}

fn safe_batch_outcome(result: &AuditBatchResult) -> SafeOperationResult {
    let skipped = (result.skipped_drift_count + result.blocked_count) as u64;
    let base =
        if result.failed_count == 0 && result.skipped_drift_count == 0 && result.blocked_count == 0
        {
            SafeOperationResult::succeeded("Skill audit optimization completed.")
        } else if result.succeeded_count > 0 {
            SafeOperationResult::partial("Skill audit optimization partially completed.")
        } else if result.failed_count > 0 {
            SafeOperationResult::failed("Skill audit optimization failed.")
        } else {
            SafeOperationResult::partial("Skill audit optimization skipped all items.")
        };
    base.count(SafeDetailKey::RequestedCount, result.items.len() as u64)
        .count(SafeDetailKey::SucceededCount, result.succeeded_count as u64)
        .count(SafeDetailKey::SkippedCount, skipped)
        .count(SafeDetailKey::FailedCount, result.failed_count as u64)
}

pub async fn skill_audit_scan(
    state: &AppState,
    options: AuditOptions,
) -> IpcResult<SkillAuditReport> {
    skill_audit_scan_with_env(state, AuditEnvironmentConfig::from_process(), options).await
}

pub async fn skill_audit_simulate(
    state: &AppState,
    report: SkillAuditReport,
    selections: Vec<AuditBatchSelection>,
) -> IpcResult<AuditBatchPlan> {
    crate::ipc_boundary!(
        "skill_audit_simulate",
        target_kind = OperationTargetKind::Local,
        async move {
            let _context = resolve_local_context(state).await?;
            crate::fs_util::run_blocking_fs_with(
                "skill audit simulate",
                move || Ok(simulate_batch_plan(&report, &selections)),
                |_, msg| SkillAuditError::TaskJoin(msg),
            )
            .await
            .map_err(|err| to_ipc_error(&err))
        }
        .await
    )
}

pub async fn skill_audit_execute(
    state: &AppState,
    plan: AuditBatchPlan,
) -> IpcResult<AuditBatchResult> {
    skill_audit_execute_with_env(state, AuditEnvironmentConfig::from_process(), plan).await
}

pub async fn skill_audit_list_archives(state: &AppState) -> IpcResult<Vec<SkillArchiveRecord>> {
    skill_audit_list_archives_with_env(state, AuditEnvironmentConfig::from_process()).await
}

pub async fn skill_audit_restore_archive(
    state: &AppState,
    archive_id: String,
) -> IpcResult<SkillArchiveRestoreResult> {
    skill_audit_restore_archive_with_env(state, AuditEnvironmentConfig::from_process(), archive_id)
        .await
}

pub async fn skill_audit_trash_archive(state: &AppState, archive_id: String) -> IpcResult<()> {
    skill_audit_trash_archive_with_env(state, AuditEnvironmentConfig::from_process(), archive_id)
        .await
}

pub async fn skill_audit_write_export(
    state: &AppState,
    path: String,
    content: String,
) -> IpcResult<()> {
    crate::ipc_boundary!(
        "skill_audit_write_export",
        target_kind = OperationTargetKind::Local,
        async move {
            let _context = resolve_local_context(state).await?;
            let trimmed = path.trim();
            if trimmed.is_empty() {
                return Err(to_ipc_error(&SkillAuditError::UnsafePath(
                    "empty export path".to_string(),
                )));
            }
            let dest = std::path::PathBuf::from(trimmed);
            let definition = OperationRunner::definition("skill_audit_write_export");
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(OperationTarget::local()),
                    |_| SafeOperationResult::succeeded("Skill audit report exported."),
                    || async {
                        crate::fs_util::run_blocking_fs_with(
                            "skill audit write export",
                            move || {
                                if let Some(parent) =
                                    dest.parent().filter(|p| !p.as_os_str().is_empty())
                                {
                                    std::fs::create_dir_all(parent)?;
                                }
                                std::fs::write(&dest, content.as_bytes())?;
                                Ok(())
                            },
                            |_, msg| SkillAuditError::TaskJoin(msg),
                        )
                        .await
                        .map_err(|err| reviewed_failure(definition, &err))
                    },
                )
                .await
        }
        .await
    )
}

pub(crate) async fn skill_audit_scan_with_env(
    state: &AppState,
    env: AuditEnvironmentConfig,
    options: AuditOptions,
) -> IpcResult<SkillAuditReport> {
    crate::ipc_boundary!(
        "skill_audit_scan",
        target_kind = OperationTargetKind::Local,
        async move {
            let context = resolve_local_context(state).await?;
            run_local_skill_audit(Some(context.db()), env, options)
                .await
                .map_err(|err| to_ipc_error(&err))
        }
        .await
    )
}

pub(crate) async fn skill_audit_execute_with_env(
    state: &AppState,
    env: AuditEnvironmentConfig,
    plan: AuditBatchPlan,
) -> IpcResult<AuditBatchResult> {
    crate::ipc_boundary!(
        "skill_audit_execute",
        target_kind = OperationTargetKind::Local,
        async move {
            let context = resolve_local_context(state).await?;
            let pool = context.db().clone();
            let definition = OperationRunner::definition("skill_audit_execute");
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(OperationTarget::local()),
                    safe_batch_outcome,
                    || async {
                        execute_batch_plan(Some(&pool), &env, &plan)
                            .await
                            .map_err(|err| reviewed_failure(definition, &err))
                    },
                )
                .await
        }
        .await
    )
}

pub(crate) async fn skill_audit_list_archives_with_env(
    state: &AppState,
    env: AuditEnvironmentConfig,
) -> IpcResult<Vec<SkillArchiveRecord>> {
    crate::ipc_boundary!(
        "skill_audit_list_archives",
        target_kind = OperationTargetKind::Local,
        async move {
            let _context = resolve_local_context(state).await?;
            crate::fs_util::run_blocking_fs_with(
                "skill audit list archives",
                move || list_archives(&env),
                |_, msg| SkillAuditError::TaskJoin(msg),
            )
            .await
            .map_err(|err| to_ipc_error(&err))
        }
        .await
    )
}

pub(crate) async fn skill_audit_restore_archive_with_env(
    state: &AppState,
    env: AuditEnvironmentConfig,
    archive_id: String,
) -> IpcResult<SkillArchiveRestoreResult> {
    crate::ipc_boundary!(
        "skill_audit_restore_archive",
        target_kind = OperationTargetKind::Local,
        async move {
            let _context = resolve_local_context(state).await?;
            let definition = OperationRunner::definition("skill_audit_restore_archive");
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(OperationTarget::local()),
                    |_| {
                        SafeOperationResult::succeeded("Skill archive restored.")
                            .count(SafeDetailKey::AffectedCount, 1)
                    },
                    || async {
                        let _guard = acquire_audit_mutation_lock(&env, "skill_audit_restore")
                            .await
                            .map_err(|err| reviewed_failure(definition, &err))?;
                        crate::fs_util::run_blocking_fs_with(
                            "skill audit restore archive",
                            move || restore_archive(&env, &archive_id),
                            |_, msg| SkillAuditError::TaskJoin(msg),
                        )
                        .await
                        .map_err(|err| reviewed_failure(definition, &err))
                    },
                )
                .await
        }
        .await
    )
}

pub(crate) async fn skill_audit_trash_archive_with_env(
    state: &AppState,
    env: AuditEnvironmentConfig,
    archive_id: String,
) -> IpcResult<()> {
    crate::ipc_boundary!(
        "skill_audit_trash_archive",
        target_kind = OperationTargetKind::Local,
        async move {
            let _context = resolve_local_context(state).await?;
            let definition = OperationRunner::definition("skill_audit_trash_archive");
            state
                .operations()
                .run_operation(
                    definition,
                    OperationContext::new(OperationTarget::local()),
                    |_| {
                        SafeOperationResult::succeeded("Skill archive moved to trash.")
                            .count(SafeDetailKey::AffectedCount, 1)
                    },
                    || async {
                        let _guard = acquire_audit_mutation_lock(&env, "skill_audit_trash")
                            .await
                            .map_err(|err| reviewed_failure(definition, &err))?;
                        crate::fs_util::run_blocking_fs_with(
                            "skill audit trash archive",
                            move || trash_archive(&env, &archive_id),
                            |_, msg| SkillAuditError::TaskJoin(msg),
                        )
                        .await
                        .map_err(|err| reviewed_failure(definition, &err))
                    },
                )
                .await
        }
        .await
    )
}

#[cfg(test)]
mod tests {
    use std::fs;
    use tempfile::TempDir;

    use super::*;
    use crate::db::repos::{operation_logs_repo, settings_repo};
    use crate::db::OperationLogFilter;
    use crate::operations::logs::get_data_change_marker;
    use crate::services::skill_audit::{
        AuditExecutionStatus, AuditOptimizationAction, AuditOptions,
    };
    use crate::targets::{RemoteTargetConfig, SshAuthMethod, WslTargetConfig};
    use crate::test_support::{app_state, mem_pool};

    fn isolated_env(tmp: &TempDir) -> AuditEnvironmentConfig {
        AuditEnvironmentConfig {
            home_dir: tmp.path().join("home"),
            app_data_dir: tmp.path().join("app_data"),
            xdg_state_home: None,
        }
    }

    async fn activate_ssh_target(state: &AppState) {
        let ssh = RemoteTargetConfig {
            id: "ssh-audit-test".to_string(),
            label: "Remote SSH".to_string(),
            host: "10.20.30.40".to_string(),
            port: 22,
            username: "alice".to_string(),
            auth_method: SshAuthMethod::Key,
            key_path: "/home/alice/.ssh/id_ed25519".to_string(),
            credential_key: None,
            password: None,
            protected_password: None,
            remote_home: "/home/alice".to_string(),
            remote_os: "linux".to_string(),
            symlink_enabled: true,
        };
        let raw = serde_json::to_string(&vec![ssh]).unwrap();
        settings_repo::set_setting(&state.db, "ssh_targets_v1", &raw)
            .await
            .unwrap();
        settings_repo::set_setting(&state.db, "active_target_id_v1", "ssh-audit-test")
            .await
            .unwrap();
        state
            .targets
            .insert_test_pool("ssh-audit-test", mem_pool().await);
    }

    async fn activate_wsl_target(state: &AppState) {
        let wsl = WslTargetConfig {
            id: "wsl-audit-test".to_string(),
            label: "Ubuntu WSL".to_string(),
            distribution: "Ubuntu".to_string(),
            remote_home: "/home/alice".to_string(),
            remote_os: "linux".to_string(),
            symlink_enabled: true,
        };
        let raw = serde_json::to_string(&vec![wsl]).unwrap();
        settings_repo::set_setting(&state.db, "wsl_targets_v1", &raw)
            .await
            .unwrap();
        settings_repo::set_setting(&state.db, "active_target_id_v1", "wsl-audit-test")
            .await
            .unwrap();
        state
            .targets
            .insert_test_pool("wsl-audit-test", mem_pool().await);
    }

    #[tokio::test]
    async fn local_only_guard_rejects_ssh_and_wsl_targets_for_all_operations() {
        let tmp = TempDir::new().unwrap();
        let env = isolated_env(&tmp);

        for is_wsl in [false, true] {
            let state = app_state(mem_pool().await);
            if is_wsl {
                activate_wsl_target(&state).await;
            } else {
                activate_ssh_target(&state).await;
            }

            let err = skill_audit_scan_with_env(&state, env.clone(), AuditOptions::default())
                .await
                .unwrap_err();
            assert_eq!(err.safe_code(), "skill_audit.local_only");

            let empty_report = SkillAuditReport {
                schema_version: 2,
                generated_at_ms: 0,
                unused_threshold_days: 30,
                include_projects: false,
                token_methodology: String::new(),
                summary: Default::default(),
                agents: Vec::new(),
                skills: Vec::new(),
                global_instructions: Vec::new(),
                warnings: Vec::new(),
            };
            let err = skill_audit_simulate(&state, empty_report, Vec::new())
                .await
                .unwrap_err();
            assert_eq!(err.safe_code(), "skill_audit.local_only");

            let empty_plan = AuditBatchPlan {
                items: Vec::new(),
                blocked: Vec::new(),
                removed_mount_bytes: 0,
                archive_added_bytes: 0,
                net_physical_disk_delta_bytes: 0,
                agent_catalog_deltas: Vec::new(),
            };
            let err = skill_audit_execute_with_env(&state, env.clone(), empty_plan)
                .await
                .unwrap_err();
            assert_eq!(err.safe_code(), "skill_audit.local_only");

            let err = skill_audit_list_archives_with_env(&state, env.clone())
                .await
                .unwrap_err();
            assert_eq!(err.safe_code(), "skill_audit.local_only");

            let err = skill_audit_restore_archive_with_env(&state, env.clone(), "arch-1".into())
                .await
                .unwrap_err();
            assert_eq!(err.safe_code(), "skill_audit.local_only");

            let err = skill_audit_trash_archive_with_env(&state, env.clone(), "arch-1".into())
                .await
                .unwrap_err();
            assert_eq!(err.safe_code(), "skill_audit.local_only");

            let err = skill_audit_write_export(
                &state,
                tmp.path().join("out.json").to_string_lossy().into_owned(),
                "{}".into(),
            )
            .await
            .unwrap_err();
            assert_eq!(err.safe_code(), "skill_audit.local_only");
        }
    }

    #[tokio::test]
    async fn execute_restore_and_trash_write_redacted_operation_logs_and_bump_marker() {
        let tmp = TempDir::new().unwrap();
        let env = isolated_env(&tmp);
        let state = app_state(mem_pool().await);

        let claude = env.home_dir.join(".claude").join("skills");
        let secret_dir = claude.join("secret-skill-ghp_SuperSecretToken999");
        fs::create_dir_all(&secret_dir).unwrap();
        fs::write(
            secret_dir.join("SKILL.md"),
            "---\nname: Secret Skill\ndescription: contains ghp_SuperSecretToken999\n---\n# Secret Body\n",
        )
        .unwrap();

        let marker_before = get_data_change_marker(&state).await.unwrap();
        let report = skill_audit_scan_with_env(&state, env.clone(), AuditOptions::default())
            .await
            .unwrap();
        let item = report
            .skills
            .iter()
            .find(|s| s.agent_id == "claude-code")
            .expect("scanned skill");
        let plan = skill_audit_simulate(
            &state,
            report.clone(),
            vec![AuditBatchSelection::default_action(item.mount_key.clone())],
        )
        .await
        .unwrap();
        assert_eq!(plan.items.len(), 1);
        assert_eq!(
            plan.items[0].action,
            AuditOptimizationAction::ArchiveAndRemove
        );

        let exec_res = skill_audit_execute_with_env(&state, env.clone(), plan)
            .await
            .unwrap();
        assert_eq!(exec_res.succeeded_count, 1);
        assert_eq!(exec_res.items[0].status, AuditExecutionStatus::Succeeded);
        let archive_id = exec_res.items[0]
            .archive_id
            .clone()
            .expect("archive id returned");

        let marker_after = get_data_change_marker(&state).await.unwrap();
        assert!(
            marker_after.0 > marker_before.0,
            "execute must advance data_change_marker via Operation Log"
        );

        let archives = skill_audit_list_archives_with_env(&state, env.clone())
            .await
            .unwrap();
        assert_eq!(archives.len(), 1);
        assert_eq!(archives[0].manifest.archive_id, archive_id);

        // Restore through operation boundary
        let restored =
            skill_audit_restore_archive_with_env(&state, env.clone(), archive_id.clone())
                .await
                .unwrap();
        assert_eq!(restored.archive_id, archive_id);
        assert!(secret_dir.join("SKILL.md").is_file());

        // Re-archive and trash through operation boundary
        let report2 = skill_audit_scan_with_env(&state, env.clone(), AuditOptions::default())
            .await
            .unwrap();
        let mount_key2 = report2
            .skills
            .iter()
            .find(|s| s.agent_id == "claude-code")
            .unwrap()
            .mount_key
            .clone();
        let plan2 = skill_audit_simulate(
            &state,
            report2,
            vec![AuditBatchSelection::default_action(mount_key2)],
        )
        .await
        .unwrap();
        let exec2 = skill_audit_execute_with_env(&state, env.clone(), plan2)
            .await
            .unwrap();
        let archive_id2 = exec2.items[0].archive_id.clone().unwrap();
        skill_audit_trash_archive_with_env(&state, env.clone(), archive_id2)
            .await
            .unwrap();
        assert!(skill_audit_list_archives_with_env(&state, env.clone())
            .await
            .unwrap()
            .is_empty());

        // Export report through registered operation boundary
        let export_path = tmp.path().join("exports").join("audit-report.json");
        skill_audit_write_export(
            &state,
            export_path.to_string_lossy().into_owned(),
            "{\"schema_version\":2}\n".into(),
        )
        .await
        .unwrap();
        assert_eq!(
            fs::read_to_string(&export_path).unwrap(),
            "{\"schema_version\":2}\n"
        );

        // Verify all Operation Log rows are written with category `skill_audit` and zero secret/path leakage
        let page =
            operation_logs_repo::list_operation_logs(&state.db, OperationLogFilter::default())
                .await
                .unwrap();
        assert!(page.entries.len() >= 4);
        let serialized = serde_json::to_string(&page.entries).unwrap();
        assert!(
            !serialized.contains("ghp_SuperSecretToken999"),
            "token leaked into Operation Log: {serialized}"
        );
        assert!(
            !serialized.contains("Secret Body"),
            "skill body leaked into Operation Log: {serialized}"
        );
        assert!(
            !serialized.contains(&secret_dir.to_string_lossy().to_string()),
            "raw local path leaked into Operation Log: {serialized}"
        );
        assert!(page
            .entries
            .iter()
            .any(|e| e.category == "skill_audit" && e.action == "skill_audit_execute"));
        assert!(page
            .entries
            .iter()
            .any(|e| e.category == "skill_audit" && e.action == "skill_audit_restore_archive"));
        assert!(page
            .entries
            .iter()
            .any(|e| e.category == "skill_audit" && e.action == "skill_audit_trash_archive"));
        assert!(page
            .entries
            .iter()
            .any(|e| e.category == "skill_audit" && e.action == "skill_audit_write_export"));
    }
}
