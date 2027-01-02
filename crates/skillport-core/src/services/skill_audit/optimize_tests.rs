//! Mandatory TDD behavioral tests for SA-02 (TKR-03, TKR-02, TKR-15):
//! - TKR-03: mount_key deduplication across shared Universal agents with full
//!   affected_agents, and server-side rejection of ReadOnlyPlugin / SkillsCliManaged /
//!   ParentAlias / has_pending_recovery.
//! - TKR-02: Under-lock TOCTOU counterexamples (same size + same mtime content edit;
//!   broken links externally self-healed before execution).
//! - TKR-15: DeduplicateToSymlink fault-injected lossless rollback, exact net disk
//!   deltas, positive +N catalog delta on broken-link repair, and shadowed peer
//!   re-activation when a firstWins winner is removed.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::*;
use crate::db::repos::fs_db_operations_repo::{insert_fs_db_operation, NewFsDbOperation};
use crate::db::repos::installations_repo::{get_skill_installations, upsert_skill_installation};
use crate::db::repos::observations_repo::{
    get_agent_skill_observations, upsert_agent_skill_observation,
};
use crate::db::repos::skills_repo::upsert_skill;
use crate::db::{AgentSkillObservation, SkillInstallation};
use crate::services::installation::directory_link::{
    create_skills_cli_directory_link, inspect_link_kind_and_target, is_reparse_or_symlink,
    set_create_fault_after_dir,
};
use crate::test_support::{central_skill_row, mem_pool};

fn env_for(tmp: &TempDir) -> AuditEnvironmentConfig {
    AuditEnvironmentConfig {
        home_dir: tmp.path().join("home"),
        app_data_dir: tmp.path().join("app_data"),
        xdg_state_home: None,
    }
}

fn write_skill(root: &Path, slug: &str, skill_md: &str, extras: &[(&str, &[u8])]) -> PathBuf {
    let dir = root.join(slug);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("SKILL.md"), skill_md).unwrap();
    for (rel, bytes) in extras {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&p, bytes).unwrap();
    }
    dir
}

fn fixed_now_ms() -> i64 {
    1_750_000_000_000
}

#[tokio::test]
async fn tkr03_mount_key_dedup_affected_agents_and_server_side_ownership_rejection() {
    let tmp = TempDir::new().unwrap();
    let env = env_for(&tmp);
    let pool = mem_pool().await;

    let universal = env.universal_skills_dir();
    let claude = env.home_dir.join(".claude").join("skills");
    let alias_source = tmp.path().join("external-cursor-alias-root");
    let cursor = env.home_dir.join(".cursor").join("skills");
    fs::create_dir_all(&universal).unwrap();
    fs::create_dir_all(&claude).unwrap();
    fs::create_dir_all(&alias_source).unwrap();

    // 1. Shared Universal skill mounted by multiple agents
    let shared_dir = write_skill(
        &universal,
        "shared-uni",
        "---\nname: Shared Uni\ndescription: shared across universal agents\n---\n# Shared\n",
        &[("blob.bin", &[7u8; 2048])],
    );

    // 2. Skills CLI lock-managed skill
    let locked_dir = write_skill(
        &universal,
        "cli-owned",
        "---\nname: CLI Owned\ndescription: locked\n---\n# Locked\n",
        &[],
    );
    fs::write(
        env.home_dir.join(".agents").join(".skill-lock.json"),
        r#"{"version":3,"skills":{"cli-owned":{"source":"org/repo"}}}"#,
    )
    .unwrap();

    // 3. Read-only Claude plugin
    let plugin_install = tmp.path().join("plugin-ro-v1");
    let plugin_skill_dir = write_skill(
        &plugin_install.join("skills"),
        "ro-plugin-skill",
        "---\nname: RO Plugin\ndescription: plugin\n---\n# Plugin\n",
        &[],
    );
    fs::create_dir_all(env.home_dir.join(".claude").join("plugins")).unwrap();
    fs::write(
        env.home_dir.join(".claude").join("settings.json"),
        r#"{"enabledPlugins":{"ro-plug":true}}"#,
    )
    .unwrap();
    fs::write(
        env.home_dir
            .join(".claude")
            .join("plugins")
            .join("installed_plugins.json"),
        serde_json::json!({
            "plugins": {
                "ro-plug": [{
                    "scope": "user",
                    "installPath": plugin_install.to_string_lossy(),
                    "lastUpdated": "2026-10-01T00:00:00Z"
                }]
            }
        })
        .to_string(),
    )
    .unwrap();

    // 4. Parent alias: ~/.cursor/skills -> external-cursor-alias-root (distinct mount_key!)
    let alias_target_skill = write_skill(
        &alias_source,
        "alias-only-skill",
        "---\nname: Alias Only\ndescription: exposed via parent symlink\n---\n# Alias\n",
        &[],
    );
    fs::create_dir_all(cursor.parent().unwrap()).unwrap();
    create_skills_cli_directory_link(&alias_source, &cursor).unwrap();

    // 5. Pending recovery conflict on `pending-skill`
    let pending_dir = write_skill(
        &claude,
        "pending-skill",
        "---\nname: Pending Skill\ndescription: pending\n---\n# Pending\n",
        &[],
    );
    insert_fs_db_operation(
        &pool,
        NewFsDbOperation {
            id: "op-pend-sa02",
            batch_id: None,
            target_id: "local",
            target_kind: "local",
            operation_kind: "central_update",
            skill_id: "pending-skill",
            manifest_version: 1,
            manifest_json: "{}",
            old_fingerprint: None,
            new_fingerprint: None,
        },
    )
    .await
    .unwrap();

    let report = run_local_skill_audit(
        Some(&pool),
        env.clone(),
        AuditOptions {
            now_ms: Some(fixed_now_ms()),
            ..AuditOptions::default()
        },
    )
    .await
    .unwrap();

    // Multiple distinct display_keys sharing Universal mount_key -> merge into 1 item with full affected_agents
    let shared_display_keys: Vec<String> = report
        .skills
        .iter()
        .filter(|s| s.slug == "shared-uni")
        .map(|s| s.display_key.clone())
        .collect();
    assert!(shared_display_keys.len() >= 2);

    let blocked_keys: Vec<String> = [
        ("codex", "cli-owned"),
        ("claude-code", "ro-plugin-skill"),
        ("cursor", "alias-only-skill"),
        ("claude-code", "pending-skill"),
    ]
    .iter()
    .map(|(ag, slug)| {
        report
            .skills
            .iter()
            .find(|s| s.agent_id == *ag && s.slug == *slug)
            .unwrap()
            .mount_key
            .clone()
    })
    .collect();

    let mut all_selections: Vec<AuditBatchSelection> = shared_display_keys
        .iter()
        .map(AuditBatchSelection::default_action)
        .collect();
    all_selections.extend(blocked_keys.iter().map(AuditBatchSelection::default_action));

    let plan = simulate_batch_plan(&report, &all_selections);
    assert_eq!(plan.items.len(), 1);
    assert!(plan.items[0].affected_agents.contains(&"codex".to_string()));
    assert!(plan.items[0]
        .affected_agents
        .contains(&"antigravity".to_string()));
    assert_eq!(plan.blocked.len(), 4, "blocked: {:?}", plan.blocked);
    let block_codes: Vec<&str> = plan
        .blocked
        .iter()
        .map(|b| b.reason_code.as_str())
        .collect();
    assert!(block_codes.contains(&"skills_cli_managed"));
    assert!(block_codes.contains(&"read_only_plugin"));
    assert!(block_codes.contains(&"parent_alias"));
    assert!(block_codes.contains(&"pending_recovery"));

    let exec = execute_batch_plan(Some(&pool), &env, &plan).await.unwrap();
    assert_eq!(exec.succeeded_count, 1);
    assert!(!shared_dir.exists());

    // Forge batch plan bypassing simulate -> verify SERVER-SIDE hard rejection under lock!
    let make_forged = |path: &Path, slug: &str, agent: &str| {
        let sha = compute_directory_content_sha256(path).unwrap();
        AuditBatchPlanItem {
            mount_key: super::disk::canonical_mount_key(path),
            path: path.to_string_lossy().into_owned(),
            slug: slug.to_string(),
            skill_name: slug.to_string(),
            primary_agent_id: agent.to_string(),
            affected_agents: vec![agent.to_string()],
            action: AuditOptimizationAction::ArchiveAndRemove,
            physical_key: None,
            disk_bytes: 64,
            catalog_tokens: 5,
            body_tokens: 5,
            central_skill_id: None,
            repairable_central_uid: None,
            is_platform_leftover: false,
            observation_row_ids: Vec::new(),
            reason: "forged".to_string(),
            expected_fingerprint: AuditExpectedFingerprint {
                link_type: AuditLinkType::Copy,
                broken_link_kind: None,
                symlink_target: None,
                content_sha256: Some(sha),
                central_skill_id: None,
                repairable_central_uid: None,
            },
        }
    };

    let forged_protected = AuditBatchPlan {
        items: vec![
            make_forged(&locked_dir, "cli-owned", "codex"),
            make_forged(&plugin_skill_dir, "ro-plugin-skill", "claude-code"),
            make_forged(
                &cursor.join("alias-only-skill"),
                "alias-only-skill",
                "cursor",
            ),
            make_forged(&pending_dir, "pending-skill", "claude-code"),
        ],
        blocked: Vec::new(),
        removed_mount_bytes: 0,
        archive_added_bytes: 0,
        net_physical_disk_delta_bytes: 0,
        agent_catalog_deltas: Vec::new(),
    };

    let forged_exec = execute_batch_plan(Some(&pool), &env, &forged_protected)
        .await
        .unwrap();
    assert_eq!(forged_exec.succeeded_count, 0);
    assert_eq!(forged_exec.blocked_count, 4, "{:?}", forged_exec.items);
    assert!(locked_dir.join("SKILL.md").is_file());
    assert!(plugin_skill_dir.join("SKILL.md").is_file());
    assert!(alias_target_skill.join("SKILL.md").is_file());
    assert!(pending_dir.join("SKILL.md").is_file());
}

#[tokio::test]
async fn tkr02_under_lock_toctou_same_size_same_mtime_and_self_healed_link() {
    let tmp = TempDir::new().unwrap();
    let env = env_for(&tmp);
    let pool = mem_pool().await;

    let claude = env.home_dir.join(".claude").join("skills");
    let central = env.central_skills_dir();
    fs::create_dir_all(&claude).unwrap();
    fs::create_dir_all(&central).unwrap();

    // Counterexample (a): Physical copy edited externally with IDENTICAL size AND IDENTICAL mtime
    let original_md = "---\nname: Drift Guard\ndescription: version-AAAA\n---\n# Body\n";
    let mutated_md = "---\nname: Drift Guard\ndescription: version-BBBB\n---\n# Body\n";
    assert_eq!(original_md.len(), mutated_md.len());
    let copy_dir = write_skill(&claude, "drift-copy", original_md, &[]);
    let skill_md_path = copy_dir.join("SKILL.md");
    let orig_meta = fs::metadata(&skill_md_path).unwrap();
    let orig_len = orig_meta.len();
    let orig_mtime = orig_meta.modified().unwrap();

    // Counterexample (b1): CleanBrokenLink that externally self-heals
    let heal_clean_target = tmp.path().join("heal-clean-target");
    fs::create_dir_all(&heal_clean_target).unwrap();
    let heal_clean_link = claude.join("heal-clean");
    create_skills_cli_directory_link(&heal_clean_target, &heal_clean_link).unwrap();

    // Counterexample (b2): RepairBrokenLinkToCentral that externally self-heals
    write_skill(
        &central,
        "heal-repair",
        "---\nname: Heal Repair\ndescription: central\n---\n# C\n",
        &[],
    );
    let heal_repair_target = tmp.path().join("heal-repair-target");
    fs::create_dir_all(&heal_repair_target).unwrap();
    let heal_repair_link = claude.join("heal-repair");
    create_skills_cli_directory_link(&heal_repair_target, &heal_repair_link).unwrap();

    let report = run_local_skill_audit(
        Some(&pool),
        env.clone(),
        AuditOptions {
            now_ms: Some(fixed_now_ms()),
            ..AuditOptions::default()
        },
    )
    .await
    .unwrap();

    let mount_keys: Vec<String> = ["drift-copy", "heal-clean", "heal-repair"]
        .iter()
        .map(|slug| {
            report
                .skills
                .iter()
                .find(|s| s.slug == *slug)
                .unwrap()
                .mount_key
                .clone()
        })
        .collect();
    let plan = simulate_batch_plan_for_mounts(&report, &mount_keys);
    assert_eq!(plan.items.len(), 3);

    // Mutate (a) keeping identical byte length and identical mtime
    fs::write(&skill_md_path, mutated_md).unwrap();
    File::options()
        .write(true)
        .open(&skill_md_path)
        .unwrap()
        .set_modified(orig_mtime)
        .unwrap();
    let after_meta = fs::metadata(&skill_md_path).unwrap();
    assert_eq!(after_meta.len(), orig_len);
    assert_eq!(after_meta.modified().unwrap(), orig_mtime);

    // Self-heal (b1) and (b2)
    fs::write(
        heal_clean_target.join("SKILL.md"),
        "---\nname: Healed Clean\ndescription: restored externally\n---\n# Healed\n",
    )
    .unwrap();
    fs::write(
        heal_repair_target.join("SKILL.md"),
        "---\nname: Healed Repair\ndescription: restored externally\n---\n# Healed\n",
    )
    .unwrap();

    let exec = execute_batch_plan(Some(&pool), &env, &plan).await.unwrap();
    assert_eq!(exec.succeeded_count, 0);
    assert_eq!(exec.skipped_drift_count, 3, "{:?}", exec.items);
    assert!(exec
        .items
        .iter()
        .all(|item| item.status == AuditExecutionStatus::SkippedDrift));
    assert_eq!(fs::read_to_string(&skill_md_path).unwrap(), mutated_md);
    assert!(list_archives(&env).unwrap().is_empty());
    let (_, clean_now) = inspect_link_kind_and_target(&heal_clean_link).unwrap();
    assert!(crate::paths::paths_equivalent(
        &clean_now,
        &heal_clean_target
    ));
    let (_, repair_now) = inspect_link_kind_and_target(&heal_repair_link).unwrap();
    assert!(crate::paths::paths_equivalent(
        &repair_now,
        &heal_repair_target
    ));
}

#[tokio::test]
async fn tkr15_deduplicate_fault_rollback_and_net_delta_simulation() {
    let tmp = TempDir::new().unwrap();
    let env = env_for(&tmp);
    let pool = mem_pool().await;

    let claude = env.home_dir.join(".claude").join("skills");
    let ag_cfg = env.home_dir.join(".gemini").join("config").join("skills");
    let universal = env.universal_skills_dir();
    let central = env.central_skills_dir();
    for d in [&claude, &ag_cfg, &universal, &central] {
        fs::create_dir_all(d).unwrap();
    }

    // 1. Central-identical copy for DeduplicateToSymlink
    let central_dedup = write_skill(
        &central,
        "dedup-skill",
        "---\nname: Dedup Skill\ndescription: identical copy\n---\n# Dedup\n",
        &[("payload.bin", &[9u8; 4096])],
    );
    upsert_skill(&pool, &central_skill_row("dedup-skill", &central))
        .await
        .unwrap();
    let claude_dedup = write_skill(
        &claude,
        "dedup-skill",
        "---\nname: Dedup Skill\ndescription: identical copy\n---\n# Dedup\n",
        &[("payload.bin", &[9u8; 4096])],
    );
    let dedup_sha = compute_directory_content_sha256(&claude_dedup).unwrap();

    // 2. Central-backed symlink for UnlinkCentralBacked + DB cleanup
    let central_linked = write_skill(
        &central,
        "linked-central",
        "---\nname: Linked Central\ndescription: symlinked\n---\n# Linked\n",
        &[("big.bin", &[3u8; 2048])],
    );
    upsert_skill(&pool, &central_skill_row("linked-central", &central))
        .await
        .unwrap();
    let claude_link = claude.join("linked-central");
    create_skills_cli_directory_link(&central_linked, &claude_link).unwrap();
    upsert_skill_installation(
        &pool,
        &SkillInstallation {
            skill_id: "linked-central".to_string(),
            agent_id: "claude-code".to_string(),
            installed_path: claude_link.to_string_lossy().into_owned(),
            link_type: "symlink".to_string(),
            symlink_target: Some(central_linked.to_string_lossy().into_owned()),
            created_at: "2026-09-01T00:00:00Z".to_string(),
        },
    )
    .await
    .unwrap();
    upsert_agent_skill_observation(
        &pool,
        &AgentSkillObservation {
            row_id: "obs-linked-1".to_string(),
            agent_id: "claude-code".to_string(),
            skill_id: "linked-central".to_string(),
            name: "Linked Central".to_string(),
            description: Some("symlinked".to_string()),
            file_path: claude_link.join("SKILL.md").to_string_lossy().into_owned(),
            dir_path: claude_link.to_string_lossy().into_owned(),
            source_kind: "user".to_string(),
            source_root: claude.to_string_lossy().into_owned(),
            link_type: "symlink".to_string(),
            symlink_target: Some(central_linked.to_string_lossy().into_owned()),
            is_read_only: false,
            scanned_at: "2026-09-01T00:00:00Z".to_string(),
            fs_created_at: None,
            fs_updated_at: None,
        },
    )
    .await
    .unwrap();

    // 3. Repairable broken link under Claude -> positive +N catalog delta
    write_skill(
        &central,
        "broken-positive",
        "---\nname: Broken Positive\ndescription: repairing this adds catalog tokens back into claude\n---\n# Body\n",
        &[],
    );
    upsert_skill(&pool, &central_skill_row("broken-positive", &central))
        .await
        .unwrap();
    let missing_dir = tmp.path().join("broken-old");
    fs::create_dir_all(&missing_dir).unwrap();
    create_skills_cli_directory_link(&missing_dir, &claude.join("broken-positive")).unwrap();
    fs::remove_dir_all(&missing_dir).unwrap();

    // 4. Antigravity firstWins collision: removing short winner re-activates shadowed long peer
    write_skill(
        &ag_cfg,
        "shadow-pair",
        "---\nname: Short\ndescription: hi\n---\n# W\n",
        &[("w.bin", &[1u8; 1024])],
    );
    write_skill(
        &universal,
        "shadow-pair",
        &format!(
            "---\nname: Long Peer\ndescription: {}\n---\n# L\n",
            "reactivated ".repeat(30)
        ),
        &[],
    );

    let report = run_local_skill_audit(
        Some(&pool),
        env.clone(),
        AuditOptions {
            now_ms: Some(fixed_now_ms()),
            ..AuditOptions::default()
        },
    )
    .await
    .unwrap();

    // (a) DeduplicateToSymlink net physical delta
    let dedup_item = report
        .skills
        .iter()
        .find(|s| s.slug == "dedup-skill")
        .unwrap();
    let dedup_plan = simulate_batch_plan(
        &report,
        &[AuditBatchSelection::with_action(
            dedup_item.mount_key.clone(),
            AuditOptimizationAction::DeduplicateToSymlink,
        )],
    );
    assert_eq!(
        dedup_plan.items[0].action,
        AuditOptimizationAction::DeduplicateToSymlink
    );
    assert_eq!(dedup_plan.removed_mount_bytes, dedup_item.disk_bytes);
    assert_eq!(dedup_plan.archive_added_bytes, 0);
    assert_eq!(
        dedup_plan.net_physical_disk_delta_bytes,
        -(dedup_item.disk_bytes as i64)
    );

    // (b) RepairBrokenLinkToCentral positive +N catalog delta
    let broken_item = report
        .skills
        .iter()
        .find(|s| s.slug == "broken-positive")
        .unwrap();
    let repair_plan =
        simulate_batch_plan_for_mounts(&report, std::slice::from_ref(&broken_item.mount_key));
    let claude_delta = repair_plan
        .agent_catalog_deltas
        .iter()
        .find(|d| d.agent_id == "claude-code")
        .unwrap();
    assert!(claude_delta.net_catalog_tokens_delta > 0);
    assert_eq!(repair_plan.net_physical_disk_delta_bytes, 0);

    // (c) Removing firstWins winner re-activates shadowed peer + net 0 archive physical delta
    let ag_winner = report
        .skills
        .iter()
        .find(|s| s.agent_id == "antigravity" && s.slug == "shadow-pair" && s.shadowed_by.is_none())
        .unwrap();
    let ag_shadowed = report
        .skills
        .iter()
        .find(|s| s.agent_id == "antigravity" && s.slug == "shadow-pair" && s.shadowed_by.is_some())
        .unwrap();
    let shadow_plan =
        simulate_batch_plan_for_mounts(&report, std::slice::from_ref(&ag_winner.mount_key));
    assert_eq!(shadow_plan.removed_mount_bytes, ag_winner.disk_bytes);
    assert_eq!(shadow_plan.archive_added_bytes, ag_winner.disk_bytes);
    assert_eq!(shadow_plan.net_physical_disk_delta_bytes, 0);
    let ag_delta = shadow_plan
        .agent_catalog_deltas
        .iter()
        .find(|d| d.agent_id == "antigravity")
        .unwrap();
    assert_eq!(
        ag_delta.net_catalog_tokens_delta,
        ag_shadowed.raw_catalog_tokens.unwrap() - ag_winner.effective_catalog_tokens
    );
    assert!(ag_delta.net_catalog_tokens_delta > 0);

    // Fault-injected DeduplicateToSymlink rolls back original directory losslessly
    set_create_fault_after_dir(true);
    let failed_exec = execute_batch_plan(Some(&pool), &env, &dedup_plan)
        .await
        .unwrap();
    set_create_fault_after_dir(false);
    assert_eq!(failed_exec.succeeded_count, 0);
    assert_eq!(failed_exec.failed_count, 1);
    assert!(!is_reparse_or_symlink(
        &fs::symlink_metadata(&claude_dedup).unwrap()
    ));
    assert_eq!(
        compute_directory_content_sha256(&claude_dedup).unwrap(),
        dedup_sha
    );
    for entry in fs::read_dir(&claude).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        assert!(!name.starts_with(".skillport-audit-"));
    }

    // Clean DeduplicateToSymlink succeeds
    let ok_exec = execute_batch_plan(Some(&pool), &env, &dedup_plan)
        .await
        .unwrap();
    assert_eq!(ok_exec.succeeded_count, 1);
    assert!(is_reparse_or_symlink(
        &fs::symlink_metadata(&claude_dedup).unwrap()
    ));
    let (_, link_target) = inspect_link_kind_and_target(&claude_dedup).unwrap();
    assert!(crate::paths::paths_equivalent(&link_target, &central_dedup));
    assert_eq!(
        compute_directory_content_sha256(&central_dedup).unwrap(),
        dedup_sha
    );

    // UnlinkCentralBacked removes symlink + DB rows while keeping Central intact
    let linked_item = report
        .skills
        .iter()
        .find(|s| s.slug == "linked-central")
        .unwrap();
    let unlink_plan =
        simulate_batch_plan_for_mounts(&report, std::slice::from_ref(&linked_item.mount_key));
    assert_eq!(
        unlink_plan.items[0].action,
        AuditOptimizationAction::UnlinkCentralBacked
    );
    assert_eq!(unlink_plan.removed_mount_bytes, 0);
    let unlink_exec = execute_batch_plan(Some(&pool), &env, &unlink_plan)
        .await
        .unwrap();
    assert_eq!(unlink_exec.succeeded_count, 1);
    assert!(fs::symlink_metadata(&claude_link).is_err());
    assert!(central_linked.join("SKILL.md").is_file());
    assert!(get_skill_installations(&pool, "linked-central")
        .await
        .unwrap()
        .is_empty());
    assert!(get_agent_skill_observations(&pool, "claude-code")
        .await
        .unwrap()
        .is_empty());
}
