use std::collections::BTreeMap;

use gpui::px;
use skillport_core::services::skill_audit::{
    AuditAgentSummary, AuditGlobalInstruction, AuditIssueKind, AuditLinkType, AuditSkillItem,
    AuditSourceKind, AuditSummary, AuditWarning, BudgetTier, CollisionPolicy, SkillAuditReport,
    SkillOwnership, SkillVisibility, UsageCoverage, AUDIT_SCHEMA_VERSION, TOKEN_METHODOLOGY,
};

use super::export::{format_report_markdown, format_snapshot_json, redact_home_path};
use super::format::{
    classify_unused, format_bytes, format_signed_bytes, format_signed_count, format_timestamp,
    global_instructions_totals, UnusedDisplay,
};
use super::layout::{aside_w, content_w, fit_columns, is_split, list_w, row_h};
use super::prompt::{build_optimization_prompt, is_prompt_eligible};
use super::{
    inline_row_badges, issue_count_for, primary_mount_badge, project_kpi, project_kpi_for_scope,
    project_skills, AuditFilter, AuditSort, MountBadge, Order,
};
use crate::theme::typography::FontScale;

fn sample_item(
    agent: &str,
    slug: &str,
    catalog: i64,
    body: i64,
    disk: u64,
    unused: Option<i64>,
    issues: Vec<AuditIssueKind>,
) -> AuditSkillItem {
    let mount = format!("C:/fixture/{agent}/skills/{slug}");
    AuditSkillItem {
        display_key: format!("{agent}::{mount}"),
        mount_key: mount.clone(),
        physical_key: Some(format!("C:/fixture/physical/{slug}")),
        agent_id: agent.into(),
        agent_label: agent.into(),
        affected_agents: vec![agent.into()],
        source_kind: AuditSourceKind::User,
        is_project: false,
        project_name: None,
        slug: slug.into(),
        name: slug.into(),
        normalized_name: slug.to_ascii_lowercase(),
        path: mount,
        root_path: format!("C:/fixture/{agent}/skills"),
        link_type: AuditLinkType::Symlink,
        broken_link_kind: None,
        symlink_target: None,
        ownership: SkillOwnership::ManagedCentral,
        writable: true,
        write_block_reason: None,
        central_skill_id: None,
        central_backed: true,
        central_content_matches: Some(true),
        is_platform_leftover: false,
        has_pending_recovery: false,
        repairable_central_uid: None,
        repairable_central_preview: None,
        visibility: SkillVisibility::Automatic,
        visibility_source: "frontmatter".into(),
        shadowed_by: None,
        shadows: Vec::new(),
        disk_bytes: disk,
        file_count: 2,
        disk_truncated: false,
        top_files: Vec::new(),
        raw_catalog_tokens: Some(catalog),
        effective_catalog_tokens: catalog,
        estimated_catalog_bytes: (catalog.max(0) as u64) * 4,
        description_chars: 100,
        description_text: "desc".into(),
        body_tokens: Some(body),
        body_lines: 120,
        skill_md_sha256: None,
        usage_coverage: if unused.is_some() {
            UsageCoverage::Available
        } else {
            UsageCoverage::Unavailable
        },
        call_count: unused.map(|_| 1),
        last_used_ms: unused.map(|_| 1_700_000_000_000),
        unused_days_elapsed: unused,
        issues,
        issue_details: Vec::new(),
        observation_row_id: None,
    }
}

#[test]
fn responsive_split_reuses_usage_940_and_clamped_aside_geometry() {
    assert_eq!(content_w(px(1220. - 232.)), px(940.));
    assert!(!is_split(px(939.9)));
    assert!(is_split(px(940.)));
    assert_eq!(aside_w(px(940.)), px(360.));
    assert_eq!(aside_w(px(1768.)), px(495.));
    assert_eq!(aside_w(px(2280.)), px(520.));
    assert_eq!(list_w(px(940.)), px(521.));
    assert!(row_h(FontScale::from_percent(150).unwrap()) > row_h(FontScale::DEFAULT));
}

#[test]
fn table_columns_collapse_in_documented_priority_and_preserve_core_three() {
    let cols = [
        ("skill", px(188.)),
        ("vis", px(82.)),
        ("mount", px(96.)),
        ("catalog", px(92.)),
        ("body", px(84.)),
        ("disk", px(72.)),
        ("unused", px(72.)),
        ("issues", px(68.)),
    ];
    let spare = ["vis", "mount", "body", "unused", "issues"];
    let wide = fit_columns(px(1200.), &cols, &spare, FontScale::DEFAULT);
    assert_eq!(wide.len(), 8);

    // Narrow width drops Visibility first, then Mount, Body, Unused, Issues.
    let drop_vis = fit_columns(px(800.), &cols, &spare, FontScale::DEFAULT);
    assert!(!drop_vis.contains(&"vis"));
    assert!(drop_vis.contains(&"mount"));

    // Ultra-narrow still preserves Skill, Catalog, and Disk.
    let minimal = fit_columns(px(100.), &cols, &spare, FontScale::DEFAULT);
    assert_eq!(minimal, ["skill", "catalog", "disk"]);
}

#[test]
fn filter_and_sort_project_skills_deterministically() {
    let skills = vec![
        sample_item(
            "claude-code",
            "beta-skill",
            100,
            2_000,
            4096,
            Some(10),
            vec![AuditIssueKind::HeavyBody],
        ),
        sample_item(
            "claude-code",
            "alpha-skill",
            300,
            500,
            1024,
            Some(80),
            vec![AuditIssueKind::HeavyCatalog, AuditIssueKind::Stale],
        ),
        sample_item(
            "codex",
            "gamma-skill",
            50,
            4_000,
            2_097_152,
            None,
            vec![AuditIssueKind::HeavyDisk],
        ),
    ];

    // Default sort: effective catalog descending
    let order = Order::by(AuditSort::Catalog);
    assert_eq!(
        project_skills(&skills, &AuditFilter::default(), order),
        [1, 0, 2]
    );
    // Toggle catalog sort to ascending
    assert_eq!(
        project_skills(
            &skills,
            &AuditFilter::default(),
            order.click(AuditSort::Catalog)
        ),
        [2, 0, 1]
    );
    // Sort by Disk descending
    assert_eq!(
        project_skills(&skills, &AuditFilter::default(), Order::by(AuditSort::Disk)),
        [2, 0, 1]
    );
    // Sort by Name ascending
    assert_eq!(
        project_skills(&skills, &AuditFilter::default(), Order::by(AuditSort::Name)),
        [1, 0, 2]
    );
    // Sort by Unused descending puts available highest idle days first, unavailable last
    assert_eq!(
        project_skills(
            &skills,
            &AuditFilter::default(),
            Order::by(AuditSort::Unused)
        ),
        [1, 0, 2]
    );
    // Agent + issue + query filtering
    let filter = AuditFilter {
        agent_id: Some("claude-code".into()),
        issue: Some(AuditIssueKind::Stale),
        query: "ALPHA".into(),
    };
    assert_eq!(project_skills(&skills, &filter, order), [1]);
}

#[test]
fn kpi_and_badges_and_formatters_stay_honest_and_free_of_em_dash() {
    let mut shared = sample_item(
        "claude-code",
        "shared-skill",
        120,
        400,
        1024,
        Some(5),
        vec![],
    );
    shared.visibility = SkillVisibility::ManualOnly;
    shared.affected_agents = vec!["claude-code".into(), "codex".into()];
    shared.shadowed_by = Some("C:/other".into());

    assert_eq!(primary_mount_badge(&shared), MountBadge::Shadowed);
    let (vis, mounts) = inline_row_badges(&shared);
    assert_eq!(vis, Some(SkillVisibility::ManualOnly));
    assert_eq!(mounts, [MountBadge::Shadowed, MountBadge::Shared(2)]);

    let report = SkillAuditReport {
        schema_version: AUDIT_SCHEMA_VERSION,
        generated_at_ms: 1_760_000_000_000,
        unused_threshold_days: 30,
        include_projects: false,
        token_methodology: TOKEN_METHODOLOGY.into(),
        summary: AuditSummary {
            scanned_roots: 2,
            active_agents: 1,
            total_skill_instances: 1,
            unique_mounts: 1,
            unique_physical_skills: 1,
            total_physical_disk_bytes: 2_097_152,
            max_agent_catalog_tokens_estimate: 5_100,
            max_agent_id: Some("claude-code".into()),
            skills_with_issues: 1,
            optimizable_mounts: 1,
            automatic_count: 3,
            name_only_count: 1,
            manual_or_conditional_count: 2,
            disabled_count: 1,
            issue_counts: BTreeMap::new(),
        },
        agents: vec![AuditAgentSummary {
            agent_id: "claude-code".into(),
            display_name: "Claude Code".into(),
            roots: vec![],
            collision_policy: CollisionPolicy::KeepAll,
            skill_count: 7,
            automatic_count: 3,
            name_only_count: 1,
            manual_or_conditional_count: 2,
            disabled_count: 1,
            catalog_tokens_estimate: 5_100,
            estimated_catalog_bytes: 8_200,
            host_catalog_byte_limit: Some(8_000),
            included_count: Some(5),
            host_truncation_risk: true,
            budget_tier: BudgetTier::Danger,
            body_tokens_sum_estimate: 1_000,
            logical_disk_bytes: 2_097_152,
            usage_coverage: UsageCoverage::Available,
        }],
        skills: vec![shared.clone()],
        global_instructions: vec![AuditGlobalInstruction {
            agent_id: "claude-code".into(),
            label: "CLAUDE.md".into(),
            path: "C:/fixture/CLAUDE.md".into(),
            bytes: 2_048,
            lines: 50,
            static_tokens_estimate: 420,
            heavy_instruction: false,
        }],
        warnings: vec![AuditWarning {
            source: "plugins".into(),
            code: "io".into(),
            message: "skipped".into(),
        }],
    };

    let kpi = project_kpi(&report);
    assert!(!kpi.scoped_to_agent);
    assert_eq!(kpi.peak_agent_label.as_deref(), Some("Claude Code"));
    assert_eq!(kpi.truncation_risk_agents, 1);
    assert_eq!(kpi.warnings_count, 1);
    assert_eq!(
        (
            kpi.automatic_count,
            kpi.name_only_count,
            kpi.manual_or_conditional_count,
            kpi.disabled_count
        ),
        (3, 1, 2, 1)
    );
    let scoped_kpi = project_kpi_for_scope(&report, Some("claude-code"));
    assert!(scoped_kpi.scoped_to_agent);
    assert_eq!(scoped_kpi.peak_catalog_tokens, 5_100);
    assert_eq!(
        (
            scoped_kpi.automatic_count,
            scoped_kpi.name_only_count,
            scoped_kpi.manual_or_conditional_count,
            scoped_kpi.disabled_count
        ),
        (3, 1, 2, 1)
    );
    assert_eq!(
        issue_count_for(&report, Some("claude-code"), AuditIssueKind::Stale),
        0
    );
    assert_eq!(
        global_instructions_totals(&report.global_instructions),
        (1, 2_048, 420)
    );

    assert_eq!(format_bytes(0), "0 B");
    assert_eq!(format_bytes(1024), "1.0 KB");
    assert_eq!(format_bytes(2_097_152), "2.0 MB");
    assert_eq!(classify_unused(&shared), UnusedDisplay::Days(5));
    let ts = format_timestamp(i64::MIN);
    assert_eq!(ts, "--");
    assert!(!ts.contains('\u{2014}'));
    assert_eq!(format_signed_count(180), "+180");
    assert_eq!(format_signed_count(-320), "-320");
    assert_eq!(format_signed_count(0), "0");
    assert_eq!(format_signed_bytes(1024), "+1.0 KB");
    assert_eq!(format_signed_bytes(-2048), "-2.0 KB");
    assert_eq!(format_signed_bytes(0), "0 B");
}

#[test]
fn prompt_and_versioned_exports_redact_home_and_forbid_em_dash() {
    let mut heavy = sample_item(
        "claude-code",
        "bloated-skill",
        240,
        4_500,
        2_097_152,
        Some(12),
        vec![AuditIssueKind::HeavyCatalog, AuditIssueKind::HeavyBody],
    );
    heavy.body_lines = 620;
    heavy.issue_details =
        vec!["Shadowed by `C:/fixture/.gemini/config/skills/bloated-skill` (FirstWins)".into()];
    assert!(is_prompt_eligible(&heavy));
    let prompt = build_optimization_prompt(&heavy, Some(std::path::Path::new("C:/fixture")));
    assert!(prompt.contains("skillport-audit"));
    assert!(prompt.contains("bloated-skill"));
    assert!(prompt.contains("~/claude-code/skills/bloated-skill"));
    assert!(prompt.contains("~/.gemini/config/skills/bloated-skill"));
    assert!(
        !prompt.contains("C:/fixture"),
        "home dir leaked in prompt: {prompt}"
    );
    assert!(!prompt.contains('\u{2014}'));

    assert_eq!(
        redact_home_path(
            "C:\\fixture\\.claude\\skills\\demo",
            Some(std::path::Path::new("C:/fixture"))
        ),
        "~/.claude/skills/demo"
    );

    let report = SkillAuditReport {
        schema_version: AUDIT_SCHEMA_VERSION,
        generated_at_ms: 1_760_000_000_000,
        unused_threshold_days: 30,
        include_projects: false,
        token_methodology: TOKEN_METHODOLOGY.into(),
        summary: AuditSummary {
            scanned_roots: 1,
            active_agents: 1,
            total_skill_instances: 1,
            unique_mounts: 1,
            unique_physical_skills: 1,
            total_physical_disk_bytes: 2_097_152,
            max_agent_catalog_tokens_estimate: 240,
            max_agent_id: Some("claude-code".into()),
            skills_with_issues: 1,
            optimizable_mounts: 1,
            automatic_count: 1,
            name_only_count: 0,
            manual_or_conditional_count: 0,
            disabled_count: 0,
            issue_counts: BTreeMap::new(),
        },
        agents: vec![AuditAgentSummary {
            agent_id: "claude-code".into(),
            display_name: "Claude Code".into(),
            roots: vec!["C:/fixture/claude-code/skills".into()],
            collision_policy: CollisionPolicy::KeepAll,
            skill_count: 1,
            automatic_count: 1,
            name_only_count: 0,
            manual_or_conditional_count: 0,
            disabled_count: 0,
            catalog_tokens_estimate: 240,
            estimated_catalog_bytes: 960,
            host_catalog_byte_limit: Some(8_000),
            included_count: Some(1),
            host_truncation_risk: false,
            budget_tier: BudgetTier::Ok,
            body_tokens_sum_estimate: 4_500,
            logical_disk_bytes: 2_097_152,
            usage_coverage: UsageCoverage::Available,
        }],
        skills: vec![heavy],
        global_instructions: Vec::new(),
        warnings: vec![AuditWarning {
            source: "C:/fixture/.claude/skills".into(),
            code: "root_read_failed".into(),
            message: "Failed to read C:/fixture/.claude/skills: denied".into(),
        }],
    };

    let json = format_snapshot_json(&report, Some(std::path::Path::new("C:/fixture"))).unwrap();
    assert!(
        !json.contains("C:/fixture"),
        "home dir leaked in JSON snapshot: {json}"
    );
    let val: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(val["schema_version"], 2);
    assert!(val["generated_at_utc"].as_str().unwrap().ends_with('Z'));
    assert_eq!(val["summary"]["total_physical_disk_bytes"], 2_097_152);
    assert_eq!(
        val["skills"][0]["instance_key"],
        "claude-code::~/claude-code/skills/bloated-skill"
    );
    assert!(val["skills"][0]["issue_details"][0]
        .as_str()
        .unwrap()
        .contains("~/.gemini/config/skills/bloated-skill"));
    assert!(val["warnings"][0]["message"]
        .as_str()
        .unwrap()
        .contains("~/.claude/skills"));

    let md = format_report_markdown(&report, Some(std::path::Path::new("C:/fixture")));
    assert!(md.contains("bloated-skill"));
    assert!(md.contains("~/claude-code/skills/bloated-skill"));
    assert!(!md.contains("C:/fixture"), "home dir leaked in md: {md}");
    assert!(!md.contains('\u{2014}'));
}
