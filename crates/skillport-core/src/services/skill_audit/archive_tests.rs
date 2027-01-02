//! Mandatory TDD behavioral tests for SA-02 (TKR-01 & TKR-12):
//! - TKR-01: Mandatory ArchiveAndRemove for non-Central copies, Central-diverged
//!   copies, and physical Platform leftovers; manifest.json integrity; byte-for-byte
//!   restore; DestinationExists guard; OS Recycle Bin / Trash removal & forbidden paths.
//! - TKR-12: Broken-link matrix (RepairBrokenLinkToCentral vs CleanBrokenLink
//!   preserving existing target dir files 100%, UnreadableEntry & Unknown blocked).

use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::*;
use crate::db::repos::installations_repo::upsert_skill_installation;
use crate::db::repos::observations_repo::upsert_agent_skill_observation;
use crate::db::repos::skills_repo::upsert_skill;
use crate::db::{AgentSkillObservation, SkillInstallation};
use crate::services::installation::directory_link::{
    create_skills_cli_directory_link, inspect_link_kind_and_target,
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
async fn tkr01_archive_and_remove_restore_conflict_and_trash() {
    let tmp = TempDir::new().unwrap();
    let env = env_for(&tmp);
    let pool = mem_pool().await;

    let claude = env.home_dir.join(".claude").join("skills");
    let central = env.central_skills_dir();
    fs::create_dir_all(&claude).unwrap();
    fs::create_dir_all(&central).unwrap();

    // 1. Non-Central independent physical copy
    let indie_dir = write_skill(
        &claude,
        "indie-copy",
        "---\nname: Indie Copy\ndescription: standalone local skill\n---\n# Indie Body\n",
        &[("assets/data.bin", b"indie-binary-payload")],
    );
    let indie_sha = compute_directory_content_sha256(&indie_dir).unwrap();

    // 2. Central-diverged physical copy
    write_skill(
        &central,
        "diverged-skill",
        "---\nname: Diverged Skill\ndescription: central version\n---\n# Central\n",
        &[],
    );
    upsert_skill(&pool, &central_skill_row("diverged-skill", &central))
        .await
        .unwrap();
    let diverged_dir = write_skill(
        &claude,
        "diverged-skill",
        "---\nname: Diverged Skill\ndescription: locally modified version\n---\n# Local Edits\n",
        &[("notes.md", b"unsaved local edits")],
    );
    let diverged_sha = compute_directory_content_sha256(&diverged_dir).unwrap();

    // 3. Physical Platform leftover (non-central skill row + installation + observation)
    let leftover_dir = write_skill(
        &claude,
        "platform-leftover",
        "---\nname: Platform Leftover\ndescription: central was deleted\n---\n# Leftover Body\n",
        &[("keep.txt", b"precious leftover bytes")],
    );
    let leftover_sha = compute_directory_content_sha256(&leftover_dir).unwrap();
    let mut leftover_skill_row = central_skill_row("platform-leftover", &claude);
    leftover_skill_row.is_central = false;
    leftover_skill_row.canonical_path = None;
    leftover_skill_row.file_path = leftover_dir.join("SKILL.md").to_string_lossy().into_owned();
    upsert_skill(&pool, &leftover_skill_row).await.unwrap();
    upsert_skill_installation(
        &pool,
        &SkillInstallation {
            skill_id: "platform-leftover".to_string(),
            agent_id: "claude-code".to_string(),
            installed_path: leftover_dir.to_string_lossy().into_owned(),
            link_type: "copy".to_string(),
            symlink_target: None,
            created_at: "2026-09-01T00:00:00Z".to_string(),
        },
    )
    .await
    .unwrap();
    upsert_agent_skill_observation(
        &pool,
        &AgentSkillObservation {
            row_id: "obs-leftover-1".to_string(),
            agent_id: "claude-code".to_string(),
            skill_id: "platform-leftover".to_string(),
            name: "Platform Leftover".to_string(),
            description: Some("central was deleted".to_string()),
            file_path: leftover_dir.join("SKILL.md").to_string_lossy().into_owned(),
            dir_path: leftover_dir.to_string_lossy().into_owned(),
            source_kind: "user".to_string(),
            source_root: claude.to_string_lossy().into_owned(),
            link_type: "copy".to_string(),
            symlink_target: None,
            is_read_only: false,
            scanned_at: "2026-09-01T00:00:00Z".to_string(),
            fs_created_at: None,
            fs_updated_at: None,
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

    assert!(
        report
            .skills
            .iter()
            .find(|s| s.slug == "platform-leftover")
            .unwrap()
            .is_platform_leftover
    );

    let mount_keys: Vec<String> = ["indie-copy", "diverged-skill", "platform-leftover"]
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
    assert!(plan.blocked.is_empty(), "blocked: {:?}", plan.blocked);
    assert_eq!(plan.items.len(), 3);
    for item in &plan.items {
        assert_eq!(item.action, AuditOptimizationAction::ArchiveAndRemove);
    }

    let exec = execute_batch_plan(Some(&pool), &env, &plan).await.unwrap();
    assert_eq!(exec.succeeded_count, 3);
    assert_eq!(exec.failed_count, 0);
    assert!(!indie_dir.exists());
    assert!(!diverged_dir.exists());
    assert!(!leftover_dir.exists());
    assert!(central.join("diverged-skill").join("SKILL.md").is_file());

    // Verify archive directory & manifest.json fields
    let archives = list_archives(&env).unwrap();
    assert_eq!(archives.len(), 3);
    for rec in &archives {
        assert!(rec.payload_exists);
        let arch_path = PathBuf::from(&rec.archive_dir);
        assert!(arch_path.starts_with(env.archive_skills_dir()));
        let manifest_raw = fs::read_to_string(arch_path.join("manifest.json")).unwrap();
        let manifest_json: serde_json::Value = serde_json::from_str(&manifest_raw).unwrap();
        for key in [
            "schema_version",
            "archive_id",
            "archived_at_ms",
            "mount_key",
            "affected_agents",
            "skill_id",
            "skill_name",
            "original_path",
            "original_link_type",
            "reason",
            "content_sha256",
            "byte_size",
            "catalog_tokens",
            "body_tokens",
        ] {
            assert!(
                manifest_json.get(key).is_some(),
                "manifest.json missing key `{key}`"
            );
        }
        assert!(rec
            .manifest
            .affected_agents
            .contains(&"claude-code".to_string()));
    }

    // Restore indie-copy byte-for-byte
    let indie_arch = archives
        .iter()
        .find(|r| r.manifest.skill_id == "indie-copy")
        .unwrap();
    assert_eq!(indie_arch.manifest.content_sha256, indie_sha);
    let restored = restore_archive(&env, &indie_arch.manifest.archive_id).unwrap();
    assert_eq!(restored.content_sha256, indie_sha);
    assert_eq!(
        compute_directory_content_sha256(&indie_dir).unwrap(),
        indie_sha
    );
    assert!(!Path::new(&indie_arch.archive_dir).exists());

    // Refuse overwrite when destination exists
    let diverged_arch = archives
        .iter()
        .find(|r| r.manifest.skill_id == "diverged-skill")
        .unwrap();
    assert_eq!(diverged_arch.manifest.content_sha256, diverged_sha);
    fs::create_dir_all(&diverged_dir).unwrap();
    fs::write(diverged_dir.join("NEW.txt"), b"do not overwrite").unwrap();
    let err = restore_archive(&env, &diverged_arch.manifest.archive_id).unwrap_err();
    assert!(matches!(err, SkillAuditError::DestinationExists(_)));
    assert_eq!(
        fs::read(diverged_dir.join("NEW.txt")).unwrap(),
        b"do not overwrite"
    );
    assert!(Path::new(&diverged_arch.archive_dir).exists());

    // Restore leftover byte-for-byte
    let leftover_arch = archives
        .iter()
        .find(|r| r.manifest.skill_id == "platform-leftover")
        .unwrap();
    assert_eq!(leftover_arch.manifest.content_sha256, leftover_sha);
    restore_archive(&env, &leftover_arch.manifest.archive_id).unwrap();
    assert_eq!(
        compute_directory_content_sha256(&leftover_dir).unwrap(),
        leftover_sha
    );

    // Forbidden / traversal archive IDs rejected
    for bad_id in ["", "..", "../skills", "a/b", r"a\b", "."] {
        let err = trash_archive(&env, bad_id).unwrap_err();
        assert!(matches!(
            err,
            SkillAuditError::InvalidArchiveId(_) | SkillAuditError::UnsafePath(_)
        ));
    }

    // Valid trash removes the archive folder cleanly via OS Recycle Bin / Trash
    trash_archive(&env, &diverged_arch.manifest.archive_id).unwrap();
    assert!(!Path::new(&diverged_arch.archive_dir).exists());
    assert!(list_archives(&env).unwrap().is_empty());
}

#[tokio::test]
async fn tkr12_broken_link_matrix_preserves_target_files_and_rejects_unreadable() {
    let tmp = TempDir::new().unwrap();
    let env = env_for(&tmp);
    let pool = mem_pool().await;

    let claude = env.home_dir.join(".claude").join("skills");
    let central = env.central_skills_dir();
    fs::create_dir_all(&claude).unwrap();
    fs::create_dir_all(&central).unwrap();

    // Central valid skill for repairable broken link
    let central_target = write_skill(
        &central,
        "repairable-skill",
        "---\nname: Repairable Skill\ndescription: valid central target\n---\n# Central Body\n",
        &[],
    );
    upsert_skill(&pool, &central_skill_row("repairable-skill", &central))
        .await
        .unwrap();

    // 1. Repairable dangling link
    let old_dead = tmp.path().join("old-central").join("repairable-skill");
    fs::create_dir_all(&old_dead).unwrap();
    let repair_link = claude.join("repairable-skill");
    create_skills_cli_directory_link(&old_dead, &repair_link).unwrap();
    fs::remove_dir_all(&old_dead).unwrap();

    // 2. Unrepairable dangling link
    let orphan_dead = tmp.path().join("gone-forever");
    fs::create_dir_all(&orphan_dead).unwrap();
    let dangling_link = claude.join("orphan-dangling");
    create_skills_cli_directory_link(&orphan_dead, &dangling_link).unwrap();
    fs::remove_dir_all(&orphan_dead).unwrap();

    // 3. Unrepairable link pointing to existing dir lacking SKILL.md (must preserve files 100%)
    let existing_no_md = tmp.path().join("user-data-folder");
    fs::create_dir_all(existing_no_md.join("sub")).unwrap();
    fs::write(existing_no_md.join("keep-me.txt"), b"critical user file").unwrap();
    fs::write(
        existing_no_md.join("sub").join("nested.bin"),
        b"nested bytes",
    )
    .unwrap();
    let missing_md_link = claude.join("points-to-user-dir");
    create_skills_cli_directory_link(&existing_no_md, &missing_md_link).unwrap();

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

    let mk_repair = report
        .skills
        .iter()
        .find(|s| s.slug == "repairable-skill")
        .unwrap()
        .mount_key
        .clone();
    let mk_dangling = report
        .skills
        .iter()
        .find(|s| s.slug == "orphan-dangling")
        .unwrap()
        .mount_key
        .clone();
    let mk_missing_md = report
        .skills
        .iter()
        .find(|s| s.slug == "points-to-user-dir")
        .unwrap()
        .mount_key
        .clone();

    let plan = simulate_batch_plan_for_mounts(
        &report,
        &[
            mk_repair.clone(),
            mk_dangling.clone(),
            mk_missing_md.clone(),
        ],
    );
    assert!(plan.blocked.is_empty());
    assert_eq!(
        plan.items
            .iter()
            .find(|i| i.mount_key == mk_repair)
            .unwrap()
            .action,
        AuditOptimizationAction::RepairBrokenLinkToCentral
    );
    assert_eq!(
        plan.items
            .iter()
            .find(|i| i.mount_key == mk_dangling)
            .unwrap()
            .action,
        AuditOptimizationAction::CleanBrokenLink
    );
    assert_eq!(
        plan.items
            .iter()
            .find(|i| i.mount_key == mk_missing_md)
            .unwrap()
            .action,
        AuditOptimizationAction::CleanBrokenLink
    );

    let exec = execute_batch_plan(Some(&pool), &env, &plan).await.unwrap();
    assert_eq!(exec.succeeded_count, 3);

    let (_, resolved_target) = inspect_link_kind_and_target(&repair_link).unwrap();
    assert!(crate::paths::paths_equivalent(
        &resolved_target,
        &central_target
    ));
    assert!(repair_link.join("SKILL.md").is_file());
    assert!(fs::symlink_metadata(&dangling_link).is_err());
    assert!(fs::symlink_metadata(&missing_md_link).is_err());
    assert_eq!(
        fs::read(existing_no_md.join("keep-me.txt")).unwrap(),
        b"critical user file"
    );
    assert_eq!(
        fs::read(existing_no_md.join("sub").join("nested.bin")).unwrap(),
        b"nested bytes"
    );

    // 4. UnreadableEntry & Unknown ownership rejected server-side
    let unknown_dir = write_skill(
        &tmp.path().join("outside-unknown-root"),
        "rogue",
        "---\nname: Rogue\ndescription: outside roots\n---\n# Rogue\n",
        &[],
    );
    let unknown_sha = compute_directory_content_sha256(&unknown_dir).unwrap();
    fs::write(claude.join("not-a-dir-file"), b"regular file").unwrap();

    let forged_plan = AuditBatchPlan {
        items: vec![
            AuditBatchPlanItem {
                mount_key: "forged-unknown".to_string(),
                path: unknown_dir.to_string_lossy().into_owned(),
                slug: "rogue".to_string(),
                skill_name: "Rogue".to_string(),
                primary_agent_id: "claude-code".to_string(),
                affected_agents: vec!["claude-code".to_string()],
                action: AuditOptimizationAction::ArchiveAndRemove,
                physical_key: None,
                disk_bytes: 64,
                catalog_tokens: 5,
                body_tokens: 5,
                central_skill_id: None,
                repairable_central_uid: None,
                is_platform_leftover: false,
                observation_row_ids: Vec::new(),
                reason: "forged unknown root".to_string(),
                expected_fingerprint: AuditExpectedFingerprint {
                    link_type: AuditLinkType::Copy,
                    broken_link_kind: None,
                    symlink_target: None,
                    content_sha256: Some(unknown_sha),
                    central_skill_id: None,
                    repairable_central_uid: None,
                },
            },
            AuditBatchPlanItem {
                mount_key: "forged-unreadable".to_string(),
                path: claude.join("not-a-dir-file").to_string_lossy().into_owned(),
                slug: "not-a-dir-file".to_string(),
                skill_name: "not-a-dir-file".to_string(),
                primary_agent_id: "claude-code".to_string(),
                affected_agents: vec!["claude-code".to_string()],
                action: AuditOptimizationAction::CleanBrokenLink,
                physical_key: None,
                disk_bytes: 0,
                catalog_tokens: 0,
                body_tokens: 0,
                central_skill_id: None,
                repairable_central_uid: None,
                is_platform_leftover: false,
                observation_row_ids: Vec::new(),
                reason: "forged unreadable".to_string(),
                expected_fingerprint: AuditExpectedFingerprint {
                    link_type: AuditLinkType::UnreadableEntry,
                    broken_link_kind: Some(BrokenLinkKind::UnreadableEntry),
                    symlink_target: None,
                    content_sha256: None,
                    central_skill_id: None,
                    repairable_central_uid: None,
                },
            },
        ],
        blocked: Vec::new(),
        removed_mount_bytes: 0,
        archive_added_bytes: 0,
        net_physical_disk_delta_bytes: 0,
        agent_catalog_deltas: Vec::new(),
    };

    let forged_exec = execute_batch_plan(Some(&pool), &env, &forged_plan)
        .await
        .unwrap();
    assert_eq!(forged_exec.succeeded_count, 0);
    assert_eq!(forged_exec.blocked_count, 2);
    assert!(unknown_dir.join("SKILL.md").is_file());
    assert!(claude.join("not-a-dir-file").is_file());
}
