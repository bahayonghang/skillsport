//! Mounted GPUI tests for the SkillPort 2.11 Skill Audit workbench (SA-04):
//! Local-only target guard, loading/ready/error/empty states, stale async reply
//! cancellation, wide split vs narrow single-pane restore, 4-group KPI strip,
//! `> 8 KB` truncation badge, 6 issue filters, `30/60/90d` and include-projects
//! toggles, global instructions bar, and keyboard navigation.

mod support;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{
    point, px, size, Modifiers, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext,
};
use skillport_core::ipc_error::IpcError;
use skillport_core::services::skill_audit::{
    simulate_batch_plan, AuditAgentSummary, AuditBatchPlan, AuditBatchResult, AuditBatchSelection,
    AuditFileEntry, AuditGlobalInstruction, AuditIssueKind, AuditLinkType, AuditOptions,
    AuditSkillItem, AuditSourceKind, AuditSummary, AuditWarning, BudgetTier, CollisionPolicy,
    SkillArchiveRecord, SkillArchiveRestoreResult, SkillAuditReport, SkillOwnership,
    SkillVisibility, UsageCoverage, AUDIT_SCHEMA_VERSION, HOST_CATALOG_BYTE_LIMIT,
    TOKEN_METHODOLOGY,
};
use skillport_core::targets::{TargetKind, TargetSummary};
use skillport_desktop::models::core_future::CoreFuture;
use skillport_desktop::models::skill_audit::SkillAuditSource;
use skillport_desktop::models::target::{local_target, TargetSource};
use skillport_desktop::shell::route::Route;
use support::shell::{mount_shell_with, settle, Harness, ShellOptions};
use support::ui::{accessible_tree, bounds, click, press, redraw};

fn make_skill(
    agent: (&str, &str),
    slug: &str,
    visibility: SkillVisibility,
    effective_catalog_tokens: i64,
    body_tokens: i64,
    disk_bytes: u64,
    issues: Vec<AuditIssueKind>,
) -> AuditSkillItem {
    let (agent_id, agent_label) = agent;
    let mount_key = format!("C:/fixture/{agent_id}/skills/{slug}");
    let display_key = format!("{agent_id}::{mount_key}");
    AuditSkillItem {
        display_key,
        mount_key: mount_key.clone(),
        physical_key: Some(format!("C:/fixture/physical/{slug}")),
        agent_id: agent_id.into(),
        agent_label: agent_label.into(),
        affected_agents: vec![agent_id.into()],
        source_kind: AuditSourceKind::User,
        is_project: false,
        project_name: None,
        slug: slug.into(),
        name: slug.into(),
        normalized_name: slug.to_ascii_lowercase(),
        path: mount_key,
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
        visibility,
        visibility_source: "frontmatter".into(),
        shadowed_by: None,
        shadows: Vec::new(),
        disk_bytes,
        file_count: 4,
        disk_truncated: false,
        top_files: vec![
            AuditFileEntry {
                rel_path: "SKILL.md".into(),
                bytes: 4_096,
            },
            AuditFileEntry {
                rel_path: "references/guide.md".into(),
                bytes: disk_bytes.saturating_sub(4_096),
            },
        ],
        raw_catalog_tokens: Some(effective_catalog_tokens.max(40)),
        effective_catalog_tokens,
        estimated_catalog_bytes: (effective_catalog_tokens.max(0) as u64) * 4,
        description_chars: 120,
        description_text: format!("Audit description for {slug}"),
        body_tokens: Some(body_tokens),
        body_lines: 180,
        skill_md_sha256: Some("abc123".into()),
        usage_coverage: UsageCoverage::Available,
        call_count: Some(2),
        last_used_ms: Some(1_700_000_000_000),
        unused_days_elapsed: Some(45),
        issues,
        issue_details: vec!["Synthetic diagnostic reason".into()],
        observation_row_id: Some(format!("obs-{slug}")),
    }
}

fn sample_report(options: &AuditOptions) -> SkillAuditReport {
    let mut s1 = make_skill(
        ("claude-code", "Claude Code"),
        "alpha-heavy-catalog",
        SkillVisibility::Automatic,
        320,
        4_200,
        2_097_152,
        vec![
            AuditIssueKind::HeavyCatalog,
            AuditIssueKind::HeavyBody,
            AuditIssueKind::HeavyDisk,
        ],
    );
    s1.body_lines = 640;
    s1.affected_agents = vec!["claude-code".into(), "codex".into()];
    s1.issue_details = vec![
        "Catalog tokens exceed 120 static estimate".into(),
        "Body exceeds 500 lines (640 lines)".into(),
        "Directory exceeds 1 MiB".into(),
    ];

    let mut s2 = make_skill(
        ("claude-code", "Claude Code"),
        "beta-manual-stale",
        SkillVisibility::ManualOnly,
        0,
        800,
        65_536,
        vec![AuditIssueKind::Stale],
    );
    s2.visibility_source = "frontmatter:disable-model-invocation".into();
    s2.unused_days_elapsed = Some(75);

    let mut s3 = make_skill(
        ("codex", "Codex"),
        "gamma-shadowed-alias",
        SkillVisibility::NameOnly,
        24,
        500,
        32_768,
        vec![AuditIssueKind::DuplicateOrShadow],
    );
    s3.link_type = AuditLinkType::Alias;
    s3.ownership = SkillOwnership::ParentAlias;
    s3.writable = false;
    s3.write_block_reason = Some("Parent directory symlink alias".into());
    s3.shadowed_by = Some("C:/fixture/codex/primary/gamma-shadowed-alias".into());
    s3.effective_catalog_tokens = 0;

    let mut s4 = make_skill(
        ("codex", "Codex"),
        "delta-broken-disabled",
        SkillVisibility::DisabledByHost,
        0,
        0,
        0,
        vec![AuditIssueKind::BrokenOrLeftover],
    );
    s4.visibility_source = "codex-config:disabled".into();
    s4.link_type = AuditLinkType::BrokenLink;
    s4.repairable_central_uid = Some("central-delta-uid".into());
    s4.usage_coverage = UsageCoverage::Unavailable;
    s4.unused_days_elapsed = None;

    let mut skills = vec![s1, s2, s3, s4];
    if options.include_projects {
        let mut p1 = make_skill(
            ("claude-code", "Claude Code"),
            "epsilon-project-skill",
            SkillVisibility::Conditional,
            0,
            600,
            16_384,
            vec![],
        );
        p1.is_project = true;
        p1.project_name = Some("demo-repo".into());
        p1.writable = false;
        p1.write_block_reason = Some("Project skills are read-only in Skill Audit".into());
        skills.push(p1);
    }

    let mut issue_counts = BTreeMap::new();
    for item in &skills {
        for &issue in &item.issues {
            *issue_counts.entry(issue).or_insert(0) += 1;
        }
    }

    SkillAuditReport {
        schema_version: AUDIT_SCHEMA_VERSION,
        generated_at_ms: 1_760_000_000_000,
        unused_threshold_days: options.unused_threshold_days,
        include_projects: options.include_projects,
        token_methodology: TOKEN_METHODOLOGY.into(),
        summary: AuditSummary {
            scanned_roots: 3,
            active_agents: 2,
            total_skill_instances: skills.len(),
            unique_mounts: skills.len(),
            unique_physical_skills: 3,
            total_physical_disk_bytes: 2_195_456,
            max_agent_catalog_tokens_estimate: 5_240,
            max_agent_id: Some("claude-code".into()),
            skills_with_issues: 4,
            optimizable_mounts: 3,
            automatic_count: 1,
            name_only_count: 1,
            manual_or_conditional_count: if options.include_projects { 2 } else { 1 },
            disabled_count: 1,
            issue_counts,
        },
        agents: vec![
            AuditAgentSummary {
                agent_id: "claude-code".into(),
                display_name: "Claude Code".into(),
                roots: vec!["C:/fixture/claude-code/skills".into()],
                collision_policy: CollisionPolicy::KeepAll,
                skill_count: if options.include_projects { 3 } else { 2 },
                automatic_count: 1,
                name_only_count: 0,
                manual_or_conditional_count: if options.include_projects { 2 } else { 1 },
                disabled_count: 0,
                catalog_tokens_estimate: 5_240,
                estimated_catalog_bytes: 8_420,
                host_catalog_byte_limit: Some(HOST_CATALOG_BYTE_LIMIT),
                included_count: Some(18),
                host_truncation_risk: true,
                budget_tier: BudgetTier::Danger,
                body_tokens_sum_estimate: 5_000,
                logical_disk_bytes: 2_162_688,
                usage_coverage: UsageCoverage::Available,
            },
            AuditAgentSummary {
                agent_id: "codex".into(),
                display_name: "Codex".into(),
                roots: vec!["C:/fixture/codex/skills".into()],
                collision_policy: CollisionPolicy::KeepAll,
                skill_count: 2,
                automatic_count: 0,
                name_only_count: 1,
                manual_or_conditional_count: 0,
                disabled_count: 1,
                catalog_tokens_estimate: 2_150,
                estimated_catalog_bytes: 3_100,
                host_catalog_byte_limit: Some(HOST_CATALOG_BYTE_LIMIT),
                included_count: Some(2),
                host_truncation_risk: false,
                budget_tier: BudgetTier::Warning,
                body_tokens_sum_estimate: 500,
                logical_disk_bytes: 32_768,
                usage_coverage: UsageCoverage::Unavailable,
            },
        ],
        skills,
        global_instructions: vec![AuditGlobalInstruction {
            agent_id: "claude-code".into(),
            label: "CLAUDE.md".into(),
            path: "C:/fixture/.claude/CLAUDE.md".into(),
            bytes: 6_400,
            lines: 140,
            static_tokens_estimate: 1_720,
            heavy_instruction: true,
        }],
        warnings: vec![AuditWarning {
            source: "codex-plugins".into(),
            code: "plugin_config_unreadable".into(),
            message: "Skipped unreadable plugin config".into(),
        }],
    }
}

fn empty_report(options: &AuditOptions) -> SkillAuditReport {
    SkillAuditReport {
        schema_version: AUDIT_SCHEMA_VERSION,
        generated_at_ms: 1_760_000_000_000,
        unused_threshold_days: options.unused_threshold_days,
        include_projects: options.include_projects,
        token_methodology: TOKEN_METHODOLOGY.into(),
        summary: AuditSummary {
            scanned_roots: 1,
            active_agents: 0,
            total_skill_instances: 0,
            unique_mounts: 0,
            unique_physical_skills: 0,
            total_physical_disk_bytes: 0,
            max_agent_catalog_tokens_estimate: 0,
            max_agent_id: None,
            skills_with_issues: 0,
            optimizable_mounts: 0,
            automatic_count: 0,
            name_only_count: 0,
            manual_or_conditional_count: 0,
            disabled_count: 0,
            issue_counts: BTreeMap::new(),
        },
        agents: Vec::new(),
        skills: Vec::new(),
        global_instructions: Vec::new(),
        warnings: Vec::new(),
    }
}

#[derive(Clone, Default)]
struct FakeAuditState {
    calls: Vec<AuditOptions>,
    held: bool,
    fail: bool,
    empty: bool,
    hold_seq: Vec<Arc<Mutex<bool>>>,
}

#[derive(Clone, Default)]
struct FakeAuditSource(Arc<Mutex<FakeAuditState>>);

impl FakeAuditSource {
    fn held() -> Self {
        let s = Self::default();
        s.0.lock().unwrap().held = true;
        s
    }

    fn set_held(&self, held: bool) {
        self.0.lock().unwrap().held = held;
    }

    fn set_fail(&self, fail: bool) {
        self.0.lock().unwrap().fail = fail;
    }

    fn set_empty(&self, empty: bool) {
        self.0.lock().unwrap().empty = empty;
    }

    fn push_gate(&self) -> Arc<Mutex<bool>> {
        let gate = Arc::new(Mutex::new(false));
        self.0.lock().unwrap().hold_seq.push(gate.clone());
        gate
    }

    fn calls(&self) -> Vec<AuditOptions> {
        self.0.lock().unwrap().calls.clone()
    }
}

impl SkillAuditSource for FakeAuditSource {
    fn scan(&self, options: AuditOptions) -> CoreFuture<SkillAuditReport> {
        let gate = {
            let mut st = self.0.lock().unwrap();
            st.calls.push(options.clone());
            if !st.hold_seq.is_empty() {
                Some(st.hold_seq.remove(0))
            } else {
                None
            }
        };
        let state = self.0.clone();
        Box::pin(async move {
            if let Some(gate) = gate {
                while !*gate.lock().unwrap() {
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            } else {
                while state.lock().unwrap().held {
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            }
            let (fail, empty) = {
                let st = state.lock().unwrap();
                (st.fail, st.empty)
            };
            if fail {
                return Err(IpcError::new(
                    "skill_audit.scan_failed",
                    "Local audit scan failed",
                    true,
                ));
            }
            if empty {
                Ok(empty_report(&options))
            } else {
                Ok(sample_report(&options))
            }
        })
    }

    fn simulate(
        &self,
        report: SkillAuditReport,
        selections: Vec<AuditBatchSelection>,
    ) -> CoreFuture<AuditBatchPlan> {
        Box::pin(async move { Ok(simulate_batch_plan(&report, &selections)) })
    }

    fn execute(&self, _plan: AuditBatchPlan) -> CoreFuture<AuditBatchResult> {
        Box::pin(async move {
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
        Box::pin(async move { Ok(Vec::new()) })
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
        Box::pin(async move { Ok(()) })
    }

    fn write_export(&self, _path: std::path::PathBuf, _content: String) -> CoreFuture<()> {
        Box::pin(async move { Ok(()) })
    }
}

struct RemoteStartTargets {
    active: Mutex<String>,
}

impl RemoteStartTargets {
    fn wsl() -> Self {
        Self {
            active: Mutex::new("wsl-ubuntu".into()),
        }
    }

    fn ssh() -> Self {
        Self {
            active: Mutex::new("ssh-lab".into()),
        }
    }
}

impl TargetSource for RemoteStartTargets {
    fn list(&self) -> CoreFuture<Vec<TargetSummary>> {
        let active = self.active.lock().unwrap().clone();
        Box::pin(async move {
            let mut local = local_target();
            local.is_active = active == "local";
            let wsl = TargetSummary {
                id: "wsl-ubuntu".into(),
                kind: TargetKind::Wsl,
                label: "Ubuntu".into(),
                is_active: active == "wsl-ubuntu",
                ..local_target()
            };
            let ssh = TargetSummary {
                id: "ssh-lab".into(),
                kind: TargetKind::Ssh,
                label: "Test Lab".into(),
                host: Some("lab.internal".into()),
                is_active: active == "ssh-lab",
                ..local_target()
            };
            Ok(vec![local, wsl, ssh])
        })
    }

    fn activate(&self, target: String) -> CoreFuture<TargetSummary> {
        *self.active.lock().unwrap() = target.clone();
        Box::pin(async move {
            Ok(if target == "wsl-ubuntu" {
                TargetSummary {
                    id: "wsl-ubuntu".into(),
                    kind: TargetKind::Wsl,
                    label: "Ubuntu".into(),
                    is_active: true,
                    ..local_target()
                }
            } else if target == "ssh-lab" {
                TargetSummary {
                    id: "ssh-lab".into(),
                    kind: TargetKind::Ssh,
                    label: "Test Lab".into(),
                    host: Some("lab.internal".into()),
                    is_active: true,
                    ..local_target()
                }
            } else {
                local_target()
            })
        })
    }

    fn probe_ssh(&self, _: String) -> CoreFuture<bool> {
        Box::pin(async { Ok(true) })
    }
}

fn has(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    redraw(cx);
    cx.debug_bounds(selector).is_some()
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

fn mount_audit<'a>(
    cx: &'a mut TestAppContext,
    source: &FakeAuditSource,
    target_source: Option<Arc<dyn TargetSource>>,
) -> (Harness, &'a mut VisualTestContext) {
    mount_shell_with(
        cx,
        ShellOptions {
            start: Route::SkillAudit,
            skill_audit: Some(Arc::new(source.clone())),
            target_source,
            ..ShellOptions::default()
        },
    )
}

fn a11y_labels(cx: &mut VisualTestContext) -> Vec<String> {
    cx.simulate_accessibility_activation();
    redraw(cx);
    let tree = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("accessibility tree is active");
    accessible_tree(&tree)["nodes"]
        .as_object()
        .unwrap()
        .values()
        .filter_map(|node| {
            let label = node["aria"]["label"].as_str().unwrap_or_default();
            let value = node["aria"]["value"].as_str().unwrap_or_default();
            if !value.is_empty() {
                Some(value.to_owned())
            } else if !label.is_empty() {
                Some(label.to_owned())
            } else {
                None
            }
        })
        .collect()
}

#[gpui::test]
fn non_local_targets_block_scan_and_switch_to_local_triggers_audit(cx: &mut TestAppContext) {
    for target in [RemoteStartTargets::wsl(), RemoteStartTargets::ssh()] {
        let source = FakeAuditSource::default();
        let (harness, vcx) = mount_audit(cx, &source, Some(Arc::new(target)));
        assert!(has(vcx, "audit-local-only"));
        assert!(has(vcx, "audit-switch-local"));
        assert!(
            source.calls().is_empty(),
            "must NOT invoke Local audit scan while on remote target"
        );

        tap(vcx, "audit-switch-local");
        settle(vcx, |cx| {
            harness.target.read(cx).state().active().id == "local"
                && harness.skill_audit.read(cx).report().is_some()
        });
        assert!(!has(vcx, "audit-local-only"));
        assert!(has(vcx, "audit-kpi-strip"));
        assert_eq!(source.calls().len(), 1);
    }
}

#[gpui::test]
fn local_loading_skeleton_error_retry_and_empty_states(cx: &mut TestAppContext) {
    let source = FakeAuditSource::held();
    let (harness, vcx) = mount_audit(cx, &source, None);
    assert!(has(vcx, "audit-loading"));
    assert!(has(vcx, "audit-kpi-strip"));

    // Fail the initial scan -> error state with retry
    source.set_fail(true);
    source.set_held(false);
    settle(vcx, |cx| {
        matches!(
            harness.skill_audit.read(cx).state(),
            skillport_desktop::models::skill_audit::LoadState::Error(_)
        )
    });
    assert!(has(vcx, "audit-error"));
    assert!(has(vcx, "audit-retry"));

    // Retry with empty result -> empty state
    source.set_fail(false);
    source.set_empty(true);
    tap(vcx, "audit-retry");
    settle(vcx, |cx| harness.skill_audit.read(cx).report().is_some());
    assert!(has(vcx, "audit-empty"));

    // Re-audit with populated report -> ready workbench
    source.set_empty(false);
    tap(vcx, "audit-refresh");
    settle(vcx, |cx| {
        harness
            .skill_audit
            .read(cx)
            .report()
            .is_some_and(|r| !r.skills.is_empty())
    });
    assert!(has(vcx, "audit-list-card"));
    assert!(has(vcx, "audit-row-0"));
}

#[gpui::test]
fn stale_async_replies_are_ignored_across_rapid_rescans_and_target_switches(
    cx: &mut TestAppContext,
) {
    let source = FakeAuditSource::default();
    let gate_old = source.push_gate();
    let gate_new = source.push_gate();
    let (harness, vcx) = mount_audit(cx, &source, None);
    assert_eq!(source.calls().len(), 1);
    assert_eq!(source.calls()[0].unused_threshold_days, 30);

    // Trigger rapid re-scan with 90d before the 30d scan finishes
    harness
        .skill_audit
        .update(vcx, |m, cx| m.set_unused_days(90, cx));
    redraw(vcx);
    assert_eq!(source.calls().len(), 2);
    assert_eq!(source.calls()[1].unused_threshold_days, 90);

    // Release newer 90d first, then release stale 30d
    *gate_new.lock().unwrap() = true;
    settle(vcx, |cx| {
        harness
            .skill_audit
            .read(cx)
            .report()
            .is_some_and(|r| r.unused_threshold_days == 90)
    });
    *gate_old.lock().unwrap() = true;
    for _ in 0..10 {
        redraw(vcx);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        harness
            .skill_audit
            .read_with(vcx, |m, _| m.report().unwrap().unused_threshold_days),
        90,
        "stale 30d reply must not overwrite 90d snapshot"
    );

    // Start another pending scan, switch away to WSL before it resolves, then release it
    let gate_switch = source.push_gate();
    harness.skill_audit.update(vcx, |m, cx| m.scan(cx));
    redraw(vcx);
    harness
        .target
        .update(vcx, |m, cx| m.switch("wsl-ubuntu", cx));
    settle(vcx, |cx| {
        harness.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    *gate_switch.lock().unwrap() = true;
    for _ in 0..10 {
        redraw(vcx);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(has(vcx, "audit-local-only"));
    assert!(harness
        .skill_audit
        .read_with(vcx, |m, _| m.report().is_none()));
}

#[gpui::test]
fn wide_split_and_narrow_single_pane_restore_filter_sort_scroll_and_focus(cx: &mut TestAppContext) {
    let source = FakeAuditSource::default();
    let (harness, vcx) = mount_audit(cx, &source, None);
    settle(vcx, |cx| harness.skill_audit.read(cx).report().is_some());

    // Wide viewport (>= 940 px content width: 1280 - 232 - 48 = 1000 px)
    resize(vcx, 1280., 800.);
    assert!(has(vcx, "audit-list-card"));
    assert!(has(vcx, "audit-inspector"));
    let list_box = bounds(vcx, "audit-list-card");
    let insp_box = bounds(vcx, "audit-inspector");
    assert!(
        list_box.right() <= insp_box.left(),
        "wide split must place list left of inspector"
    );

    // Apply a filter + sort before switching to narrow
    tap(vcx, "audit-agent-claude-code");
    tap(vcx, "audit-table-head-name");
    redraw(vcx);
    assert!(has(vcx, "audit-row-0"));
    assert!(has(vcx, "audit-row-1"));
    assert!(
        !has(vcx, "audit-row-2"),
        "claude-code filter leaves 2 skills"
    );

    // Narrow viewport (< 940 px content width: 1000 - 232 - 48 = 720 px)
    resize(vcx, 1000., 700.);
    assert!(has(vcx, "audit-list-card"));
    assert!(
        !has(vcx, "audit-inspector"),
        "narrow viewport shows list pane first"
    );

    // Scroll the outer narrow page down via its left margin so row 1 is cleanly in view
    let scroll_box = bounds(vcx, "audit-scroll");
    let row0_top_initial = bounds(vcx, "audit-row-0").origin.y;
    vcx.simulate_event(ScrollEvent {
        position: point(scroll_box.left() + px(8.), scroll_box.center().y),
        delta: ScrollDelta::Pixels(point(px(0.), px(-180.))),
        modifiers: Modifiers::default(),
        ..Default::default()
    });
    redraw(vcx);
    let row0_top_before = bounds(vcx, "audit-row-0").origin.y;
    assert!(
        row0_top_before < row0_top_initial,
        "page should scroll before opening narrow inspector"
    );

    // Clicking a row switches to single-pane inspector
    tap(vcx, "audit-row-1");
    assert!(has(vcx, "audit-inspector"));
    assert!(has(vcx, "audit-inspector-close"));
    assert!(!has(vcx, "audit-list-card"));

    // Closing inspector restores list, preserving filter, sort, scroll position, and keyboard focus
    tap(vcx, "audit-inspector-close");
    assert!(has(vcx, "audit-list-card"));
    assert!(!has(vcx, "audit-inspector"));
    assert!(has(vcx, "audit-row-0"));
    assert!(has(vcx, "audit-row-1"));
    assert!(
        !has(vcx, "audit-row-2"),
        "agent filter must remain active after closing narrow inspector"
    );
    let row0_top_after = bounds(vcx, "audit-row-0").origin.y;
    assert!(
        (row0_top_after - row0_top_before).abs() <= px(1.),
        "closing narrow inspector must restore scroll position: before={row0_top_before:?}, after={row0_top_after:?}"
    );

    // Keyboard navigation works immediately on restored list focus
    press(vcx, "up enter");
    assert!(
        has(vcx, "audit-inspector"),
        "Enter on restored list focus opens inspector via keyboard"
    );
}

#[gpui::test]
fn kpi_truncation_badge_issue_filters_toggles_and_global_instructions(cx: &mut TestAppContext) {
    let source = FakeAuditSource::default();
    let (harness, vcx) = mount_audit(cx, &source, None);
    settle(vcx, |cx| harness.skill_audit.read(cx).report().is_some());
    resize(vcx, 1360., 840.);

    // 4-segment KPI strip + 4-group visibility summary + >8KB truncation risk badge
    assert!(has(vcx, "audit-kpi-strip"));
    assert!(has(vcx, "audit-kpi-disk"));
    assert!(has(vcx, "audit-kpi-catalog"));
    assert!(has(vcx, "audit-kpi-visibility"));
    assert!(has(vcx, "audit-kpi-issues"));
    assert!(has(vcx, "audit-kpi-budget"));
    assert!(has(vcx, "audit-truncation-claude-code"));
    assert!(!has(vcx, "audit-truncation-codex"));
    assert!(has(vcx, "audit-warnings-strip"));

    // All 6 issue filters exist and narrow the visible rows
    for issue_id in [
        "audit-issue-stale",
        "audit-issue-heavy-catalog",
        "audit-issue-heavy-body",
        "audit-issue-heavy-disk",
        "audit-issue-duplicate",
        "audit-issue-broken",
    ] {
        assert!(has(vcx, issue_id), "missing issue pill {issue_id}");
    }
    tap(vcx, "audit-issue-broken");
    assert!(has(vcx, "audit-row-0"));
    assert!(!has(vcx, "audit-row-1"), "broken filter shows only delta");
    tap(vcx, "audit-issue-all");
    assert!(has(vcx, "audit-row-3"));

    // Global instructions collapsible bar
    assert!(has(vcx, "audit-global-instructions-toggle"));
    assert!(!has(vcx, "audit-global-instructions-body"));
    tap(vcx, "audit-global-instructions-toggle");
    assert!(has(vcx, "audit-global-instructions-body"));

    // 30/60/90d segmented toggle triggers re-scan with updated unused_threshold_days
    tap(vcx, "audit-unused-days-1");
    settle(vcx, |cx| {
        harness
            .skill_audit
            .read(cx)
            .report()
            .is_some_and(|r| r.unused_threshold_days == 60)
    });

    // Include projects toggle triggers re-scan with include_projects = true
    tap(vcx, "audit-include-projects");
    settle(vcx, |cx| {
        harness
            .skill_audit
            .read(cx)
            .report()
            .is_some_and(|r| r.include_projects)
    });
    assert!(has(vcx, "audit-row-4"), "project skill added to list");

    // Inspector shows 3-tier breakdown, visibility source, mounts, issues, and Top 5 files
    tap(vcx, "audit-row-0");
    assert!(has(vcx, "audit-inspector-tiers"));
    assert!(has(vcx, "audit-inspector-visibility"));
    assert!(has(vcx, "audit-inspector-mounts"));
    assert!(has(vcx, "audit-inspector-issues"));
    assert!(has(vcx, "audit-inspector-top-files"));

    // Selecting a single Agent updates KPI Segment 2 to that Agent's 4-group visibility counts,
    // and each Agent pill exposes its 4-group counts in accessible labels.
    tap(vcx, "audit-agent-codex");
    let codex_labels = a11y_labels(vcx);
    assert!(
        codex_labels.iter().any(|s| s.contains("Codex")
            && s.contains("Auto 0")
            && s.contains("Name 1")
            && s.contains("Disabled 1")),
        "Codex agent pill must expose per-agent 4-group visibility counts: {codex_labels:?}"
    );
    assert!(
        codex_labels
            .iter()
            .any(|s| s == "Auto 0 · Name 1 · Manual/Cond 0 · Disabled 1"),
        "KPI segment 2 must switch to Codex's 4-group visibility counts when Codex is active: {codex_labels:?}"
    );
    assert!(
        codex_labels.iter().any(|s| s.contains("Claude Code")
            && s.contains("Auto 1")
            && s.contains("Manual/Cond 2")),
        "Claude Code agent pill must expose its 4-group visibility counts: {codex_labels:?}"
    );
    // Inspector write-block reason on read-only alias/plugin must be localized (never raw snake_case!)
    assert!(
        codex_labels
            .iter()
            .any(|s| s == "Exposed via parent-directory symlink alias"),
        "Inspector must render localized write-block reason: {codex_labels:?}"
    );
    tap(vcx, "audit-agent-claude-code");
    tap(vcx, "audit-row-1");
    let inspector_labels = a11y_labels(vcx);
    assert!(
        !inspector_labels
            .iter()
            .any(|s| s == "read_only_plugin" || s == "skills_cli_managed" || s == "parent_alias"),
        "Inspector must render localized write-block reason instead of raw snake_case: {inspector_labels:?}"
    );

    // Accessible labels carry no U+2014 em-dashes
    assert!(
        inspector_labels.iter().all(|s| !s.contains('\u{2014}')),
        "found U+2014 em-dash in Skill Audit accessibility tree"
    );
}
