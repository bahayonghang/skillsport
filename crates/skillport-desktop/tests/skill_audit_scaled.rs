//! Multi-scale bilingual mounted regression test for Skill Audit (SkillPort 2.11, SA-06 / #219).
//!
//! Exercises `Language::En` and `Language::Zh` across `80% / 100% / 150%` text
//! scales, expanded (default `232 px` & wide `320 px`) and collapsed (`52 px`)
//! sidebars, narrow single-pane (`< 940 px` content width) and wide split-pane
//! (`>= 940 px` content width) viewports, using Microsoft YaHei UI advance
//! widths (`usage_page/faces.rs`).
//!
//! Text scale and language are process-global, so this is a standalone test
//! binary with a single `#[test]`.

#[path = "usage_page/faces.rs"]
#[allow(dead_code)]
mod faces;
mod support;

use std::collections::BTreeMap;
use std::sync::Arc;

use gpui::{px, size, Bounds, Pixels, TestAppContext, TestDispatcher, VisualTestContext};
use skillport_core::services::skill_audit::{
    simulate_batch_plan, AuditAgentSummary, AuditBatchPlan, AuditBatchResult, AuditBatchSelection,
    AuditFileEntry, AuditGlobalInstruction, AuditIssueKind, AuditLinkType, AuditOptions,
    AuditSkillItem, AuditSourceKind, AuditSummary, AuditWarning, BudgetTier, CollisionPolicy,
    SkillArchiveRecord, SkillArchiveRestoreResult, SkillAuditReport, SkillOwnership,
    SkillVisibility, UsageCoverage, AUDIT_SCHEMA_VERSION, HOST_CATALOG_BYTE_LIMIT,
    TOKEN_METHODOLOGY,
};
use skillport_desktop::{
    i18n::{set_language, Language},
    models::{core_future::CoreFuture, skill_audit::SkillAuditSource},
    shell::route::Route,
    theme::{
        self,
        typography::{FontPreference, FontScale},
    },
};
use support::{
    shell::{mount_shell_with, settle, Harness, ShellOptions},
    ui::{click, press, redraw},
};

const ALL_HEAD_COLUMNS: [&str; 9] = [
    "select",
    "name",
    "visibility",
    "mount",
    "catalog",
    "body",
    "disk",
    "unused",
    "issues",
];

const ALWAYS_KEPT_COLUMNS: [&str; 4] = ["select", "name", "catalog", "disk"];

#[derive(Clone)]
struct ScaledAuditSource {
    report: SkillAuditReport,
}

impl ScaledAuditSource {
    fn new() -> Self {
        Self {
            report: build_scaled_report(),
        }
    }
}

impl SkillAuditSource for ScaledAuditSource {
    fn scan(&self, options: AuditOptions) -> CoreFuture<SkillAuditReport> {
        let mut report = self.report.clone();
        report.unused_threshold_days = options.unused_threshold_days;
        report.include_projects = options.include_projects;
        Box::pin(async move { Ok(report) })
    }

    fn simulate(
        &self,
        report: SkillAuditReport,
        selections: Vec<AuditBatchSelection>,
    ) -> CoreFuture<AuditBatchPlan> {
        Box::pin(async move { Ok(simulate_batch_plan(&report, &selections)) })
    }

    fn execute(&self, _plan: AuditBatchPlan) -> CoreFuture<AuditBatchResult> {
        Box::pin(async {
            Ok(AuditBatchResult {
                items: Vec::new(),
                succeeded_count: 0,
                skipped_drift_count: 0,
                blocked_count: 0,
                failed_count: 0,
            })
        })
    }

    fn list_archives(&self) -> CoreFuture<Vec<SkillArchiveRecord>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn restore_archive(&self, archive_id: String) -> CoreFuture<SkillArchiveRestoreResult> {
        Box::pin(async move {
            Ok(SkillArchiveRestoreResult {
                archive_id,
                restored_path: String::new(),
                content_sha256: String::new(),
                byte_size: 0,
            })
        })
    }

    fn trash_archive(&self, _archive_id: String) -> CoreFuture<()> {
        Box::pin(async { Ok(()) })
    }

    fn write_export(&self, _path: std::path::PathBuf, _content: String) -> CoreFuture<()> {
        Box::pin(async { Ok(()) })
    }
}

fn make_skill(
    agent: (&str, &str),
    slug: &str,
    name: &str,
    mount_key: &str,
    catalog: i64,
    disk: u64,
) -> AuditSkillItem {
    let (agent_id, agent_label) = agent;
    AuditSkillItem {
        display_key: format!("{agent_id}::{mount_key}"),
        mount_key: mount_key.into(),
        physical_key: Some(format!("C:/fixture/physical/{slug}")),
        agent_id: agent_id.into(),
        agent_label: agent_label.into(),
        affected_agents: vec![agent_id.into()],
        source_kind: AuditSourceKind::User,
        is_project: false,
        project_name: None,
        slug: slug.into(),
        name: name.into(),
        normalized_name: slug.to_ascii_lowercase(),
        path: mount_key.into(),
        root_path: format!("C:/fixture/{agent_id}/skills"),
        link_type: AuditLinkType::Symlink,
        broken_link_kind: None,
        symlink_target: Some(format!("C:/fixture/central/{slug}")),
        ownership: SkillOwnership::ManagedCentral,
        writable: true,
        write_block_reason: None,
        central_skill_id: Some(slug.into()),
        central_backed: true,
        central_content_matches: Some(true),
        is_platform_leftover: false,
        has_pending_recovery: false,
        repairable_central_uid: None,
        repairable_central_preview: None,
        visibility: SkillVisibility::Automatic,
        visibility_source: "default".into(),
        shadowed_by: None,
        shadows: Vec::new(),
        disk_bytes: disk,
        file_count: 8,
        disk_truncated: false,
        top_files: vec![
            AuditFileEntry {
                rel_path: "references/very-long-reference-guide-and-spec.md".into(),
                bytes: disk / 2,
            },
            AuditFileEntry {
                rel_path: "SKILL.md".into(),
                bytes: disk / 4,
            },
            AuditFileEntry {
                rel_path: "scripts/validate_budget.py".into(),
                bytes: disk / 8,
            },
            AuditFileEntry {
                rel_path: "assets/schema.json".into(),
                bytes: disk / 16,
            },
            AuditFileEntry {
                rel_path: "README.md".into(),
                bytes: disk / 32,
            },
        ],
        raw_catalog_tokens: Some(catalog),
        effective_catalog_tokens: catalog,
        estimated_catalog_bytes: (catalog.max(0) as u64) * 5,
        description_chars: 460,
        description_text: "Long description exercising truncation and static catalog token budgets across EN and ZH viewports.".into(),
        body_tokens: Some(4_200),
        body_lines: 540,
        skill_md_sha256: Some(format!("sha-{slug}")),
        usage_coverage: UsageCoverage::Available,
        call_count: Some(0),
        last_used_ms: None,
        unused_days_elapsed: Some(95),
        issues: vec![AuditIssueKind::HeavyCatalog, AuditIssueKind::Stale],
        issue_details: vec![
            "Catalog description exceeds 120 static tokens.".into(),
            "Never called under Claude Code (threshold 30d).".into(),
        ],
        observation_row_id: Some(format!("obs-{agent_id}-{slug}")),
    }
}

fn build_scaled_report() -> SkillAuditReport {
    let mut skills = Vec::new();

    // Row 0: shared Universal writable skill (Claude Code + Codex) with wide metrics.
    let mut shared_claude = make_skill(
        ("claude-code", "Claude Code"),
        "shared-heavy-optimizer",
        "shared-heavy-optimizer-with-long-name-中文长技能名",
        "C:/fixture/universal/skills/shared-heavy-optimizer",
        1_480,
        2_621_440,
    );
    shared_claude.affected_agents = vec!["claude-code".into(), "codex".into()];
    shared_claude.issues = vec![
        AuditIssueKind::HeavyCatalog,
        AuditIssueKind::HeavyBody,
        AuditIssueKind::HeavyDisk,
        AuditIssueKind::Stale,
    ];
    skills.push(shared_claude);

    // Row 1: local copy (ArchiveAndRemove) so StagingDock shows removed + archive bytes.
    let mut copy_skill = make_skill(
        ("claude-code", "Claude Code"),
        "local-copy-research",
        "local-copy-research-kit",
        "C:/fixture/claude-code/skills/local-copy-research",
        920,
        1_572_864,
    );
    copy_skill.link_type = AuditLinkType::Copy;
    copy_skill.symlink_target = None;
    copy_skill.ownership = SkillOwnership::ManagedLocal;
    copy_skill.central_backed = false;
    copy_skill.central_skill_id = None;
    copy_skill.central_content_matches = None;
    copy_skill.visibility = SkillVisibility::NameOnly;
    copy_skill.visibility_source = "claude:settings.skillOverrides=name-only".into();
    copy_skill.issues = vec![AuditIssueKind::HeavyDisk, AuditIssueKind::DuplicateOrShadow];
    skills.push(copy_skill);

    // Row 2: Codex shared mount + shadowed/disabled/manual variants.
    let mut shared_codex = make_skill(
        ("codex", "Codex"),
        "shared-heavy-optimizer",
        "shared-heavy-optimizer-with-long-name-中文长技能名",
        "C:/fixture/universal/skills/shared-heavy-optimizer",
        1_480,
        2_621_440,
    );
    shared_codex.affected_agents = vec!["claude-code".into(), "codex".into()];
    skills.push(shared_codex);

    let mut manual_skill = make_skill(
        ("codex", "Codex"),
        "manual-only-release-check",
        "manual-only-release-check",
        "C:/fixture/codex/skills/manual-only-release-check",
        0,
        163_840,
    );
    manual_skill.visibility = SkillVisibility::ManualOnly;
    manual_skill.visibility_source = "frontmatter:disable-model-invocation".into();
    manual_skill.issues.clear();
    skills.push(manual_skill);

    let mut plugin_skill = make_skill(
        ("claude-code", "Claude Code"),
        "readonly-plugin-audit",
        "readonly-plugin-audit",
        "C:/fixture/claude-code/plugins/readonly-plugin-audit",
        310,
        524_288,
    );
    plugin_skill.source_kind = AuditSourceKind::Plugin;
    plugin_skill.ownership = SkillOwnership::ReadOnlyPlugin;
    plugin_skill.writable = false;
    plugin_skill.write_block_reason = Some("read_only_plugin".into());
    plugin_skill.visibility = SkillVisibility::Conditional;
    plugin_skill.visibility_source = "frontmatter:paths".into();
    skills.push(plugin_skill);

    let mut disabled_skill = make_skill(
        ("antigravity", "Antigravity"),
        "disabled-shadowed-skill",
        "disabled-shadowed-skill",
        "C:/fixture/antigravity/skills/disabled-shadowed-skill",
        0,
        98_304,
    );
    disabled_skill.visibility = SkillVisibility::DisabledByHost;
    disabled_skill.visibility_source = "frontmatter:enabled=false".into();
    disabled_skill.shadowed_by =
        Some("C:/fixture/.gemini/config/skills/disabled-shadowed-skill".into());
    disabled_skill.usage_coverage = UsageCoverage::Unavailable;
    disabled_skill.call_count = None;
    disabled_skill.unused_days_elapsed = None;
    disabled_skill.issues = vec![AuditIssueKind::DuplicateOrShadow];
    skills.push(disabled_skill);

    for i in 0..16 {
        let slug = format!("extra-skill-{i:02}");
        skills.push(make_skill(
            ("claude-code", "Claude Code"),
            &slug,
            &format!("extra-skill-{i:02}"),
            &format!("C:/fixture/claude-code/skills/{slug}"),
            180 + (i as i64) * 10,
            65_536 * (i as u64 + 1),
        ));
    }

    let mut issue_counts = BTreeMap::new();
    let mut skills_with_issues = 0usize;
    for item in &skills {
        if !item.issues.is_empty() {
            skills_with_issues += 1;
            for &kind in &item.issues {
                *issue_counts.entry(kind).or_insert(0) += 1;
            }
        }
    }

    SkillAuditReport {
        schema_version: AUDIT_SCHEMA_VERSION,
        generated_at_ms: 1_760_000_000_000,
        unused_threshold_days: 30,
        include_projects: false,
        token_methodology: TOKEN_METHODOLOGY.into(),
        summary: AuditSummary {
            scanned_roots: 4,
            active_agents: 3,
            total_skill_instances: skills.len(),
            unique_mounts: skills.len() - 1,
            unique_physical_skills: skills.len() - 1,
            total_physical_disk_bytes: 18_874_368,
            max_agent_catalog_tokens_estimate: 5_840,
            max_agent_id: Some("claude-code".into()),
            skills_with_issues,
            optimizable_mounts: skills.iter().filter(|s| s.writable).count(),
            automatic_count: 19,
            name_only_count: 1,
            manual_or_conditional_count: 2,
            disabled_count: 1,
            issue_counts,
        },
        agents: vec![
            AuditAgentSummary {
                agent_id: "claude-code".into(),
                display_name: "Claude Code".into(),
                roots: vec![
                    "C:/fixture/claude-code/skills".into(),
                    "C:/fixture/universal/skills".into(),
                ],
                collision_policy: CollisionPolicy::KeepAll,
                skill_count: 19,
                automatic_count: 17,
                name_only_count: 1,
                manual_or_conditional_count: 1,
                disabled_count: 0,
                catalog_tokens_estimate: 5_840,
                estimated_catalog_bytes: 9_640,
                host_catalog_byte_limit: Some(HOST_CATALOG_BYTE_LIMIT),
                included_count: Some(14),
                host_truncation_risk: true,
                budget_tier: BudgetTier::Danger,
                body_tokens_sum_estimate: 42_000,
                logical_disk_bytes: 16_000_000,
                usage_coverage: UsageCoverage::Available,
            },
            AuditAgentSummary {
                agent_id: "codex".into(),
                display_name: "Codex".into(),
                roots: vec![
                    "C:/fixture/codex/skills".into(),
                    "C:/fixture/universal/skills".into(),
                ],
                collision_policy: CollisionPolicy::KeepAll,
                skill_count: 2,
                automatic_count: 1,
                name_only_count: 0,
                manual_or_conditional_count: 1,
                disabled_count: 0,
                catalog_tokens_estimate: 2_480,
                estimated_catalog_bytes: 5_120,
                host_catalog_byte_limit: Some(HOST_CATALOG_BYTE_LIMIT),
                included_count: Some(2),
                host_truncation_risk: false,
                budget_tier: BudgetTier::Warning,
                body_tokens_sum_estimate: 6_200,
                logical_disk_bytes: 2_785_280,
                usage_coverage: UsageCoverage::Available,
            },
            AuditAgentSummary {
                agent_id: "antigravity".into(),
                display_name: "Antigravity".into(),
                roots: vec![
                    "C:/fixture/.gemini/config/skills".into(),
                    "C:/fixture/universal/skills".into(),
                ],
                collision_policy: CollisionPolicy::FirstWins,
                skill_count: 1,
                automatic_count: 0,
                name_only_count: 0,
                manual_or_conditional_count: 0,
                disabled_count: 1,
                catalog_tokens_estimate: 0,
                estimated_catalog_bytes: 0,
                host_catalog_byte_limit: None,
                included_count: None,
                host_truncation_risk: false,
                budget_tier: BudgetTier::Ok,
                body_tokens_sum_estimate: 1_200,
                logical_disk_bytes: 98_304,
                usage_coverage: UsageCoverage::Unavailable,
            },
        ],
        skills,
        global_instructions: vec![
            AuditGlobalInstruction {
                agent_id: "claude-code".into(),
                label: "Claude Global Instructions".into(),
                path: "~/.claude/CLAUDE.md".into(),
                bytes: 6_400,
                lines: 145,
                static_tokens_estimate: 1_680,
                heavy_instruction: true,
            },
            AuditGlobalInstruction {
                agent_id: "codex".into(),
                label: "Codex Global Instructions".into(),
                path: "~/.codex/AGENTS.md".into(),
                bytes: 2_100,
                lines: 52,
                static_tokens_estimate: 520,
                heavy_instruction: false,
            },
        ],
        warnings: vec![AuditWarning {
            source: "codex:config.toml".into(),
            code: "parse_warning".into(),
            message: "Skipped unreadable plugin entry".into(),
        }],
    }
}

fn area(cx: &mut VisualTestContext, id: &str) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(Box::leak(id.to_owned().into_boxed_str()))
}

#[track_caller]
fn non_zero_bounds(cx: &mut VisualTestContext, id: &str, at: &str) -> Bounds<Pixels> {
    let b = area(cx, id).unwrap_or_else(|| panic!("{at}: missing element {id:?}"));
    assert!(
        b.size.width > px(0.) && b.size.height > px(0.),
        "{at}: {id:?} has zero/negative bounds {b:?}"
    );
    b
}

#[track_caller]
fn inside(cx: &mut VisualTestContext, inner: &str, outer: &str, at: &str) {
    let content = non_zero_bounds(cx, inner, at);
    let room = non_zero_bounds(cx, outer, at);
    assert!(
        content.left() >= room.left() - px(1.)
            && content.right() <= room.right() + px(1.)
            && content.top() >= room.top() - px(1.)
            && content.bottom() <= room.bottom() + px(1.),
        "{at}: {inner} {content:?} is clipped outside {outer} {room:?}"
    );
}

#[track_caller]
fn assert_no_pair_overlap(items: &[(&str, Bounds<Pixels>)], at: &str) {
    for (i, (id_a, a)) in items.iter().enumerate() {
        for (id_b, b) in items.iter().skip(i + 1) {
            let shrunk_a = Bounds {
                origin: gpui::point(a.origin.x + px(0.5), a.origin.y + px(0.5)),
                size: size(
                    (a.size.width - px(1.)).max(px(0.)),
                    (a.size.height - px(1.)).max(px(0.)),
                ),
            };
            let shrunk_b = Bounds {
                origin: gpui::point(b.origin.x + px(0.5), b.origin.y + px(0.5)),
                size: size(
                    (b.size.width - px(1.)).max(px(0.)),
                    (b.size.height - px(1.)).max(px(0.)),
                ),
            };
            assert!(
                !shrunk_a.intersects(&shrunk_b),
                "{at}: {id_a} {a:?} overlaps {id_b} {b:?}"
            );
        }
    }
}

fn tap(cx: &mut VisualTestContext, selector: &'static str) {
    redraw(cx);
    let center = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
        .center();
    click(cx, center.x, center.y);
}

fn resize(cx: &mut VisualTestContext, width: f32, height: f32) {
    cx.simulate_resize(size(px(width), px(height)));
    for _ in 0..3 {
        redraw(cx);
    }
}

fn mount_scaled<'a>(
    cx: &'a mut TestAppContext,
    source: &ScaledAuditSource,
) -> (Harness, &'a mut VisualTestContext) {
    mount_shell_with(
        cx,
        ShellOptions {
            start: Route::SkillAudit,
            skill_audit: Some(Arc::new(source.clone())),
            ..ShellOptions::default()
        },
    )
}

#[track_caller]
fn verify_viewport_geometry(
    cx: &mut VisualTestContext,
    viewport_w: f32,
    viewport_h: f32,
    expect_split: bool,
    at: &str,
) {
    // 1. Header sits cleanly inside viewport.
    let header = non_zero_bounds(cx, "audit-header", at);
    assert!(
        header.left() >= px(0.)
            && header.right() <= px(viewport_w) + px(1.)
            && header.top() >= px(0.)
            && header.bottom() <= px(viewport_h),
        "{at}: audit-header {header:?} escaped viewport {viewport_w}x{viewport_h}"
    );

    // 2. Scroll container and top-to-bottom non-overlapping main sections.
    let page = non_zero_bounds(cx, "audit-scroll", at);
    assert!(
        page.top() >= header.bottom() - px(1.),
        "{at}: audit-scroll {page:?} overlaps audit-header {header:?}"
    );

    let mut above = page.top();
    for section in [
        "audit-kpi-strip",
        "audit-agent-strip",
        "audit-warnings-strip",
        "audit-global-instructions",
        "audit-list-card",
    ] {
        let b = non_zero_bounds(cx, section, at);
        assert!(
            b.left() >= page.left() + px(23.) && b.right() <= page.right() - px(23.),
            "{at}: {section} {b:?} violated page padding inside {page:?}"
        );
        assert!(
            b.top() >= above - px(0.5),
            "{at}: {section} {b:?} overlapped previous section ending at {above:?}"
        );
        above = b.bottom();
    }

    // 3. Segmented KPI strip: 4 segments left-to-right with contained display values.
    let kpi_segs = [
        ("audit-kpi-disk", "audit-kpi-disk-val"),
        ("audit-kpi-catalog", "audit-kpi-catalog-val"),
        ("audit-kpi-issues", "audit-kpi-issues-val"),
        ("audit-kpi-budget", "audit-kpi-budget-val"),
    ];
    let mut prev_right = px(-1.);
    for (seg, val) in kpi_segs {
        inside(cx, seg, "audit-kpi-strip", at);
        inside(cx, val, seg, at);
        let seg_b = non_zero_bounds(cx, seg, at);
        assert!(
            seg_b.left() >= prev_right - px(0.5),
            "{at}: KPI segment {seg} {seg_b:?} overlapped previous segment right {prev_right:?}"
        );
        prev_right = seg_b.right();
    }

    // 4. Agent scope bar + `> 8 KB` truncation badge have zero mutual overlap.
    let scope_items: Vec<(&str, Bounds<Pixels>)> = [
        "audit-agent-all",
        "audit-agent-claude-code",
        "audit-truncation-claude-code",
        "audit-agent-codex",
        "audit-agent-antigravity",
    ]
    .into_iter()
    .map(|id| {
        inside(cx, id, "audit-agent-strip", at);
        (id, non_zero_bounds(cx, id, at))
    })
    .collect();
    assert_no_pair_overlap(&scope_items, at);

    // 5. Filter controls mount cleanly above list card without overlap.
    let list_card = non_zero_bounds(cx, "audit-list-card", at);
    let filter_items: Vec<(&str, Bounds<Pixels>)> = [
        "audit-issue-all",
        "audit-issue-stale",
        "audit-issue-heavy-catalog",
        "audit-include-projects",
        "audit-search",
    ]
    .into_iter()
    .map(|id| {
        let b = non_zero_bounds(cx, id, at);
        assert!(
            b.left() >= page.left() + px(23.) && b.right() <= page.right() - px(23.),
            "{at}: filter {id} {b:?} clipped outside {page:?}"
        );
        assert!(
            b.bottom() <= list_card.top() + px(1.),
            "{at}: filter {id} {b:?} overlapped audit-list-card {list_card:?}"
        );
        (id, b)
    })
    .collect();
    assert_no_pair_overlap(&filter_items, at);

    // 6. Table columns: preserved columns always shown, ordered left-to-right without overlap.
    let mut shown_heads = Vec::new();
    for col in ALL_HEAD_COLUMNS {
        let id = format!("audit-table-head-{col}");
        if let Some(b) = area(cx, &id) {
            assert!(
                b.size.width > px(0.) && b.size.height > px(0.),
                "{at}: table head {id} has zero bounds {b:?}"
            );
            inside(cx, &id, "audit-list-card", at);
            shown_heads.push((col, b));
        }
    }
    for required in ALWAYS_KEPT_COLUMNS {
        assert!(
            shown_heads.iter().any(|(c, _)| *c == required),
            "{at}: required table column {required:?} was collapsed; shown={shown_heads:?}"
        );
    }
    for pair in shown_heads.windows(2) {
        assert!(
            pair[0].1.right() <= pair[1].1.left() + px(0.5),
            "{at}: table header {:?} {:?} overlapped {:?} {:?}",
            pair[0].0,
            pair[0].1,
            pair[1].0,
            pair[1].1
        );
    }

    // 7. Table rows stack strictly below header inside `audit-list-card` without overlapping.
    let head_bottom = shown_heads[0].1.bottom();
    let mut row_above = head_bottom;
    for row_idx in 0..3 {
        let row_id = format!("audit-row-{row_idx}");
        let rb = non_zero_bounds(cx, &row_id, at);
        assert!(
            rb.left() >= list_card.left() && rb.right() <= list_card.right() + px(1.),
            "{at}: {row_id} {rb:?} clipped horizontally by audit-list-card {list_card:?}"
        );
        assert!(
            rb.top() >= row_above - px(0.5),
            "{at}: {row_id} {rb:?} overlapped previous row/header at {row_above:?}"
        );
        row_above = rb.bottom();
    }

    // 8. Responsive split (`>= 940 px` content width) vs narrow single-pane.
    if expect_split {
        let inspector = non_zero_bounds(cx, "audit-inspector", at);
        assert!(
            list_card.right() <= inspector.left() + px(0.5),
            "{at}: audit-list-card {list_card:?} overlapped audit-inspector {inspector:?}"
        );
        assert!(
            inspector.right() <= page.right() - px(23.),
            "{at}: audit-inspector {inspector:?} clipped right edge of {page:?}"
        );
    } else {
        assert!(
            area(cx, "audit-inspector").is_none(),
            "{at}: narrow single-pane should not mount split audit-inspector before clicking a row"
        );
    }

    // 9. Visible Layer 4 StagingDock fits inside the results viewport with non-overlapping slots
    // and never collides with the header or KPI strip.
    let dock = non_zero_bounds(cx, "audit-bulk-dock", at);
    assert!(
        dock.left() >= page.left() - px(1.)
            && dock.right() <= page.right() + px(1.)
            && dock.top() >= header.bottom()
            && dock.bottom() <= px(viewport_h) + px(1.),
        "{at}: audit-bulk-dock {dock:?} escaped viewport {viewport_w}x{viewport_h} / page {page:?}"
    );
    let kpi = non_zero_bounds(cx, "audit-kpi-strip", at);
    assert!(
        dock.top() >= kpi.bottom(),
        "{at}: audit-bulk-dock {dock:?} overlapped audit-kpi-strip {kpi:?}"
    );
    let dock_slots: Vec<(&str, Bounds<Pixels>)> = [
        "audit-bulk-count",
        "audit-bulk-shared",
        "audit-bulk-deltas",
        "audit-bulk-review",
        "audit-bulk-clear",
    ]
    .into_iter()
    .map(|id| {
        inside(cx, id, "audit-bulk-dock", at);
        (id, non_zero_bounds(cx, id, at))
    })
    .collect();
    assert_no_pair_overlap(&dock_slots, at);
}

#[test]
fn skill_audit_scales_cleanly_across_bilingual_widths_and_sidebars() {
    let cx = &mut TestAppContext::build_with_text_system(
        TestDispatcher::new(0),
        None,
        Arc::new(faces::Faces),
    );
    let source = ScaledAuditSource::new();
    let (h, window) = mount_scaled(cx, &source);
    settle(window, |cx| h.skill_audit.read(cx).report().is_some());
    resize(window, 1440., 1000.);

    // Default sort is Catalog descending, so Row 0 (Claude) and Row 1 (Codex) share
    // the same Universal `mount_key` (1_480 tok) while Row 2 is the local Copy (920 tok).
    // Staging Row 0 and Row 2 yields 2 distinct mounts so `StagingDock` renders the
    // count pill, shared-agents badge, net disk + archive + catalog deltas, Review & Execute,
    // and Clear across the entire matrix.
    tap(window, "audit-row-check-0");
    tap(window, "audit-row-check-2");
    settle(window, |cx| {
        let m = h.skill_audit.read(cx);
        !m.is_simulating() && m.staged_plan().is_some()
    });
    assert_eq!(h.skill_audit.read_with(window, |m, _| m.staged_count()), 2);

    for percent in [80, 100, 150] {
        let pref = FontPreference {
            scale: FontScale::from_percent(percent).unwrap(),
            ..Default::default()
        };
        window.update(|_, cx| theme::set_font_preference(pref, cx));

        for language in [Language::En, Language::Zh] {
            set_language(language);
            let set_sidebar_w = |window: &mut VisualTestContext, width: u16| {
                h.settings
                    .update(window, |s, cx| s.set_sidebar_width(width, cx));
            };

            // A. Sidebar expanded (default 232 px):
            //   - 760: content = 760 - 232 - 48 = 480 < 940 (narrow single-pane)
            //   - 1040: content = 1040 - 232 - 48 = 760 < 940 (narrow single-pane)
            //   - 1280: content = 1280 - 232 - 48 = 1000 >= 940 (wide split-pane)
            //   - 1440: content = 1440 - 232 - 48 = 1160 >= 940 (wide split-pane)
            set_sidebar_w(window, 232);
            for (width, expect_split) in
                [(760., false), (1040., false), (1280., true), (1440., true)]
            {
                resize(window, width, 1000.);
                let at = format!("{language:?} {percent}% {width}x1000 sidebar=expanded(232)");
                verify_viewport_geometry(window, width, 1000., expect_split, &at);
            }

            // Exercise narrow single-pane inspector open & close at 1040x1000 (expanded sidebar).
            resize(window, 1040., 1000.);
            let narrow_at = format!("{language:?} {percent}% 1040x1000 narrow inspector");
            tap(window, "audit-row-0");
            let narrow_page = non_zero_bounds(window, "audit-scroll", &narrow_at);
            let narrow_insp = non_zero_bounds(window, "audit-inspector", &narrow_at);
            assert!(
                narrow_insp.left() >= narrow_page.left() + px(23.)
                    && narrow_insp.right() <= narrow_page.right() - px(23.),
                "{narrow_at}: narrow audit-inspector {narrow_insp:?} clipped outside {narrow_page:?}"
            );
            non_zero_bounds(window, "audit-inspector-close", &narrow_at);
            tap(window, "audit-inspector-close");
            non_zero_bounds(window, "audit-list-card", &narrow_at);

            // B. Sidebar expanded at maximum width (320 px) on narrow 760 and wide 1440.
            set_sidebar_w(window, 320);
            for (width, expect_split) in [(760., false), (1440., true)] {
                resize(window, width, 1000.);
                let at = format!("{language:?} {percent}% {width}x1000 sidebar=wide(320)");
                verify_viewport_geometry(window, width, 1000., expect_split, &at);
            }
            set_sidebar_w(window, 232);

            // C. Sidebar collapsed (52 px rail via Ctrl+B):
            //   - 760: content = 760 - 52 - 48 = 660 < 940 (narrow single-pane)
            //   - 1040: content = 1040 - 52 - 48 = 940 >= 940 (wide split-pane!)
            //   - 1280: content = 1280 - 52 - 48 = 1180 >= 940 (wide split-pane)
            //   - 1440: content = 1440 - 52 - 48 = 1340 >= 940 (wide split-pane)
            press(window, "ctrl-b");
            for (width, expect_split) in
                [(760., false), (1040., true), (1280., true), (1440., true)]
            {
                resize(window, width, 1000.);
                let at = format!("{language:?} {percent}% {width}x1000 sidebar=collapsed(52)");
                verify_viewport_geometry(window, width, 1000., expect_split, &at);
            }
            // Restore expanded sidebar for next iteration.
            press(window, "ctrl-b");
        }
    }

    // At 100% scale and 2048 px width, every column in the Skill Audit table fits.
    window.update(|_, cx| {
        theme::set_font_preference(
            FontPreference {
                scale: FontScale::from_percent(100).unwrap(),
                ..Default::default()
            },
            cx,
        )
    });
    set_language(Language::En);
    resize(window, 2048., 1000.);
    for col in ALL_HEAD_COLUMNS {
        non_zero_bounds(
            window,
            &format!("audit-table-head-{col}"),
            "En 100% 2048x1000 full columns",
        );
    }

    cx.run_until_parked();
    cx.quit();
}
