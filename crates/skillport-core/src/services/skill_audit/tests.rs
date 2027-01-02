use std::fs;
use std::path::Path;

use tempfile::TempDir;

use super::*;
use crate::db::repos::agents_repo::insert_custom_agent;
use crate::db::repos::fs_db_operations_repo::{insert_fs_db_operation, NewFsDbOperation};
use crate::db::repos::projects_repo::insert_project;
use crate::db::repos::skills_repo::upsert_skill;
use crate::db::repos::usage_repo::{
    replace_calls_for_target, NewSkillCall, NewSkillUsageMetadata, ProviderScanOutcome,
};
use crate::db::{Agent, Project};
use crate::services::installation::directory_link::create_skills_cli_directory_link;
use crate::test_support::{central_skill_row, mem_pool};

fn env_for(tmp: &TempDir) -> AuditEnvironmentConfig {
    AuditEnvironmentConfig {
        home_dir: tmp.path().join("home"),
        app_data_dir: tmp.path().join("app_data"),
        xdg_state_home: None,
    }
}

fn write_skill(
    root: &Path,
    slug: &str,
    skill_md: &str,
    extras: &[(&str, &[u8])],
) -> std::path::PathBuf {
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
async fn tkr03_three_keys_shared_universal_affected_agents_and_ownership_guards() {
    let tmp = TempDir::new().unwrap();
    let env = env_for(&tmp);
    let pool = mem_pool().await;

    let universal = env.universal_skills_dir();
    let claude = env.home_dir.join(".claude").join("skills");
    let cursor = env.home_dir.join(".cursor").join("skills");
    let central = env.central_skills_dir();
    fs::create_dir_all(&universal).unwrap();
    fs::create_dir_all(&claude).unwrap();
    fs::create_dir_all(&central).unwrap();

    // 1. Shared Universal skill mounted by multiple Universal agents -> same mount_key & physical_key
    write_skill(
        &universal,
        "shared-helper",
        "---\nname: Shared Helper\ndescription: concise shared skill\n---\n# Body\n",
        &[("payload.bin", &[1u8; 4096])],
    );

    // 2. Skills CLI lock-owned skill under Universal root -> SkillsCliManaged & non-writable
    write_skill(
        &universal,
        "cli-locked",
        "---\nname: CLI Locked\ndescription: managed by skills cli\n---\n# Body\n",
        &[],
    );
    fs::write(
        env.home_dir.join(".agents").join(".skill-lock.json"),
        r#"{"version":3,"skills":{"cli-locked":{"source":"org/repo"}}}"#,
    )
    .unwrap();

    // 3. Claude Read-Only Plugin skill -> ReadOnlyPlugin & non-writable
    let plugin_install = tmp.path().join("claude-plugin-v1");
    write_skill(
        &plugin_install.join("skills"),
        "plugin-skill",
        "---\nname: Plugin Skill\ndescription: from plugin\n---\n# Body\n",
        &[],
    );
    fs::create_dir_all(env.home_dir.join(".claude").join("plugins")).unwrap();
    fs::write(
        env.home_dir.join(".claude").join("settings.json"),
        r#"{"enabledPlugins":{"demo-plugin":true}}"#,
    )
    .unwrap();
    fs::write(
        env.home_dir
            .join(".claude")
            .join("plugins")
            .join("installed_plugins.json"),
        serde_json::json!({
            "plugins": {
                "demo-plugin": [{
                    "scope": "user",
                    "installPath": plugin_install.to_string_lossy(),
                    "lastUpdated": "2026-10-01T00:00:00Z"
                }]
            }
        })
        .to_string(),
    )
    .unwrap();

    // 4. Parent-directory symlink alias: ~/.cursor/skills -> ~/.claude/skills
    write_skill(
        &claude,
        "local-claude",
        "---\nname: Local Claude\ndescription: direct claude skill\n---\n# Body\n",
        &[],
    );
    fs::create_dir_all(cursor.parent().unwrap()).unwrap();
    create_skills_cli_directory_link(&claude, &cursor).unwrap();

    // 5. Pending recovery conflict on `local-claude`
    insert_fs_db_operation(
        &pool,
        NewFsDbOperation {
            id: "op-pending-1",
            batch_id: None,
            target_id: "local",
            target_kind: "local",
            operation_kind: "central_update",
            skill_id: "local-claude",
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

    // Shared universal skill appears across multiple agents with distinct display_key but identical mount_key & physical_key
    let shared_items: Vec<&AuditSkillItem> = report
        .skills
        .iter()
        .filter(|s| s.slug == "shared-helper")
        .collect();
    assert!(
        shared_items.len() >= 2,
        "expected universal skill under multiple agents, got {}",
        shared_items.len()
    );
    let first_mount = &shared_items[0].mount_key;
    let first_phys = shared_items[0].physical_key.as_ref().unwrap();
    let display_keys: std::collections::HashSet<&str> = shared_items
        .iter()
        .map(|s| s.display_key.as_str())
        .collect();
    assert_eq!(display_keys.len(), shared_items.len());
    for item in &shared_items {
        assert_eq!(&item.mount_key, first_mount);
        assert_eq!(item.physical_key.as_ref().unwrap(), first_phys);
        assert!(item.affected_agents.contains(&"codex".to_string()));
        assert!(item.affected_agents.contains(&"antigravity".to_string()));
        assert_eq!(item.ownership, SkillOwnership::ManagedLocal);
        assert!(item.writable);
    }

    // Physical disk is deduplicated across shared agents (shared-helper counted once, not N times)
    assert!(
        report.summary.total_physical_disk_bytes < (shared_items.len() as u64) * 4096,
        "shared physical disk must be deduplicated"
    );

    // Skills CLI lock ownership blocks writes
    let cli_locked = report
        .skills
        .iter()
        .find(|s| s.slug == "cli-locked")
        .expect("cli-locked present");
    assert_eq!(cli_locked.ownership, SkillOwnership::SkillsCliManaged);
    assert!(!cli_locked.writable);
    assert_eq!(
        cli_locked.write_block_reason.as_deref(),
        Some("skills_cli_managed")
    );

    // Claude read-only plugin blocks writes
    let plugin = report
        .skills
        .iter()
        .find(|s| s.agent_id == "claude-code" && s.slug == "plugin-skill")
        .expect("plugin-skill present");
    assert_eq!(plugin.source_kind, AuditSourceKind::Plugin);
    assert_eq!(plugin.ownership, SkillOwnership::ReadOnlyPlugin);
    assert!(!plugin.writable);

    // Cursor parent alias is detected as ParentAlias, non-writable, and NOT flagged as duplicate copy
    let cursor_alias = report
        .skills
        .iter()
        .find(|s| s.agent_id == "cursor" && s.slug == "local-claude")
        .expect("cursor parent alias present");
    assert_eq!(cursor_alias.link_type, AuditLinkType::Alias);
    assert_eq!(cursor_alias.ownership, SkillOwnership::ParentAlias);
    assert!(!cursor_alias.writable);
    assert!(!cursor_alias
        .issues
        .contains(&AuditIssueKind::DuplicateOrShadow));

    // Pending recovery blocks writes on claude-code's local-claude
    let pending_item = report
        .skills
        .iter()
        .find(|s| s.agent_id == "claude-code" && s.slug == "local-claude")
        .expect("claude local-claude present");
    assert!(pending_item.has_pending_recovery);
    assert!(!pending_item.writable);
    assert_eq!(
        pending_item.write_block_reason.as_deref(),
        Some("pending_recovery")
    );
}

#[tokio::test]
async fn tkr06_five_state_visibility_precedence_and_four_count_groups() {
    let tmp = TempDir::new().unwrap();
    let env = env_for(&tmp);
    let claude = env.home_dir.join(".claude").join("skills");
    let codex = env.home_dir.join(".codex").join("skills");
    let opencode = env.home_dir.join(".config").join("opencode").join("skills");
    fs::create_dir_all(&claude).unwrap();
    fs::create_dir_all(&codex).unwrap();
    fs::create_dir_all(&opencode).unwrap();

    let heavy_desc = "token ".repeat(150);

    // Precedence: DisabledByHost > ManualOnly > Conditional > NameOnly > Automatic
    // 1. Both disable-model-invocation (ManualOnly) AND Claude settings off (DisabledByHost) -> DisabledByHost
    write_skill(
        &claude,
        "disabled-wins",
        &format!("---\nname: Disabled Wins\ndescription: {heavy_desc}\ndisable-model-invocation: true\npaths:\n  - src/**\n---\n# Body\n"),
        &[],
    );
    // 2. Both disable-model-invocation (ManualOnly) AND Claude settings name-only (NameOnly) -> ManualOnly
    write_skill(
        &claude,
        "manual-beats-name-only",
        &format!("---\nname: Manual Beats\ndescription: {heavy_desc}\ndisable-model-invocation: true\n---\n# Body\n"),
        &[],
    );
    // 3. Both paths (Conditional) AND Claude settings name-only (NameOnly) -> Conditional
    write_skill(
        &claude,
        "cond-beats-name-only",
        &format!("---\nname: Cond Beats\ndescription: {heavy_desc}\npaths:\n  - crates/**\n---\n# Body\n"),
        &[],
    );
    // 4. Pure NameOnly via Claude settings -> NameOnly (only name counts toward catalog, exempt from heavy_catalog)
    write_skill(
        &claude,
        "only-name",
        &format!("---\nname: Short\ndescription: {heavy_desc}\n---\n# Body\n"),
        &[],
    );
    // 5. Pure Automatic with heavy description -> Automatic + heavy_catalog
    write_skill(
        &claude,
        "auto-heavy",
        &format!("---\nname: Auto Heavy\ndescription: {heavy_desc}\n---\n# Body\n"),
        &[],
    );
    // 6. OMP frontmatter enabled: false -> DisabledByHost; hide: true -> ManualOnly
    write_skill(
        &claude,
        "omp-disabled",
        &format!("---\nname: Omp Disabled\ndescription: {heavy_desc}\nenabled: false\nhide: true\n---\n# Body\n"),
        &[],
    );
    write_skill(
        &claude,
        "omp-hidden",
        &format!("---\nname: Omp Hidden\ndescription: {heavy_desc}\nhide: true\n---\n# Body\n"),
        &[],
    );

    fs::write(
        env.home_dir.join(".claude").join("settings.json"),
        r#"{"skillOverrides":{"disabled-wins":"off","manual-beats-name-only":"name-only","cond-beats-name-only":"name-only","only-name":"name-only"}}"#,
    )
    .unwrap();

    // Codex openai.yaml allow_implicit_invocation: false -> ManualOnly; config.toml enabled=false -> DisabledByHost
    write_skill(
        &codex,
        "codex-yaml-manual",
        &format!("---\nname: Codex Manual\ndescription: {heavy_desc}\n---\n# Body\n"),
        &[(
            "agents/openai.yaml",
            b"policy:\n  allow_implicit_invocation: false\n",
        )],
    );
    write_skill(
        &codex,
        "codex-toml-off",
        &format!("---\nname: Codex Off\ndescription: {heavy_desc}\n---\n# Body\n"),
        &[],
    );
    fs::write(
        env.home_dir.join(".codex").join("config.toml"),
        "[[skills.config]]\nname = \"codex-toml-off\"\nenabled = false\n",
    )
    .unwrap();

    // OpenCode metadata["opencode/autoinvoke"] = false -> ManualOnly
    write_skill(
        &opencode,
        "oc-manual",
        &format!("---\nname: OC Manual\ndescription: {heavy_desc}\nmetadata:\n  \"opencode/autoinvoke\": false\n---\n# Body\n"),
        &[],
    );

    let report = run_local_skill_audit(
        None,
        env,
        AuditOptions {
            now_ms: Some(fixed_now_ms()),
            ..AuditOptions::default()
        },
    )
    .await
    .unwrap();

    let find = |agent: &str, slug: &str| {
        report
            .skills
            .iter()
            .find(|s| s.agent_id == agent && s.slug == slug)
            .unwrap_or_else(|| panic!("missing {agent}/{slug}"))
    };

    assert_eq!(
        find("claude-code", "disabled-wins").visibility,
        SkillVisibility::DisabledByHost
    );
    assert_eq!(
        find("claude-code", "disabled-wins").effective_catalog_tokens,
        0
    );
    assert!(!find("claude-code", "disabled-wins")
        .issues
        .contains(&AuditIssueKind::HeavyCatalog));

    assert_eq!(
        find("claude-code", "manual-beats-name-only").visibility,
        SkillVisibility::ManualOnly
    );
    assert_eq!(
        find("claude-code", "manual-beats-name-only").effective_catalog_tokens,
        0
    );
    assert!(!find("claude-code", "manual-beats-name-only")
        .issues
        .contains(&AuditIssueKind::HeavyCatalog));

    assert_eq!(
        find("claude-code", "cond-beats-name-only").visibility,
        SkillVisibility::Conditional
    );
    assert_eq!(
        find("claude-code", "cond-beats-name-only").effective_catalog_tokens,
        0
    );
    assert!(!find("claude-code", "cond-beats-name-only")
        .issues
        .contains(&AuditIssueKind::HeavyCatalog));

    assert_eq!(
        find("claude-code", "only-name").visibility,
        SkillVisibility::NameOnly
    );
    assert_eq!(find("claude-code", "only-name").effective_catalog_tokens, 2); // "Short" -> ceil(5*10/38)=2
    assert!(!find("claude-code", "only-name")
        .issues
        .contains(&AuditIssueKind::HeavyCatalog));

    assert_eq!(
        find("claude-code", "auto-heavy").visibility,
        SkillVisibility::Automatic
    );
    assert!(find("claude-code", "auto-heavy").effective_catalog_tokens > HEAVY_CATALOG_TOKENS);
    assert!(find("claude-code", "auto-heavy")
        .issues
        .contains(&AuditIssueKind::HeavyCatalog));

    assert_eq!(
        find("claude-code", "omp-disabled").visibility,
        SkillVisibility::DisabledByHost
    );
    assert_eq!(
        find("claude-code", "omp-hidden").visibility,
        SkillVisibility::ManualOnly
    );
    assert_eq!(
        find("codex", "codex-yaml-manual").visibility,
        SkillVisibility::ManualOnly
    );
    assert_eq!(
        find("codex", "codex-toml-off").visibility,
        SkillVisibility::DisabledByHost
    );
    assert_eq!(
        find("opencode", "oc-manual").visibility,
        SkillVisibility::ManualOnly
    );

    // Claude Agent summary 4 count groups: 1 automatic, 1 name_only, 3 manual/cond, 2 disabled
    let claude_summary = report
        .agents
        .iter()
        .find(|a| a.agent_id == "claude-code")
        .unwrap();
    assert_eq!(claude_summary.automatic_count, 1);
    assert_eq!(claude_summary.name_only_count, 1);
    assert_eq!(claude_summary.manual_or_conditional_count, 3);
    assert_eq!(claude_summary.disabled_count, 2);
}

#[tokio::test]
async fn tkr09_ordered_roots_collision_policies_and_codex_enabled_latest_plugin() {
    let tmp = TempDir::new().unwrap();
    let env = env_for(&tmp);
    let pool = mem_pool().await;

    let universal = env.universal_skills_dir();
    let ag_cfg = env.home_dir.join(".gemini").join("config").join("skills");
    let cursor = env.home_dir.join(".cursor").join("skills");
    let opencode = env.home_dir.join(".config").join("opencode").join("skills");
    let codex = env.home_dir.join(".codex").join("skills");
    let custom_root = tmp.path().join("custom-agent-skills");

    for d in [
        &universal,
        &ag_cfg,
        &cursor,
        &opencode,
        &codex,
        &custom_root,
    ] {
        fs::create_dir_all(d).unwrap();
    }

    // Antigravity firstWins: ~/.gemini/config/skills shadows ~/.agents/skills
    write_skill(
        &ag_cfg,
        "collide-ag",
        "---\nname: AG Winner\ndescription: short\n---\n# Winner\n",
        &[],
    );
    write_skill(
        &universal,
        "collide-ag",
        &format!(
            "---\nname: Universal Loser\ndescription: {}\n---\n# Loser\n",
            "word ".repeat(140)
        ),
        &[],
    );

    // Cursor firstWins: ~/.cursor/skills shadows ~/.agents/skills
    write_skill(
        &cursor,
        "collide-cur",
        "---\nname: Cursor Winner\ndescription: short\n---\n# W\n",
        &[],
    );
    write_skill(
        &universal,
        "collide-cur",
        "---\nname: Universal Cur Loser\ndescription: loser\n---\n# L\n",
        &[],
    );

    // OpenCode lastWins: ~/.config/opencode/skills shadows ~/.agents/skills
    write_skill(
        &universal,
        "collide-oc",
        "---\nname: Universal OC Loser\ndescription: loser\n---\n# L\n",
        &[],
    );
    write_skill(
        &opencode,
        "collide-oc",
        "---\nname: OpenCode Winner\ndescription: winner\n---\n# W\n",
        &[],
    );

    // Codex keepAll + enabled latest plugin in ~/.codex/plugins/cache
    write_skill(
        &codex,
        "collide-ag",
        "---\nname: Codex Own\ndescription: codex own\n---\n# Own\n",
        &[],
    );
    let cache = env.home_dir.join(".codex").join("plugins").join("cache");
    write_skill(
        &cache
            .join("mkt")
            .join("alpha-plugin")
            .join("1.0.0")
            .join("skills"),
        "alpha-old",
        "---\nname: Alpha Old\ndescription: old version\n---\n# Old\n",
        &[],
    );
    write_skill(
        &cache
            .join("mkt")
            .join("alpha-plugin")
            .join("1.2.0")
            .join("skills"),
        "alpha-new",
        "---\nname: Alpha New\ndescription: latest version\n---\n# New\n",
        &[],
    );
    write_skill(
        &cache
            .join("mkt")
            .join("disabled-plugin")
            .join("2.0.0")
            .join("skills"),
        "disabled-plug-skill",
        "---\nname: Disabled Plug\ndescription: should not load\n---\n# Off\n",
        &[],
    );
    fs::write(
        env.home_dir.join(".codex").join("config.toml"),
        "[plugins.\"alpha-plugin\"]\nenabled = true\n\n[plugins.\"disabled-plugin\"]\nenabled = false\n",
    )
    .unwrap();

    // Custom agent (unknown ID) -> single root, firstWins
    write_skill(
        &custom_root,
        "custom-only",
        "---\nname: Custom Skill\ndescription: custom\n---\n# C\n",
        &[],
    );
    insert_custom_agent(
        &pool,
        &Agent {
            id: "my-custom".to_string(),
            display_name: "My Custom".to_string(),
            category: "custom".to_string(),
            global_skills_dir: custom_root.to_string_lossy().into_owned(),
            project_skills_dir: Some(".my-custom/skills".to_string()),
            icon_name: Some("terminal".to_string()),
            is_detected: true,
            is_builtin: false,
            is_enabled: true,
        },
    )
    .await
    .unwrap();

    let report = run_local_skill_audit(
        Some(&pool),
        env,
        AuditOptions {
            now_ms: Some(fixed_now_ms()),
            ..AuditOptions::default()
        },
    )
    .await
    .unwrap();

    // Antigravity: firstWins -> universal copy shadowed with 0 catalog tokens & no heavy_catalog
    let ag_items: Vec<&AuditSkillItem> = report
        .skills
        .iter()
        .filter(|s| s.agent_id == "antigravity" && s.slug == "collide-ag")
        .collect();
    assert_eq!(ag_items.len(), 2);
    let ag_shadowed = ag_items.iter().find(|s| s.shadowed_by.is_some()).unwrap();
    assert_eq!(ag_shadowed.name, "Universal Loser");
    assert_eq!(ag_shadowed.effective_catalog_tokens, 0);
    assert!(!ag_shadowed.issues.contains(&AuditIssueKind::HeavyCatalog));
    assert!(ag_shadowed
        .issues
        .contains(&AuditIssueKind::DuplicateOrShadow));

    // Cursor: firstWins -> universal shadowed
    let cur_shadowed = report
        .skills
        .iter()
        .find(|s| s.agent_id == "cursor" && s.slug == "collide-cur" && s.shadowed_by.is_some())
        .unwrap();
    assert_eq!(cur_shadowed.name, "Universal Cur Loser");

    // OpenCode: lastWins -> universal shadowed by ~/.config/opencode/skills
    let oc_shadowed = report
        .skills
        .iter()
        .find(|s| s.agent_id == "opencode" && s.slug == "collide-oc" && s.shadowed_by.is_some())
        .unwrap();
    assert_eq!(oc_shadowed.name, "Universal OC Loser");

    // Codex: keepAll -> both codex & universal `collide-ag` active (neither shadowed)
    let codex_collide: Vec<&AuditSkillItem> = report
        .skills
        .iter()
        .filter(|s| s.agent_id == "codex" && s.slug == "collide-ag")
        .collect();
    assert_eq!(codex_collide.len(), 2);
    assert!(codex_collide.iter().all(|s| s.shadowed_by.is_none()));

    // Codex enabled latest plugin loaded (1.2.0), older (1.0.0) & disabled excluded
    assert!(report
        .skills
        .iter()
        .any(|s| s.agent_id == "codex" && s.slug == "alpha-new"));
    assert!(!report
        .skills
        .iter()
        .any(|s| s.agent_id == "codex" && s.slug == "alpha-old"));
    assert!(!report
        .skills
        .iter()
        .any(|s| s.agent_id == "codex" && s.slug == "disabled-plug-skill"));

    // Custom agent scanned with single root & firstWins
    let custom_agent = report
        .agents
        .iter()
        .find(|a| a.agent_id == "my-custom")
        .unwrap();
    assert_eq!(custom_agent.collision_policy, CollisionPolicy::FirstWins);
    assert_eq!(custom_agent.skill_count, 1);
}

#[tokio::test]
async fn tkr10_claude_and_codex_8kb_exact_boundaries_and_middle_oversized_entry() {
    // Claude format: "- {name}: {desc_250}\n" (exact UTF-8 bytes)
    // Build 40 entries of 200 bytes each => 8,000 bytes exact.
    // Let's test 7,999 B, 8,000 B, and 8,001 B directly via isolated fixtures!
    for (target_bytes, expect_risk, expect_tier) in [
        (7_999usize, false, BudgetTier::Warning), // 40 auto skills (> 20) => Warning, NOT Danger
        (8_000usize, false, BudgetTier::Warning),
        (8_001usize, true, BudgetTier::Danger),
    ] {
        let tmp = TempDir::new().unwrap();
        let env = env_for(&tmp);
        let claude = env.home_dir.join(".claude").join("skills");
        fs::create_dir_all(&claude).unwrap();

        // 40 entries: 39 entries of 200 bytes each (= 7,800 bytes), last entry sized to reach target_bytes
        // "- s00: " is 7 bytes, "\n" is 1 byte => 192 bytes of 'a' gives exactly 200 bytes
        for i in 0..39 {
            let slug = format!("s{i:02}");
            let desc = "a".repeat(192);
            write_skill(
                &claude,
                &slug,
                &format!("---\nname: {slug}\ndescription: {desc}\n---\n# Body\n"),
                &[],
            );
        }
        let rem = target_bytes - 39 * 200; // 199, 200, or 201
        let last_desc_len = rem - 8; // "- s39: " (7) + "\n" (1)
        let last_desc = "b".repeat(last_desc_len);
        write_skill(
            &claude,
            "s39",
            &format!("---\nname: s39\ndescription: {last_desc}\n---\n# Body\n"),
            &[],
        );

        let report = run_local_skill_audit(
            None,
            env,
            AuditOptions {
                now_ms: Some(fixed_now_ms()),
                ..AuditOptions::default()
            },
        )
        .await
        .unwrap();

        let claude_summary = report
            .agents
            .iter()
            .find(|a| a.agent_id == "claude-code")
            .unwrap();
        assert_eq!(
            claude_summary.estimated_catalog_bytes, target_bytes as u64,
            "byte calculation for target {target_bytes}"
        );
        assert_eq!(
            claude_summary.host_truncation_risk, expect_risk,
            "risk flag for {target_bytes}"
        );
        assert_eq!(
            claude_summary.budget_tier, expect_tier,
            "budget tier for {target_bytes}"
        );
        assert_eq!(
            claude_summary.included_count,
            Some(if expect_risk { 39 } else { 40 }),
            "included_count for {target_bytes}"
        );
    }

    // Codex middle oversized entry: sorted by normalized name ("a-first", "b-huge", "c-tail")
    // "a-first" fits, "b-huge" pushes total > 8,000 B so prefix stops -> included_count == 1
    let tmp = TempDir::new().unwrap();
    let env = env_for(&tmp);
    let codex = env.home_dir.join(".codex").join("skills");
    fs::create_dir_all(&codex).unwrap();
    write_skill(
        &codex,
        "a-first",
        "---\nname: a-first\ndescription: short\n---\n# A\n",
        &[],
    );
    write_skill(
        &codex,
        "b-huge",
        &format!(
            "---\nname: b-huge\ndescription: {}\n---\n# B\n",
            "z".repeat(8_050)
        ),
        &[],
    );
    write_skill(
        &codex,
        "c-tail",
        "---\nname: c-tail\ndescription: tiny\n---\n# C\n",
        &[],
    );

    let report = run_local_skill_audit(
        None,
        env,
        AuditOptions {
            now_ms: Some(fixed_now_ms()),
            ..AuditOptions::default()
        },
    )
    .await
    .unwrap();
    let codex_summary = report
        .agents
        .iter()
        .find(|a| a.agent_id == "codex")
        .unwrap();
    assert!(codex_summary.host_truncation_risk);
    assert_eq!(codex_summary.budget_tier, BudgetTier::Danger);
    assert_eq!(codex_summary.included_count, Some(1));
}

#[tokio::test]
async fn tkr11_body_lines_exclude_frontmatter_handle_bom_crlf_and_no_trailing_newline() {
    let tmp = TempDir::new().unwrap();
    let env = env_for(&tmp);
    let claude = env.home_dir.join(".claude").join("skills");
    fs::create_dir_all(&claude).unwrap();

    // Long frontmatter (20 lines) + exactly 500 body lines with BOM, CRLF, and NO trailing newline -> NOT heavy_body
    let fm_extra = (0..15)
        .map(|i| format!("  line {i}"))
        .collect::<Vec<_>>()
        .join("\r\n");
    let body_500 = (1..=500)
        .map(|i| format!("Row {i}"))
        .collect::<Vec<_>>()
        .join("\r\n");
    write_skill(
        &claude,
        "exact-500",
        &format!(
            "\u{feff}---\r\nname: Exact 500\r\ndescription: >-\r\n{fm_extra}\r\n---\r\n{body_500}"
        ),
        &[],
    );

    // 501 body lines with no trailing newline -> triggers heavy_body
    let body_501 = (1..=501)
        .map(|i| format!("Row {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    write_skill(
        &claude,
        "over-501",
        &format!("---\nname: Over 501\ndescription: ok\n---\n{body_501}"),
        &[],
    );

    let report = run_local_skill_audit(
        None,
        env,
        AuditOptions {
            now_ms: Some(fixed_now_ms()),
            ..AuditOptions::default()
        },
    )
    .await
    .unwrap();

    let s500 = report
        .skills
        .iter()
        .find(|s| s.slug == "exact-500")
        .unwrap();
    assert_eq!(s500.body_lines, 500);
    assert!(!s500.issues.contains(&AuditIssueKind::HeavyBody));

    let s501 = report.skills.iter().find(|s| s.slug == "over-501").unwrap();
    assert_eq!(s501.body_lines, 501);
    assert!(s501.issues.contains(&AuditIssueKind::HeavyBody));
}

#[tokio::test]
async fn tkr08_usage_source_mapping_and_unavailable_or_ambiguous_exemptions() {
    let tmp = TempDir::new().unwrap();
    let env = env_for(&tmp);
    let pool = mem_pool().await;
    let now = fixed_now_ms();

    let claude = env.home_dir.join(".claude").join("skills");
    let codex = env.home_dir.join(".codex").join("skills");
    let universal = env.universal_skills_dir();
    let gemini = env.home_dir.join(".gemini").join("skills");
    for d in [&claude, &codex, &universal, &gemini] {
        fs::create_dir_all(d).unwrap();
    }

    // Skill `review` exists in Claude (called recently) and Codex (never called under Codex CLI)
    write_skill(
        &claude,
        "review",
        "---\nname: review\ndescription: ok\n---\n# R\n",
        &[],
    );
    write_skill(
        &codex,
        "review",
        "---\nname: review\ndescription: ok\n---\n# R\n",
        &[],
    );
    // Same-agent duplicate across Codex + Universal -> ambiguous under Codex
    write_skill(
        &codex,
        "dual-root",
        "---\nname: dual-root\ndescription: ok\n---\n# D1\n",
        &[],
    );
    write_skill(
        &universal,
        "dual-root",
        "---\nname: dual-root\ndescription: ok\n---\n# D2\n",
        &[],
    );
    // Metadata ambiguous skill
    write_skill(
        &claude,
        "ambig-meta",
        "---\nname: ambig-meta\ndescription: ok\n---\n# A\n",
        &[],
    );
    // Gemini CLI has no usage provider -> unavailable
    write_skill(
        &gemini,
        "gem-skill",
        "---\nname: gem-skill\ndescription: ok\n---\n# G\n",
        &[],
    );

    replace_calls_for_target(
        &pool,
        "local",
        &[
            NewSkillCall {
                skill: "review".to_string(),
                timestamp_ms: now - 2 * 86_400_000, // 2 days ago in Claude Code
                project: "/p".to_string(),
                session_id: "s1".to_string(),
                source: "Claude Code".to_string(),
            },
            NewSkillCall {
                skill: "other-codex".to_string(),
                timestamp_ms: now - 86_400_000, // Codex provider has history, so Codex is Available
                project: "/p".to_string(),
                session_id: "s2".to_string(),
                source: "Codex CLI".to_string(),
            },
        ],
        &[
            ProviderScanOutcome {
                provider_id: "claude-code".to_string(),
                display_name: "Claude Code".to_string(),
                available: true,
                call_count: 1,
            },
            ProviderScanOutcome {
                provider_id: "codex".to_string(),
                display_name: "Codex CLI".to_string(),
                available: true,
                call_count: 1,
            },
        ],
        &[NewSkillUsageMetadata {
            skill: "ambig-meta".to_string(),
            match_status: "ambiguous".to_string(),
            resolved_skill_id: None,
            static_token_estimate: None,
            static_byte_count: None,
        }],
        now,
    )
    .await
    .unwrap();

    assert_eq!(usage_source_for_agent("claude-code"), Some("Claude Code"));
    assert_eq!(usage_source_for_agent("codex"), Some("Codex CLI"));
    assert_eq!(usage_source_for_agent("factory-droid"), Some("Droid CLI"));
    assert_eq!(usage_source_for_agent("gemini-cli"), None);

    let report = run_local_skill_audit(
        Some(&pool),
        env,
        AuditOptions {
            unused_threshold_days: 30,
            now_ms: Some(now),
            ..AuditOptions::default()
        },
    )
    .await
    .unwrap();

    // Claude `review` is active (2 days ago) -> NOT stale
    let claude_review = report
        .skills
        .iter()
        .find(|s| s.agent_id == "claude-code" && s.slug == "review")
        .unwrap();
    assert_eq!(claude_review.usage_coverage, UsageCoverage::Available);
    assert!(!claude_review.issues.contains(&AuditIssueKind::Stale));

    // Codex `review` has 0 calls under Codex CLI despite Claude activity -> Stale!
    let codex_review = report
        .skills
        .iter()
        .find(|s| s.agent_id == "codex" && s.slug == "review")
        .unwrap();
    assert_eq!(codex_review.usage_coverage, UsageCoverage::Available);
    assert!(codex_review.issues.contains(&AuditIssueKind::Stale));

    // Codex `dual-root` exists in two roots of same agent -> Ambiguous, exempt from Stale
    for item in report
        .skills
        .iter()
        .filter(|s| s.agent_id == "codex" && s.slug == "dual-root")
    {
        assert_eq!(item.usage_coverage, UsageCoverage::Ambiguous);
        assert!(!item.issues.contains(&AuditIssueKind::Stale));
    }

    // Metadata ambiguous -> Ambiguous, exempt from Stale
    let ambig = report
        .skills
        .iter()
        .find(|s| s.agent_id == "claude-code" && s.slug == "ambig-meta")
        .unwrap();
    assert_eq!(ambig.usage_coverage, UsageCoverage::Ambiguous);
    assert!(!ambig.issues.contains(&AuditIssueKind::Stale));

    // Gemini CLI has no usage source -> Unavailable, exempt from Stale
    let gem = report
        .skills
        .iter()
        .find(|s| s.agent_id == "gemini-cli" && s.slug == "gem-skill")
        .unwrap();
    assert_eq!(gem.usage_coverage, UsageCoverage::Unavailable);
    assert!(!gem.issues.contains(&AuditIssueKind::Stale));
}

#[tokio::test]
async fn tkr13_broken_links_repairable_central_warnings_cycle_safety_and_optional_projects() {
    let tmp = TempDir::new().unwrap();
    let env = env_for(&tmp);
    let pool = mem_pool().await;

    let claude = env.home_dir.join(".claude").join("skills");
    let central = env.central_skills_dir();
    fs::create_dir_all(&claude).unwrap();
    fs::create_dir_all(&central).unwrap();

    // Central valid skill `migrated-skill`
    let central_dir = write_skill(
        &central,
        "migrated-skill",
        "---\nname: Migrated Skill\ndescription: lives in central\n---\n# Body\n",
        &[],
    );
    upsert_skill(&pool, &central_skill_row("migrated-skill", &central))
        .await
        .unwrap();

    // 1. Link pointing to existing directory that lacks regular SKILL.md -> BrokenLink + repairable_central_uid
    let empty_target = tmp.path().join("empty-target");
    fs::create_dir_all(&empty_target).unwrap();
    fs::write(empty_target.join("README.txt"), b"keep me").unwrap();
    create_skills_cli_directory_link(&empty_target, &claude.join("migrated-skill")).unwrap();

    // 2. Dangling link whose target was deleted -> BrokenLink (DanglingTarget)
    let dead_target = tmp.path().join("dead-target");
    fs::create_dir_all(&dead_target).unwrap();
    create_skills_cli_directory_link(&dead_target, &claude.join("orphan-link")).unwrap();
    fs::remove_dir_all(&dead_target).unwrap();

    // 3. Corrupt Claude settings.json & corrupt Codex config.toml -> non-fatal warnings, scan still succeeds
    fs::write(
        env.home_dir.join(".claude").join("settings.json"),
        "{ invalid json",
    )
    .unwrap();
    fs::create_dir_all(env.home_dir.join(".agents")).unwrap();
    fs::write(
        env.home_dir.join(".agents").join(".skill-lock.json"),
        "{ broken lock",
    )
    .unwrap();
    fs::create_dir_all(env.home_dir.join(".codex")).unwrap();
    fs::write(
        env.home_dir.join(".codex").join("config.toml"),
        "[plugins\nunclosed",
    )
    .unwrap();

    // 4. Symlink cycle inside a skill directory must not infinite-loop
    let cycle_skill = write_skill(
        &claude,
        "cyclic",
        "---\nname: Cyclic\ndescription: contains symlink loop\n---\n# Loop\n",
        &[],
    );
    create_skills_cli_directory_link(&cycle_skill, &cycle_skill.join("loop-back")).unwrap();

    // 5. Registered project skill -> excluded by default, included when include_projects = true (read-only)
    let proj_dir = tmp.path().join("demo-project");
    write_skill(
        &proj_dir.join(".agents").join("skills"),
        "proj-only",
        "---\nname: Proj Only\ndescription: project skill\n---\n# P\n",
        &[],
    );
    insert_project(
        &pool,
        &Project {
            id: "proj-1".to_string(),
            name: "Demo Project".to_string(),
            path: proj_dir.to_string_lossy().into_owned(),
            pinned: false,
            last_scanned_at: None,
            added_at: "2026-10-01T00:00:00Z".to_string(),
        },
    )
    .await
    .unwrap();

    // Global instruction file
    fs::write(
        env.home_dir.join(".claude").join("CLAUDE.md"),
        "# Instructions\nKeep it concise.\n",
    )
    .unwrap();

    let default_report = run_local_skill_audit(
        Some(&pool),
        env.clone(),
        AuditOptions {
            now_ms: Some(fixed_now_ms()),
            ..AuditOptions::default()
        },
    )
    .await
    .unwrap();

    // Verify repairable link targeting existing dir without SKILL.md
    let missing_md_link = default_report
        .skills
        .iter()
        .find(|s| s.slug == "migrated-skill")
        .unwrap();
    assert_eq!(missing_md_link.link_type, AuditLinkType::BrokenLink);
    assert_eq!(
        missing_md_link.broken_link_kind,
        Some(BrokenLinkKind::TargetMissingSkillMd)
    );
    assert_eq!(
        missing_md_link.repairable_central_uid.as_deref(),
        Some("migrated-skill")
    );
    assert!(missing_md_link
        .issues
        .contains(&AuditIssueKind::BrokenOrLeftover));

    // Verify dangling link
    let orphan = default_report
        .skills
        .iter()
        .find(|s| s.slug == "orphan-link")
        .unwrap();
    assert_eq!(orphan.link_type, AuditLinkType::BrokenLink);
    assert_eq!(
        orphan.broken_link_kind,
        Some(BrokenLinkKind::DanglingTarget)
    );
    assert_eq!(orphan.repairable_central_uid, None);

    // Verify non-fatal warnings captured for corrupt JSON and TOML
    assert!(
        default_report
            .warnings
            .iter()
            .any(|w| w.source.contains("settings.json")),
        "expected claude settings warning, got {:?}",
        default_report.warnings
    );
    assert!(
        default_report
            .warnings
            .iter()
            .any(|w| w.source.contains(".skill-lock.json")),
        "expected skill-lock warning, got {:?}",
        default_report.warnings
    );
    assert!(
        default_report
            .warnings
            .iter()
            .any(|w| w.source.contains("config.toml")),
        "expected codex config warning, got {:?}",
        default_report.warnings
    );

    // Cyclic skill completed cleanly
    assert!(default_report.skills.iter().any(|s| s.slug == "cyclic"));

    // Global instructions captured
    assert_eq!(default_report.global_instructions.len(), 1);
    assert_eq!(
        default_report.global_instructions[0].agent_id,
        "claude-code"
    );

    // Project excluded by default
    assert!(!default_report.skills.iter().any(|s| s.is_project));
    // Central directory untouched
    assert!(central_dir.join("SKILL.md").is_file());

    // Project included when requested (and strictly read-only)
    let with_projects = run_local_skill_audit(
        Some(&pool),
        env,
        AuditOptions {
            include_projects: true,
            now_ms: Some(fixed_now_ms()),
            ..AuditOptions::default()
        },
    )
    .await
    .unwrap();
    let proj_item = with_projects
        .skills
        .iter()
        .find(|s| s.is_project && s.slug == "proj-only")
        .expect("project skill included");
    assert!(!proj_item.writable);
    assert_eq!(
        proj_item.write_block_reason.as_deref(),
        Some("project_readonly")
    );
}
