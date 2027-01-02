//! Additional regression tests for Skills CLI broken-link ownership,
//! fail-closed corrupt `.skill-lock.json` handling, non-Central deduplication
//! net disk deltas, `ensure_centralized` integration, and safe error messages.

use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::*;
use crate::db::repos::skills_repo::{get_skill_by_id, upsert_skill};
use crate::services::installation::directory_link::{
    create_skills_cli_directory_link, is_reparse_or_symlink, set_create_fault_after_dir,
};
use crate::test_support::mem_pool;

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
async fn skills_cli_broken_link_is_blocked_in_scan_and_corrupt_lock_fails_closed() {
    let tmp = TempDir::new().unwrap();
    let env = env_for(&tmp);
    let pool = mem_pool().await;

    let universal = env.universal_skills_dir();
    let claude = env.home_dir.join(".claude").join("skills");
    fs::create_dir_all(&universal).unwrap();
    fs::create_dir_all(&claude).unwrap();

    // 1. Broken link owned by `.skill-lock.json`
    let missing_uni_target = universal.join("cli-broken-skill");
    fs::create_dir_all(&missing_uni_target).unwrap();
    let claude_broken = claude.join("cli-broken-skill");
    create_skills_cli_directory_link(&missing_uni_target, &claude_broken).unwrap();
    fs::remove_dir_all(&missing_uni_target).unwrap();

    let lock_path = env
        .home_dir
        .join(crate::paths::UNIVERSAL_AGENTS_DIR_NAME)
        .join(".skill-lock.json");
    fs::write(
        &lock_path,
        r#"{"version":3,"skills":{"cli-broken-skill":{"source":"org/repo"}}}"#,
    )
    .unwrap();

    // Also create a writable ordinary skill under Claude for the fail-closed corrupt lock check
    let writable_dir = write_skill(
        &claude,
        "writable-local",
        "---\nname: Writable Local\ndescription: ordinary local skill\n---\n# Body\n",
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

    let broken = report
        .skills
        .iter()
        .find(|s| s.agent_id == "claude-code" && s.slug == "cli-broken-skill")
        .expect("broken link must be scanned");
    assert_eq!(broken.link_type, AuditLinkType::BrokenLink);
    assert_eq!(broken.ownership, SkillOwnership::SkillsCliManaged);
    assert!(!broken.writable);
    assert_eq!(
        broken.write_block_reason.as_deref(),
        Some("skills_cli_managed")
    );

    // Build a valid plan for `writable-local` while `.skill-lock.json` is valid
    let writable_item = report
        .skills
        .iter()
        .find(|s| s.agent_id == "claude-code" && s.slug == "writable-local")
        .expect("writable skill scanned");
    assert!(writable_item.writable);
    let plan =
        simulate_batch_plan_for_mounts(&report, std::slice::from_ref(&writable_item.mount_key));
    assert_eq!(plan.items.len(), 1);

    // Corrupt `.skill-lock.json` BEFORE execution -> must fail closed and refuse mutation!
    fs::write(&lock_path, "{corrupt-json").unwrap();
    let exec = execute_batch_plan(Some(&pool), &env, &plan).await.unwrap();
    assert_eq!(exec.succeeded_count, 0);
    assert_eq!(exec.blocked_count, 1, "{:?}", exec.items);
    assert_eq!(exec.items[0].status, AuditExecutionStatus::Blocked);
    assert_eq!(
        exec.items[0].reason_code.as_deref(),
        Some("skills_cli_lock_unreadable")
    );
    assert!(
        writable_dir.join("SKILL.md").is_file(),
        "corrupt .skill-lock.json must block writes fail-closed"
    );
}

#[tokio::test]
async fn non_central_deduplicate_exact_net_delta_uses_ensure_centralized_and_sanitizes_errors() {
    let tmp = TempDir::new().unwrap();
    let env = env_for(&tmp);
    let pool = mem_pool().await;

    let claude = env.home_dir.join(".claude").join("skills");
    let codex = env.home_dir.join(".codex").join("skills");
    let central = env.central_skills_dir();
    for d in [&claude, &codex, &central] {
        fs::create_dir_all(d).unwrap();
    }

    let md = "---\nname: Non Central Dup\ndescription: parsed description preserved\n---\n# Body\n";
    let payload = &[5u8; 4096];
    let claude_copy = write_skill(&claude, "non-central-dup", md, &[("data.bin", payload)]);
    let codex_copy = write_skill(&codex, "non-central-dup", md, &[("data.bin", payload)]);

    // Seed an existing non-central DB row with a persisted `uid` to verify `ensure_centralized` preserves it
    let persisted_uid = "persisted-uid-non-central-999";
    upsert_skill(
        &pool,
        &crate::db::Skill {
            id: "non-central-dup".to_string(),
            uid: persisted_uid.to_string(),
            name: "Non Central Dup".to_string(),
            description: Some("parsed description preserved".to_string()),
            file_path: claude_copy.join("SKILL.md").to_string_lossy().into_owned(),
            canonical_path: None,
            is_central: false,
            source: Some("local".to_string()),
            content: Some(md.to_string()),
            scanned_at: "2026-09-01T00:00:00Z".to_string(),
            fs_created_at: None,
            fs_updated_at: None,
        },
    )
    .await
    .unwrap();

    // Also create a brand-new untracked non-Central copy to verify full seed + Central rollback on fault
    let untracked_copy = write_skill(
        &claude,
        "untracked-seed-dup",
        "---\nname: Untracked Seed\ndescription: brand new skill\n---\n# Body\n",
        &[("blob.bin", &[2u8; 2048])],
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

    let untracked_item = report
        .skills
        .iter()
        .find(|s| s.agent_id == "claude-code" && s.slug == "untracked-seed-dup")
        .unwrap();
    let untracked_plan = simulate_batch_plan(
        &report,
        &[AuditBatchSelection::with_action(
            untracked_item.mount_key.clone(),
            AuditOptimizationAction::DeduplicateToSymlink,
        )],
    );
    assert_eq!(untracked_plan.net_physical_disk_delta_bytes, 0);

    // Fault-injected failure on untracked skill rolls back BOTH Central dir AND seeded DB row
    // AND emits a safe message free of host temp/home paths!
    set_create_fault_after_dir(true);
    let fault_exec = execute_batch_plan(Some(&pool), &env, &untracked_plan)
        .await
        .unwrap();
    set_create_fault_after_dir(false);
    assert_eq!(fault_exec.failed_count, 1);
    let err_msg = &fault_exec.items[0].message;
    let home_str = env.home_dir.to_string_lossy();
    assert!(
        !err_msg.contains(home_str.as_ref())
            && !err_msg.contains(&tmp.path().to_string_lossy().to_string()),
        "raw OS/host path leaked into AuditExecutionItemResult.message: {err_msg}"
    );
    assert!(!central.join("untracked-seed-dup").exists());
    assert!(untracked_copy.join("SKILL.md").is_file());
    assert!(
        get_skill_by_id(&pool, "untracked-seed-dup")
            .await
            .unwrap()
            .is_none(),
        "seeded DB row must be rolled back on link failure"
    );

    let claude_item = report
        .skills
        .iter()
        .find(|s| s.agent_id == "claude-code" && s.slug == "non-central-dup")
        .unwrap();
    let codex_item = report
        .skills
        .iter()
        .find(|s| s.agent_id == "codex" && s.slug == "non-central-dup")
        .unwrap();
    assert!(!claude_item.central_backed);
    assert!(!codex_item.central_backed);

    // Single non-Central copy -> creating Central copy cancels out removed copy -> net disk delta == 0!
    let single_plan = simulate_batch_plan(
        &report,
        &[AuditBatchSelection::with_action(
            claude_item.mount_key.clone(),
            AuditOptimizationAction::DeduplicateToSymlink,
        )],
    );
    assert_eq!(single_plan.items.len(), 1);
    assert_eq!(single_plan.removed_mount_bytes, claude_item.disk_bytes);
    assert_eq!(single_plan.archive_added_bytes, 0);
    assert_eq!(
        single_plan.net_physical_disk_delta_bytes, 0,
        "centralizing a single non-Central copy must report 0 net physical disk change"
    );

    // Two independent non-Central copies of the same slug -> 1 Central copy created, 2 removed -> net = -disk_bytes!
    let pair_plan = simulate_batch_plan(
        &report,
        &[
            AuditBatchSelection::with_action(
                claude_item.mount_key.clone(),
                AuditOptimizationAction::DeduplicateToSymlink,
            ),
            AuditBatchSelection::with_action(
                codex_item.mount_key.clone(),
                AuditOptimizationAction::DeduplicateToSymlink,
            ),
        ],
    );
    assert_eq!(pair_plan.items.len(), 2);
    assert_eq!(
        pair_plan.removed_mount_bytes,
        claude_item.disk_bytes + codex_item.disk_bytes
    );
    assert_eq!(
        pair_plan.net_physical_disk_delta_bytes,
        -(codex_item.disk_bytes as i64),
        "deduplicating two non-Central copies onto one Central copy must save one copy's bytes"
    );

    // Fault on pre-existing tracked row restores agent copy and keeps committed Central + DB consistent!
    set_create_fault_after_dir(true);
    let tracked_fault = execute_batch_plan(Some(&pool), &env, &single_plan)
        .await
        .unwrap();
    set_create_fault_after_dir(false);
    assert_eq!(tracked_fault.failed_count, 1);
    assert!(!is_reparse_or_symlink(
        &fs::symlink_metadata(&claude_copy).unwrap()
    ));
    assert!(central.join("non-central-dup").join("SKILL.md").is_file());
    let row_after_fault = get_skill_by_id(&pool, "non-central-dup")
        .await
        .unwrap()
        .unwrap();
    assert!(row_after_fault.is_central);
    assert_eq!(row_after_fault.uid, persisted_uid);

    // Clean execution of BOTH copies now links both slots to the Central copy while preserving `persisted_uid`!
    let ok_exec = execute_batch_plan(Some(&pool), &env, &pair_plan)
        .await
        .unwrap();
    assert_eq!(ok_exec.succeeded_count, 2, "{:?}", ok_exec.items);
    let central_row = get_skill_by_id(&pool, "non-central-dup")
        .await
        .unwrap()
        .expect("centralized row persisted");
    assert!(central_row.is_central);
    assert_eq!(central_row.uid, persisted_uid);
    assert_eq!(
        central_row.description.as_deref(),
        Some("parsed description preserved")
    );
    assert!(is_reparse_or_symlink(
        &fs::symlink_metadata(&claude_copy).unwrap()
    ));
    assert!(is_reparse_or_symlink(
        &fs::symlink_metadata(&codex_copy).unwrap()
    ));
}
