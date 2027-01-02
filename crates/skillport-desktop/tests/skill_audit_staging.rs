//! Mounted GPUI integration tests for SkillPort 2.11 Ticket #218 (SA-05):
//!
//! 1. Separated pointer (`Click` + `Shift+Click`) and keyboard-only (`Space`,
//!    `Shift+Up/Down`, `Ctrl+A`, `Esc`, ZERO mouse clicks) multi-selection (`TKR-17`).
//! 2. `mount_key` merging, shared `affected_agents` display, auto `reconcile` on
//!    refresh, and cross-filter staged counts (`TKR-03`).
//! 3. Truthful `simulate_batch_plan` net deltas in `StagingDock`, KPI segment 4,
//!    and the 5-group review modal, including positive `+N` catalog tokens on
//!    `RepairBrokenLinkToCentral` and archive added bytes (`TKR-15`).
//! 4. 5-group frosted glass Review & Execute modal, Cancel focus restoration,
//!    async execution results with TOCTOU `SkippedDrift` explanation and working
//!    single-item Retry.
//! 5. Archive History dialog listing, Restore with non-destructive
//!    `skill_audit.destination_exists` conflict handling, and Move to Trash with
//!    secondary confirmation dialog.
//! 6. Inspector Copy Optimization Prompt (clipboard verification, no timer loop)
//!    and versioned JSON / Markdown export compatibility.

mod support;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{px, size, Modifiers, TestAppContext, VisualTestContext};
use skillport_core::ipc_error::IpcError;
use skillport_core::services::skill_audit::{
    simulate_batch_plan, AuditAgentSummary, AuditBatchPlan, AuditBatchResult, AuditBatchSelection,
    AuditExecutionItemResult, AuditExecutionStatus, AuditFileEntry, AuditGlobalInstruction,
    AuditIssueKind, AuditLinkType, AuditOptimizationAction, AuditOptions, AuditSkillItem,
    AuditSourceKind, AuditSummary, BrokenLinkKind, BudgetTier, CollisionPolicy,
    RepairableCentralPreview, SkillArchiveManifest, SkillArchiveRecord, SkillArchiveRestoreResult,
    SkillAuditReport, SkillOwnership, SkillVisibility, UsageCoverage, AUDIT_SCHEMA_VERSION,
    HOST_CATALOG_BYTE_LIMIT, TOKEN_METHODOLOGY,
};
use skillport_desktop::models::core_future::CoreFuture;
use skillport_desktop::models::skill_audit::SkillAuditSource;
use skillport_desktop::shell::route::Route;
use skillport_desktop::views::skill_audit::export::{format_report_markdown, format_snapshot_json};
use support::shell::{mount_shell_with, settle, Harness, ShellOptions};
use support::ui::{accessible_tree, bounds, click, modal_ids, press, redraw, toast_messages};

fn mk_skill(
    agent: (&str, &str),
    slug: &str,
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
        name: slug.into(),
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
        visibility_source: "frontmatter".into(),
        shadowed_by: None,
        shadows: Vec::new(),
        disk_bytes: disk,
        file_count: 3,
        disk_truncated: false,
        top_files: vec![AuditFileEntry {
            rel_path: "SKILL.md".into(),
            bytes: disk.min(4_096),
        }],
        raw_catalog_tokens: Some(catalog),
        effective_catalog_tokens: catalog,
        estimated_catalog_bytes: (catalog.max(0) as u64) * 4,
        description_chars: 180,
        description_text: format!("Description for {slug}"),
        body_tokens: Some(1_200),
        body_lines: 180,
        skill_md_sha256: Some(format!("sha-{slug}")),
        usage_coverage: UsageCoverage::Available,
        call_count: Some(1),
        last_used_ms: Some(1_700_000_000_000),
        unused_days_elapsed: Some(45),
        issues: vec![],
        issue_details: vec![],
        observation_row_id: Some(format!("obs-{agent_id}-{slug}")),
    }
}

fn build_report(skills: Vec<AuditSkillItem>, options: &AuditOptions) -> SkillAuditReport {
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
    let claude_tokens: i64 = skills
        .iter()
        .filter(|s| s.agent_id == "claude-code")
        .map(|s| s.effective_catalog_tokens)
        .sum();
    let codex_tokens: i64 = skills
        .iter()
        .filter(|s| s.agent_id == "codex")
        .map(|s| s.effective_catalog_tokens)
        .sum();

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
            unique_physical_skills: skills.len(),
            total_physical_disk_bytes: skills.iter().map(|s| s.disk_bytes).sum(),
            max_agent_catalog_tokens_estimate: claude_tokens.max(codex_tokens),
            max_agent_id: Some("claude-code".into()),
            skills_with_issues,
            optimizable_mounts: skills.iter().filter(|s| s.writable).count(),
            automatic_count: skills
                .iter()
                .filter(|s| s.visibility == SkillVisibility::Automatic)
                .count(),
            name_only_count: 0,
            manual_or_conditional_count: 0,
            disabled_count: 0,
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
                skill_count: skills
                    .iter()
                    .filter(|s| s.agent_id == "claude-code")
                    .count(),
                automatic_count: skills
                    .iter()
                    .filter(|s| s.agent_id == "claude-code")
                    .count(),
                name_only_count: 0,
                manual_or_conditional_count: 0,
                disabled_count: 0,
                catalog_tokens_estimate: claude_tokens,
                estimated_catalog_bytes: (claude_tokens.max(0) as u64) * 4,
                host_catalog_byte_limit: Some(HOST_CATALOG_BYTE_LIMIT),
                included_count: Some(10),
                host_truncation_risk: false,
                budget_tier: BudgetTier::Ok,
                body_tokens_sum_estimate: 2_000,
                logical_disk_bytes: 2_000_000,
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
                skill_count: skills.iter().filter(|s| s.agent_id == "codex").count(),
                automatic_count: skills.iter().filter(|s| s.agent_id == "codex").count(),
                name_only_count: 0,
                manual_or_conditional_count: 0,
                disabled_count: 0,
                catalog_tokens_estimate: codex_tokens,
                estimated_catalog_bytes: (codex_tokens.max(0) as u64) * 4,
                host_catalog_byte_limit: Some(HOST_CATALOG_BYTE_LIMIT),
                included_count: Some(10),
                host_truncation_risk: false,
                budget_tier: BudgetTier::Ok,
                body_tokens_sum_estimate: 1_000,
                logical_disk_bytes: 1_000_000,
                usage_coverage: UsageCoverage::Available,
            },
        ],
        skills,
        global_instructions: vec![AuditGlobalInstruction {
            agent_id: "claude-code".into(),
            label: "CLAUDE.md".into(),
            path: "C:/fixture/.claude/CLAUDE.md".into(),
            bytes: 2_048,
            lines: 60,
            static_tokens_estimate: 420,
            heavy_instruction: false,
        }],
        warnings: vec![],
    }
}

/// Fixture with mixed writable and all 6 non-writable guard types sorted by Catalog desc:
/// 0: w1 (500, writable, HeavyCatalog)
/// 1: ro-plugin (450, ReadOnlyPlugin)
/// 2: w2 (400, writable, Copy -> ArchiveAndRemove)
/// 3: ro-cli (350, SkillsCliManaged)
/// 4: w3 (300, writable)
/// 5: ro-alias (250, ParentAlias)
/// 6: ro-pending (200, has_pending_recovery)
/// 7: ro-project (150, is_project)
/// 8: ro-unreadable (100, UnreadableEntry)
fn selection_report(options: &AuditOptions) -> SkillAuditReport {
    let mut w1 = mk_skill(
        ("claude-code", "Claude Code"),
        "w1-heavy",
        "C:/fixture/claude-code/skills/w1-heavy",
        500,
        16_384,
    );
    w1.issues = vec![AuditIssueKind::HeavyCatalog];

    let mut ro_plugin = mk_skill(
        ("claude-code", "Claude Code"),
        "ro-plugin",
        "C:/fixture/claude-code/plugins/ro-plugin",
        450,
        8_192,
    );
    ro_plugin.source_kind = AuditSourceKind::Plugin;
    ro_plugin.ownership = SkillOwnership::ReadOnlyPlugin;
    ro_plugin.writable = false;
    ro_plugin.write_block_reason = Some("read_only_plugin".into());

    let mut w2 = mk_skill(
        ("claude-code", "Claude Code"),
        "w2-local-copy",
        "C:/fixture/claude-code/skills/w2-local-copy",
        400,
        1_500_000,
    );
    w2.link_type = AuditLinkType::Copy;
    w2.ownership = SkillOwnership::ManagedLocal;
    w2.central_backed = false;
    w2.central_skill_id = None;
    w2.central_content_matches = None;
    w2.symlink_target = None;
    w2.issues = vec![AuditIssueKind::HeavyDisk];

    let mut ro_cli = mk_skill(
        ("codex", "Codex"),
        "ro-skills-cli",
        "C:/fixture/codex/skills/ro-skills-cli",
        350,
        8_192,
    );
    ro_cli.ownership = SkillOwnership::SkillsCliManaged;
    ro_cli.writable = false;
    ro_cli.write_block_reason = Some("skills_cli_managed".into());

    let w3 = mk_skill(
        ("codex", "Codex"),
        "w3-central",
        "C:/fixture/codex/skills/w3-central",
        300,
        8_192,
    );

    let mut ro_alias = mk_skill(
        ("codex", "Codex"),
        "ro-alias",
        "C:/fixture/codex/skills/ro-alias",
        250,
        8_192,
    );
    ro_alias.link_type = AuditLinkType::Alias;
    ro_alias.ownership = SkillOwnership::ParentAlias;
    ro_alias.writable = false;
    ro_alias.write_block_reason = Some("parent_alias".into());

    let mut ro_pending = mk_skill(
        ("codex", "Codex"),
        "ro-pending",
        "C:/fixture/codex/skills/ro-pending",
        200,
        8_192,
    );
    ro_pending.has_pending_recovery = true;
    ro_pending.writable = false;
    ro_pending.write_block_reason = Some("pending_recovery".into());

    let mut ro_project = mk_skill(
        ("claude-code", "Claude Code"),
        "ro-project",
        "C:/fixture/proj/skills/ro-project",
        150,
        8_192,
    );
    ro_project.is_project = true;
    ro_project.project_name = Some("demo".into());
    ro_project.writable = false;
    ro_project.write_block_reason = Some("project_readonly".into());

    let mut ro_unreadable = mk_skill(
        ("codex", "Codex"),
        "ro-unreadable",
        "C:/fixture/codex/skills/ro-unreadable",
        100,
        0,
    );
    ro_unreadable.link_type = AuditLinkType::UnreadableEntry;
    ro_unreadable.broken_link_kind = Some(BrokenLinkKind::UnreadableEntry);
    ro_unreadable.ownership = SkillOwnership::Unknown;
    ro_unreadable.writable = false;
    ro_unreadable.write_block_reason = Some("unreadable_entry".into());

    build_report(
        vec![
            w1,
            ro_plugin,
            w2,
            ro_cli,
            w3,
            ro_alias,
            ro_pending,
            ro_project,
            ro_unreadable,
        ],
        options,
    )
}

/// Fixture covering all 5 optimization action groups simultaneously.
fn five_group_report(options: &AuditOptions) -> SkillAuditReport {
    // 1. RepairBrokenLinkToCentral (+180 catalog tokens when repaired!)
    let mut s_repair = mk_skill(
        ("claude-code", "Claude Code"),
        "g1-repair-broken",
        "C:/fixture/claude-code/skills/g1-repair-broken",
        0,
        0,
    );
    s_repair.link_type = AuditLinkType::BrokenLink;
    s_repair.broken_link_kind = Some(BrokenLinkKind::DanglingTarget);
    s_repair.repairable_central_uid = Some("central-g1-uid".into());
    s_repair.repairable_central_preview = Some(RepairableCentralPreview {
        name: "g1-repair-broken".into(),
        normalized_name: "g1-repair-broken".into(),
        description_text: "Restored skill description".into(),
        visibility: SkillVisibility::Automatic,
        raw_catalog_tokens: Some(180),
        effective_catalog_tokens: 180,
        estimated_catalog_bytes: 720,
        body_tokens: Some(500),
        physical_key: "C:/fixture/central/g1-repair-broken".into(),
    });
    s_repair.issues = vec![AuditIssueKind::BrokenOrLeftover];

    // 2. UnlinkCentralBacked (Central symlink)
    let mut s_unlink = mk_skill(
        ("claude-code", "Claude Code"),
        "g2-unlink-central",
        "C:/fixture/claude-code/skills/g2-unlink-central",
        240,
        16_384,
    );
    s_unlink.issues = vec![AuditIssueKind::HeavyCatalog];

    // 3. ArchiveAndRemove (independent local Copy, 512 KB)
    let mut s_archive = mk_skill(
        ("codex", "Codex"),
        "g3-archive-copy",
        "C:/fixture/codex/skills/g3-archive-copy",
        160,
        524_288,
    );
    s_archive.link_type = AuditLinkType::Copy;
    s_archive.ownership = SkillOwnership::ManagedLocal;
    s_archive.central_backed = false;
    s_archive.central_skill_id = None;
    s_archive.central_content_matches = None;
    s_archive.symlink_target = None;
    s_archive.issues = vec![AuditIssueKind::Stale];

    // 4. DeduplicateToSymlink (Central-identical Copy, 256 KB; selected with override)
    let mut s_dedup = mk_skill(
        ("codex", "Codex"),
        "g4-dedup-copy",
        "C:/fixture/codex/skills/g4-dedup-copy",
        120,
        262_144,
    );
    s_dedup.link_type = AuditLinkType::Copy;
    s_dedup.ownership = SkillOwnership::ManagedCentral;
    s_dedup.central_backed = true;
    s_dedup.central_skill_id = Some("central-g4".into());
    s_dedup.central_content_matches = Some(true);
    s_dedup.symlink_target = None;
    s_dedup.issues = vec![AuditIssueKind::DuplicateOrShadow];

    // 5. CleanBrokenLink (unrepairable dangling link)
    let mut s_clean = mk_skill(
        ("codex", "Codex"),
        "g5-clean-broken",
        "C:/fixture/codex/skills/g5-clean-broken",
        0,
        0,
    );
    s_clean.link_type = AuditLinkType::BrokenLink;
    s_clean.broken_link_kind = Some(BrokenLinkKind::DanglingTarget);
    s_clean.repairable_central_uid = None;
    s_clean.central_backed = false;
    s_clean.central_skill_id = None;
    s_clean.issues = vec![AuditIssueKind::BrokenOrLeftover];

    build_report(
        vec![s_unlink, s_archive, s_dedup, s_repair, s_clean],
        options,
    )
}

type ReportFn = Arc<dyn Fn(&AuditOptions) -> SkillAuditReport + Send + Sync>;
type ExecuteFn = Arc<dyn Fn(&AuditBatchPlan) -> Result<AuditBatchResult, IpcError> + Send + Sync>;

#[derive(Clone)]
struct ScriptedAuditState {
    report_fn: ReportFn,
    execute_fn: ExecuteFn,
    archives: Vec<SkillArchiveRecord>,
    restore_conflict_id: Option<String>,
    restored_ids: Vec<String>,
    trashed_ids: Vec<String>,
    executed_plans: Vec<AuditBatchPlan>,
    scan_count: usize,
}

#[derive(Clone)]
struct ScriptedAuditSource(Arc<Mutex<ScriptedAuditState>>);

impl ScriptedAuditSource {
    fn new(report_fn: impl Fn(&AuditOptions) -> SkillAuditReport + Send + Sync + 'static) -> Self {
        Self(Arc::new(Mutex::new(ScriptedAuditState {
            report_fn: Arc::new(report_fn),
            execute_fn: Arc::new(|plan| {
                let items: Vec<AuditExecutionItemResult> = plan
                    .items
                    .iter()
                    .map(|item| AuditExecutionItemResult {
                        mount_key: item.mount_key.clone(),
                        path: item.path.clone(),
                        slug: item.slug.clone(),
                        affected_agents: item.affected_agents.clone(),
                        action: item.action,
                        status: AuditExecutionStatus::Succeeded,
                        archive_id: (item.action == AuditOptimizationAction::ArchiveAndRemove)
                            .then(|| format!("arch-{}", item.slug)),
                        reason_code: None,
                        message: "Completed".into(),
                    })
                    .collect();
                let succeeded_count = items.len();
                Ok(AuditBatchResult {
                    items,
                    succeeded_count,
                    skipped_drift_count: 0,
                    blocked_count: 0,
                    failed_count: 0,
                })
            }),
            archives: Vec::new(),
            restore_conflict_id: None,
            restored_ids: Vec::new(),
            trashed_ids: Vec::new(),
            executed_plans: Vec::new(),
            scan_count: 0,
        })))
    }

    fn set_report(&self, f: impl Fn(&AuditOptions) -> SkillAuditReport + Send + Sync + 'static) {
        self.0.lock().unwrap().report_fn = Arc::new(f);
    }

    fn set_execute(
        &self,
        f: impl Fn(&AuditBatchPlan) -> Result<AuditBatchResult, IpcError> + Send + Sync + 'static,
    ) {
        self.0.lock().unwrap().execute_fn = Arc::new(f);
    }

    fn set_archives(&self, archives: Vec<SkillArchiveRecord>) {
        self.0.lock().unwrap().archives = archives;
    }

    fn set_restore_conflict(&self, archive_id: Option<String>) {
        self.0.lock().unwrap().restore_conflict_id = archive_id;
    }

    fn executed_plans(&self) -> Vec<AuditBatchPlan> {
        self.0.lock().unwrap().executed_plans.clone()
    }

    fn restored_ids(&self) -> Vec<String> {
        self.0.lock().unwrap().restored_ids.clone()
    }

    fn trashed_ids(&self) -> Vec<String> {
        self.0.lock().unwrap().trashed_ids.clone()
    }

    fn scan_count(&self) -> usize {
        self.0.lock().unwrap().scan_count
    }
}

impl SkillAuditSource for ScriptedAuditSource {
    fn scan(&self, options: AuditOptions) -> CoreFuture<SkillAuditReport> {
        let state = self.0.clone();
        Box::pin(async move {
            let f = {
                let mut st = state.lock().unwrap();
                st.scan_count += 1;
                st.report_fn.clone()
            };
            Ok(f(&options))
        })
    }

    fn simulate(
        &self,
        report: SkillAuditReport,
        selections: Vec<AuditBatchSelection>,
    ) -> CoreFuture<AuditBatchPlan> {
        Box::pin(async move { Ok(simulate_batch_plan(&report, &selections)) })
    }

    fn execute(&self, plan: AuditBatchPlan) -> CoreFuture<AuditBatchResult> {
        let state = self.0.clone();
        Box::pin(async move {
            let f = {
                let mut st = state.lock().unwrap();
                st.executed_plans.push(plan.clone());
                st.execute_fn.clone()
            };
            f(&plan)
        })
    }

    fn list_archives(&self) -> CoreFuture<Vec<SkillArchiveRecord>> {
        let state = self.0.clone();
        Box::pin(async move { Ok(state.lock().unwrap().archives.clone()) })
    }

    fn restore_archive(&self, archive_id: String) -> CoreFuture<SkillArchiveRestoreResult> {
        let state = self.0.clone();
        Box::pin(async move {
            let mut st = state.lock().unwrap();
            if st.restore_conflict_id.as_deref() == Some(archive_id.as_str()) {
                return Err(IpcError::new(
                    "skill_audit.destination_exists",
                    "The original skill path already exists and cannot be overwritten.",
                    false,
                ));
            }
            st.restored_ids.push(archive_id.clone());
            st.archives.retain(|a| a.manifest.archive_id != archive_id);
            Ok(SkillArchiveRestoreResult {
                archive_id,
                restored_path: "C:/fixture/codex/skills/restored".into(),
                content_sha256: "abc".into(),
                byte_size: 4096,
            })
        })
    }

    fn trash_archive(&self, archive_id: String) -> CoreFuture<()> {
        let state = self.0.clone();
        Box::pin(async move {
            let mut st = state.lock().unwrap();
            st.trashed_ids.push(archive_id.clone());
            st.archives.retain(|a| a.manifest.archive_id != archive_id);
            Ok(())
        })
    }

    fn write_export(&self, _path: std::path::PathBuf, _content: String) -> CoreFuture<()> {
        Box::pin(async move { Ok(()) })
    }
}

fn settle_sim(vcx: &mut VisualTestContext, harness: &Harness) {
    settle(vcx, |cx| {
        let m = harness.skill_audit.read(cx);
        !m.is_simulating() && (m.staged_count() == 0 || m.staged_plan().is_some())
    });
    redraw(vcx);
}

fn mount_audit<'a>(
    cx: &'a mut TestAppContext,
    source: &ScriptedAuditSource,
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

fn shift_tap(cx: &mut VisualTestContext, selector: &'static str) {
    redraw(cx);
    let center = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
        .center();
    cx.simulate_click(
        center,
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    redraw(cx);
}

fn resize(cx: &mut VisualTestContext, width: f32, height: f32) {
    cx.simulate_resize(size(px(width), px(height)));
    for _ in 0..3 {
        redraw(cx);
    }
}

fn a11y_texts(cx: &mut VisualTestContext) -> Vec<String> {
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
fn pointer_checkbox_and_shift_click_range_skip_disabled_rows(cx: &mut TestAppContext) {
    let source = ScriptedAuditSource::new(selection_report);
    let (harness, vcx) = mount_audit(cx, &source);
    settle(vcx, |cx| harness.skill_audit.read(cx).report().is_some());
    resize(vcx, 1360., 900.);

    // Initially no staged mounts -> dock hidden
    assert!(!has(vcx, "audit-bulk-dock"));

    // Click disabled plugin checkbox (row 1): must remain unstaged
    tap(vcx, "audit-row-check-1");
    assert_eq!(
        harness.skill_audit.read_with(vcx, |m, _| m.staged_count()),
        0
    );
    assert!(!has(vcx, "audit-bulk-dock"));

    // Click row 0 checkbox -> stages w1-heavy and sets anchor
    tap(vcx, "audit-row-check-0");
    settle_sim(vcx, &harness);
    assert_eq!(
        harness.skill_audit.read_with(vcx, |m, _| m.staged_count()),
        1
    );
    assert!(has(vcx, "audit-bulk-dock"));

    // Shift+Click row 4 checkbox -> stages writable rows in 0..=4 (rows 0, 2, 4), skipping disabled rows 1 & 3!
    shift_tap(vcx, "audit-row-check-4");
    settle_sim(vcx, &harness);
    let staged_keys = harness
        .skill_audit
        .read_with(vcx, |m, _| m.staged_mount_keys());
    assert_eq!(
        staged_keys,
        vec![
            "C:/fixture/claude-code/skills/w1-heavy".to_string(),
            "C:/fixture/claude-code/skills/w2-local-copy".to_string(),
            "C:/fixture/codex/skills/w3-central".to_string(),
        ],
        "Shift+Click range must select writable rows 0, 2, 4 and skip disabled rows 1 and 3"
    );

    // Accessibility exposes disabled reasons on read-only rows
    let labels = a11y_texts(vcx);
    assert!(
        labels.iter().any(|l| l.contains("ro-plugin")),
        "disabled plugin checkbox should expose accessible name with skill & reason: {labels:?}"
    );
    assert!(
        labels.iter().any(|l| l.contains("ro-skills-cli")),
        "disabled Skills CLI checkbox should expose accessible name: {labels:?}"
    );

    // Clicking Clear in StagingDock clears staged mounts and hides dock
    tap(vcx, "audit-bulk-clear");
    assert_eq!(
        harness.skill_audit.read_with(vcx, |m, _| m.staged_count()),
        0
    );
    assert!(!has(vcx, "audit-bulk-dock"));
}

fn focused_role_and_label(cx: &mut VisualTestContext) -> Option<(String, String)> {
    cx.simulate_accessibility_activation();
    redraw(cx);
    let json = cx.update(|window, _| window.debug_a11y_tree_json())?;
    let tree = accessible_tree(&json);
    let node_id = tree["gpui_focus"].as_str()?;
    let aria = &tree["nodes"][node_id]["aria"];
    Some((
        aria["role"].as_str().unwrap_or_default().to_owned(),
        aria["label"].as_str().unwrap_or_default().to_owned(),
    ))
}

#[gpui::test]
fn keyboard_only_space_shift_arrows_ctrl_a_and_esc_without_pointer(cx: &mut TestAppContext) {
    let source = ScriptedAuditSource::new(selection_report);
    let (harness, vcx) = mount_audit(cx, &source);
    settle(vcx, |cx| harness.skill_audit.read(cx).report().is_some());
    resize(vcx, 1360., 900.);

    // ZERO mouse clicks! Reach audit-table strictly via Tab using a11y focus inspection.
    let mut reached_table = false;
    for _ in 0..80 {
        press(vcx, "tab");
        if matches!(
            focused_role_and_label(vcx),
            Some((ref role, ref label)) if role == "List" && label == "Skill Audit"
        ) {
            reached_table = true;
            break;
        }
    }
    assert!(
        reached_table,
        "keyboard-only Tab must reach audit-table without any mouse click"
    );

    // Space toggles active row 0 (w1-heavy)
    press(vcx, "space");
    settle_sim(vcx, &harness);
    assert_eq!(
        harness.skill_audit.read_with(vcx, |m, _| m.staged_count()),
        1,
        "Space on focused audit-table must stage row 0"
    );
    assert!(has(vcx, "audit-bulk-dock"));

    // Shift+Down twice: moves through row 1 (disabled plugin) to row 2 (writable w2-local-copy)
    press(vcx, "shift-down shift-down");
    let after_shift_down = harness
        .skill_audit
        .read_with(vcx, |m, _| m.staged_mount_keys());
    assert_eq!(
        after_shift_down,
        vec![
            "C:/fixture/claude-code/skills/w1-heavy".to_string(),
            "C:/fixture/claude-code/skills/w2-local-copy".to_string(),
        ],
        "Shift+Down range must include writable row 0 and row 2 while skipping disabled row 1"
    );

    // Esc clears all staged mounts
    press(vcx, "escape");
    assert_eq!(
        harness.skill_audit.read_with(vcx, |m, _| m.staged_count()),
        0
    );
    assert!(!has(vcx, "audit-bulk-dock"));

    // Move down to row 4 (w3-central) and Shift+Up twice to row 2 -> stages row 2 and row 4
    press(vcx, "down down shift-up shift-up");
    let after_shift_up = harness
        .skill_audit
        .read_with(vcx, |m, _| m.staged_mount_keys());
    assert_eq!(
        after_shift_up,
        vec![
            "C:/fixture/claude-code/skills/w2-local-copy".to_string(),
            "C:/fixture/codex/skills/w3-central".to_string(),
        ],
        "Shift+Up range must include writable row 2 and row 4 while skipping disabled row 3"
    );

    // Clear, then Ctrl+A (secondary-a) selects ALL visible writable mounts (only 3 out of 9!)
    press(vcx, "escape secondary-a");
    let after_ctrl_a = harness
        .skill_audit
        .read_with(vcx, |m, _| m.staged_mount_keys());
    assert_eq!(
        after_ctrl_a,
        vec![
            "C:/fixture/claude-code/skills/w1-heavy".to_string(),
            "C:/fixture/claude-code/skills/w2-local-copy".to_string(),
            "C:/fixture/codex/skills/w3-central".to_string(),
        ],
        "Ctrl+A must select ONLY visible writable mounts and skip plugin/CLI/alias/pending/project/unreadable"
    );

    // Esc clears again
    press(vcx, "escape");
    assert_eq!(
        harness.skill_audit.read_with(vcx, |m, _| m.staged_count()),
        0
    );

    // Pressing Space on disabled row 1 (ro-plugin) does NOT stage it and emits feedback toast
    press(vcx, "home down space");
    assert_eq!(
        harness.skill_audit.read_with(vcx, |m, _| m.staged_count()),
        0,
        "Space on disabled read-only plugin row must keep staged_count at 0"
    );
    assert!(
        !toast_messages(vcx).is_empty(),
        "Space on disabled row should emit explanatory feedback toast"
    );
}

#[gpui::test]
fn shared_mount_key_merges_affected_agents_reconciles_and_shows_outside_filter_count(
    cx: &mut TestAppContext,
) {
    let shared_mk = "C:/fixture/universal/skills/shared-tool";
    let report_v1 = move |opts: &AuditOptions| {
        let mut s_claude = mk_skill(
            ("claude-code", "Claude Code"),
            "shared-tool",
            shared_mk,
            200,
            16_384,
        );
        s_claude.affected_agents = vec!["claude-code".into(), "codex".into()];
        s_claude.issues = vec![AuditIssueKind::HeavyCatalog];

        let mut s_codex = mk_skill(("codex", "Codex"), "shared-tool", shared_mk, 200, 16_384);
        s_codex.affected_agents = vec!["claude-code".into(), "codex".into()];
        s_codex.issues = vec![AuditIssueKind::HeavyCatalog];

        let mut s_stale = mk_skill(
            ("codex", "Codex"),
            "codex-only-stale",
            "C:/fixture/codex/skills/codex-only-stale",
            100,
            8_192,
        );
        s_stale.issues = vec![AuditIssueKind::Stale];

        build_report(vec![s_claude, s_codex, s_stale], opts)
    };

    let source = ScriptedAuditSource::new(report_v1);
    let (harness, vcx) = mount_audit(cx, &source);
    settle(vcx, |cx| harness.skill_audit.read(cx).report().is_some());
    resize(vcx, 1360., 900.);

    // Stage row 0 (claude-code::shared_mk) and row 2 (codex-only-stale)
    tap(vcx, "audit-row-check-0");
    settle_sim(vcx, &harness);
    // Row 1 shares the same mount_key -> staging row 0 already merged both rows into 1 mount_key!
    assert_eq!(
        harness.skill_audit.read_with(vcx, |m, _| m.staged_count()),
        1
    );
    // Dock must display both affected shared agents
    assert!(has(vcx, "audit-bulk-shared"));
    let labels = a11y_texts(vcx);
    assert!(
        labels
            .iter()
            .any(|l| l.contains("claude-code") && l.contains("codex")),
        "StagingDock must surface all affected_agents for shared Universal mount: {labels:?}"
    );

    // Also stage row 2 (codex-only-stale) -> total 2 unique staged mounts
    tap(vcx, "audit-row-check-2");
    settle_sim(vcx, &harness);
    assert_eq!(
        harness.skill_audit.read_with(vcx, |m, _| m.staged_count()),
        2
    );

    // Filter to Claude Code only -> codex-only-stale is now outside current filter!
    tap(vcx, "audit-agent-claude-code");
    let count_labels = a11y_texts(vcx);
    assert!(
        count_labels.iter().any(|l| l.contains("2")
            && l.contains("1")
            && (l.contains("outside") || l.contains("筛选外"))),
        "StagingDock must keep staged mounts and show outside-filter count: {count_labels:?}"
    );

    // Refresh with a new snapshot where `codex-only-stale` disappeared AND `shared-tool` became SkillsCliManaged
    source.set_report(move |opts| {
        let mut locked = mk_skill(
            ("claude-code", "Claude Code"),
            "shared-tool",
            shared_mk,
            200,
            16_384,
        );
        locked.ownership = SkillOwnership::SkillsCliManaged;
        locked.writable = false;
        locked.write_block_reason = Some("skills_cli_managed".into());
        build_report(vec![locked], opts)
    });
    tap(vcx, "audit-refresh");
    settle(vcx, |cx| {
        harness
            .skill_audit
            .read(cx)
            .report()
            .is_some_and(|r| r.skills.len() == 1)
    });

    // Auto reconcile must drop both disappeared and newly-locked mounts!
    assert_eq!(
        harness.skill_audit.read_with(vcx, |m, _| m.staged_count()),
        0,
        "reconcile must drop disappeared and newly non-writable mounts on refresh"
    );
    assert!(!has(vcx, "audit-bulk-dock"));
}

#[gpui::test]
fn truthful_net_deltas_show_positive_catalog_tokens_for_broken_link_repair_and_archive_bytes(
    cx: &mut TestAppContext,
) {
    let source = ScriptedAuditSource::new(five_group_report);
    let (harness, vcx) = mount_audit(cx, &source);
    settle(vcx, |cx| harness.skill_audit.read(cx).report().is_some());
    resize(vcx, 1360., 900.);

    // Stage ONLY the repairable broken link (row 3: g1-repair-broken, catalog 0 -> +180 on repair!)
    harness.skill_audit.update(vcx, |m, cx| {
        m.toggle_stage_mount("C:/fixture/claude-code/skills/g1-repair-broken", None, cx);
    });
    settle_sim(vcx, &harness);

    assert!(has(vcx, "audit-bulk-dock"));
    assert!(has(vcx, "audit-bulk-deltas"));
    let dock_labels = a11y_texts(vcx);
    assert!(
        dock_labels.iter().any(|l| l.contains("+180")),
        "StagingDock must display positive +180 catalog delta for broken-link repair (never claim savings): {dock_labels:?}"
    );
    // KPI Segment 4 must also reflect the live staged positive +180 delta
    assert!(
        dock_labels
            .iter()
            .any(|l| l.contains("0 B") && l.contains("+180")),
        "KPI segment 4 must reflect live staged net disk & +180 catalog delta: {dock_labels:?}"
    );
    // Triggering a toast while StagingDock is visible lifts the toast above the dock
    let dock_box = bounds(vcx, "audit-bulk-dock");
    tap(vcx, "audit-row-0");
    tap(vcx, "audit-inspector-copy-prompt");
    redraw(vcx);
    if let Some(toast_box) = vcx.debug_bounds("toast-0") {
        assert!(
            toast_box.bottom() <= dock_box.top() + px(0.5),
            "toast {toast_box:?} must lift cleanly above audit-bulk-dock {dock_box:?}"
        );
    }

    // Also stage the ArchiveAndRemove local copy (g3-archive-copy, 512 KB)
    harness.skill_audit.update(vcx, |m, cx| {
        m.toggle_stage_mount("C:/fixture/codex/skills/g3-archive-copy", None, cx);
    });
    settle_sim(vcx, &harness);

    let dock_labels2 = a11y_texts(vcx);
    assert!(
        dock_labels2.iter().any(|l| l.contains("512.0 KB")),
        "StagingDock must surface removed/archived 512.0 KB for ArchiveAndRemove: {dock_labels2:?}"
    );
    // Net physical disk delta for ArchiveAndRemove is 0 B (512 KB removed, +512 KB archived)
    let plan = harness
        .skill_audit
        .read_with(vcx, |m, _| m.staged_plan().cloned().unwrap());
    assert_eq!(plan.removed_mount_bytes, 524_288);
    assert_eq!(plan.archive_added_bytes, 524_288);
    assert_eq!(plan.net_physical_disk_delta_bytes, 0);
}

#[gpui::test]
fn five_group_review_modal_focus_restore_execution_toctou_drift_and_single_item_retry(
    cx: &mut TestAppContext,
) {
    let source = ScriptedAuditSource::new(five_group_report);
    // First execution: g1 succeeds, g2 skips with TOCTOU drift, g3 fails, g4 & g5 succeed.
    // Second execution (single-item retry): succeeds!
    let exec_calls = Arc::new(Mutex::new(0usize));
    let exec_calls_clone = exec_calls.clone();
    source.set_execute(move |plan| {
        let mut count = exec_calls_clone.lock().unwrap();
        *count += 1;
        let call_no = *count;
        let mut items = Vec::new();
        let mut succeeded = 0;
        let mut drifted = 0;
        let mut failed = 0;
        for item in &plan.items {
            if call_no == 1 && item.slug == "g2-unlink-central" {
                drifted += 1;
                items.push(AuditExecutionItemResult {
                    mount_key: item.mount_key.clone(),
                    path: item.path.clone(),
                    slug: item.slug.clone(),
                    affected_agents: item.affected_agents.clone(),
                    action: item.action,
                    status: AuditExecutionStatus::SkippedDrift,
                    archive_id: None,
                    reason_code: Some("toctou_content_drift".into()),
                    message: "Content SHA-256 changed since preview".into(),
                });
            } else if call_no == 1 && item.slug == "g3-archive-copy" {
                failed += 1;
                items.push(AuditExecutionItemResult {
                    mount_key: item.mount_key.clone(),
                    path: item.path.clone(),
                    slug: item.slug.clone(),
                    affected_agents: item.affected_agents.clone(),
                    action: item.action,
                    status: AuditExecutionStatus::Failed,
                    archive_id: None,
                    reason_code: Some("io_error".into()),
                    message: "Transient file lock during archive".into(),
                });
            } else {
                succeeded += 1;
                items.push(AuditExecutionItemResult {
                    mount_key: item.mount_key.clone(),
                    path: item.path.clone(),
                    slug: item.slug.clone(),
                    affected_agents: item.affected_agents.clone(),
                    action: item.action,
                    status: AuditExecutionStatus::Succeeded,
                    archive_id: (item.action == AuditOptimizationAction::ArchiveAndRemove)
                        .then(|| "arch-g3".into()),
                    reason_code: None,
                    message: "Completed".into(),
                });
            }
        }
        Ok(AuditBatchResult {
            items,
            succeeded_count: succeeded,
            skipped_drift_count: drifted,
            blocked_count: 0,
            failed_count: failed,
        })
    });

    let (harness, vcx) = mount_audit(cx, &source);
    settle(vcx, |cx| harness.skill_audit.read(cx).report().is_some());
    resize(vcx, 1360., 900.);

    // Stage all 5 mounts (with DeduplicateToSymlink override for g4-dedup-copy)
    harness.skill_audit.update(vcx, |m, cx| {
        m.toggle_stage_mount("C:/fixture/claude-code/skills/g1-repair-broken", None, cx);
        m.toggle_stage_mount("C:/fixture/claude-code/skills/g2-unlink-central", None, cx);
        m.toggle_stage_mount("C:/fixture/codex/skills/g3-archive-copy", None, cx);
        m.toggle_stage_mount("C:/fixture/codex/skills/g4-dedup-copy", None, cx);
        m.set_mount_action(
            "C:/fixture/codex/skills/g4-dedup-copy",
            Some(AuditOptimizationAction::DeduplicateToSymlink),
            cx,
        );
        m.toggle_stage_mount("C:/fixture/codex/skills/g5-clean-broken", None, cx);
    });
    settle_sim(vcx, &harness);

    // Open Review & Execute modal -> verify all 5 groups render
    tap(vcx, "audit-bulk-review");
    assert!(modal_ids(vcx).iter().any(|id| id == "audit-review-dialog"));
    for group_sel in [
        "audit-review-group-repair",
        "audit-review-group-unlink",
        "audit-review-group-archive",
        "audit-review-group-dedup",
        "audit-review-group-clean",
    ] {
        assert!(has(vcx, group_sel), "missing 5-group section {group_sel}");
    }

    // Cancel closes dialog and returns focus to the Review & Execute trigger button
    tap(vcx, "audit-review-cancel");
    assert!(modal_ids(vcx).is_empty());
    // Pressing Enter right after cancel should re-open the modal because focus returned to the trigger!
    press(vcx, "enter");
    assert!(
        modal_ids(vcx).iter().any(|id| id == "audit-review-dialog"),
        "focus must return to the Review & Execute trigger button after cancelling modal"
    );

    // Confirm execution -> transitions to Result Phase with Succeeded + SkippedDrift + Failed
    let scans_before = source.scan_count();
    tap(vcx, "audit-review-confirm");
    settle(vcx, |_| source.executed_plans().len() == 1);
    settle(vcx, |_| source.scan_count() > scans_before);
    redraw(vcx);

    assert!(has(vcx, "audit-review-result-summary"));
    assert!(
        has(vcx, "audit-review-drift-notice"),
        "TOCTOU drift notice must be displayed when skipped_drift_count > 0"
    );

    // Find and click per-item Retry on the drifted item
    assert!(has(vcx, "audit-review-retry-1"));
    tap(vcx, "audit-review-retry-1");
    settle(vcx, |_| source.executed_plans().len() == 2);
    redraw(vcx);
    assert_eq!(source.executed_plans()[1].items.len(), 1);
    assert_eq!(
        source.executed_plans()[1].items[0].slug,
        "g2-unlink-central"
    );

    // Close modal cleanly
    tap(vcx, "audit-review-close");
    assert!(modal_ids(vcx).is_empty());
}

#[gpui::test]
fn review_dialog_shows_archive_revert_label_for_non_central_and_recovers_on_batch_error(
    cx: &mut TestAppContext,
) {
    let source = ScriptedAuditSource::new(five_group_report);
    let attempts = Arc::new(Mutex::new(0usize));
    let attempts_for_exec = attempts.clone();
    source.set_execute(move |plan| {
        let mut n = attempts_for_exec.lock().unwrap();
        *n += 1;
        if *n == 1 {
            return Err(IpcError::new(
                "skill_audit.lock_busy",
                "Another local skill operation is running.",
                true,
            ));
        }
        let items: Vec<AuditExecutionItemResult> = plan
            .items
            .iter()
            .map(|item| AuditExecutionItemResult {
                mount_key: item.mount_key.clone(),
                path: item.path.clone(),
                slug: item.slug.clone(),
                affected_agents: item.affected_agents.clone(),
                action: item.action,
                status: AuditExecutionStatus::Succeeded,
                archive_id: None,
                reason_code: None,
                message: "Completed".into(),
            })
            .collect();
        let succeeded_count = items.len();
        Ok(AuditBatchResult {
            items,
            succeeded_count,
            skipped_drift_count: 0,
            blocked_count: 0,
            failed_count: 0,
        })
    });

    let (harness, vcx) = mount_audit(cx, &source);
    settle(vcx, |cx| harness.skill_audit.read(cx).report().is_some());
    resize(vcx, 1360., 900.);

    // Stage non-Central copy `g3-archive-copy` with `DeduplicateToSymlink` override
    harness.skill_audit.update(vcx, |m, cx| {
        m.set_mount_action(
            "C:/fixture/codex/skills/g3-archive-copy",
            Some(AuditOptimizationAction::DeduplicateToSymlink),
            cx,
        );
    });
    settle_sim(vcx, &harness);

    tap(vcx, "audit-bulk-review");
    assert!(modal_ids(vcx).iter().any(|id| id == "audit-review-dialog"));
    let preview_labels = a11y_texts(vcx);
    assert!(
        preview_labels
            .iter()
            .any(|l| l.contains("Switch to archive") || l.contains("改为归档移除")),
        "non-Central DeduplicateToSymlink row must offer Switch to archive, not Switch to unlink: {preview_labels:?}"
    );
    assert!(
        !preview_labels
            .iter()
            .any(|l| l.contains("Switch to unlink") || l.contains("改为直接解绑")),
        "non-Central copy must not show Switch to unlink: {preview_labels:?}"
    );

    // First execute returns Err -> dialog reports toast + inline error, RETAINS plan preview + Retry button!
    tap(vcx, "audit-review-confirm");
    settle(vcx, |cx| {
        harness
            .skill_audit
            .read(cx)
            .last_execution()
            .is_some_and(Result::is_err)
    });
    redraw(vcx);
    assert!(has(vcx, "audit-review-exec-error"));
    assert!(
        has(vcx, "audit-review-summary"),
        "plan preview must remain visible after batch execution error"
    );
    assert!(
        has(vcx, "audit-review-confirm"),
        "retry action must remain available after batch execution error"
    );
    assert!(
        !toast_messages(vcx).is_empty(),
        "batch failure must emit error toast via ui::report_failure"
    );

    // Click Retry -> succeeds and transitions to Result Phase!
    tap(vcx, "audit-review-confirm");
    settle(vcx, |cx| {
        harness
            .skill_audit
            .read(cx)
            .last_execution()
            .is_some_and(Result::is_ok)
    });
    redraw(vcx);
    assert!(has(vcx, "audit-review-result-summary"));
    tap(vcx, "audit-review-close");
    assert!(modal_ids(vcx).is_empty());
}

#[gpui::test]
fn archive_history_dialog_lists_restores_handles_destination_exists_and_confirms_trash(
    cx: &mut TestAppContext,
) {
    let source = ScriptedAuditSource::new(selection_report);
    source.set_archives(vec![
        SkillArchiveRecord {
            manifest: SkillArchiveManifest {
                schema_version: 1,
                archive_id: "20260410-120000-codex-conflict-aa11bb".into(),
                archived_at_ms: 1_760_000_000_000,
                mount_key: "C:/fixture/codex/skills/conflict-skill".into(),
                affected_agents: vec!["claude-code".into(), "codex".into()],
                skill_id: "conflict-skill".into(),
                skill_name: "Conflict Skill".into(),
                original_path: "C:/fixture/codex/skills/conflict-skill".into(),
                original_link_type: AuditLinkType::Copy,
                symlink_target: None,
                reason: "Archive local copy".into(),
                content_sha256: "sha1".into(),
                byte_size: 24_576,
                catalog_tokens: 120,
                body_tokens: 800,
            },
            archive_dir: "C:/fixture/archive/conflict".into(),
            payload_exists: true,
        },
        SkillArchiveRecord {
            manifest: SkillArchiveManifest {
                schema_version: 1,
                archive_id: "20260410-120500-codex-clean-cc22dd".into(),
                archived_at_ms: 1_760_000_300_000,
                mount_key: "C:/fixture/codex/skills/clean-skill".into(),
                affected_agents: vec!["codex".into()],
                skill_id: "clean-skill".into(),
                skill_name: "Clean Skill".into(),
                original_path: "C:/fixture/codex/skills/clean-skill".into(),
                original_link_type: AuditLinkType::Copy,
                symlink_target: None,
                reason: "Archive local copy".into(),
                content_sha256: "sha2".into(),
                byte_size: 8_192,
                catalog_tokens: 80,
                body_tokens: 400,
            },
            archive_dir: "C:/fixture/archive/clean".into(),
            payload_exists: true,
        },
    ]);
    source.set_restore_conflict(Some("20260410-120000-codex-conflict-aa11bb".into()));

    let (harness, vcx) = mount_audit(cx, &source);
    settle(vcx, |cx| harness.skill_audit.read(cx).report().is_some());
    resize(vcx, 1360., 900.);

    // Open Archive History dialog from PageHeader secondary button
    tap(vcx, "audit-open-archives");
    assert!(modal_ids(vcx).iter().any(|id| id == "audit-archive-dialog"));
    settle(vcx, |cx| harness.skill_audit.read(cx).archives().is_some());
    assert!(has(vcx, "audit-archive-row-0"));
    assert!(has(vcx, "audit-archive-row-1"));

    // Restore conflicting archive -> surfaces clear non-destructive error without overwriting
    tap(vcx, "audit-archive-restore-0");
    settle(vcx, |cx| {
        harness.skill_audit.read(cx).archive_error().is_some()
    });
    assert!(has(vcx, "audit-archive-error"));
    assert!(source.restored_ids().is_empty());

    // Restore clean archive (row 1) -> succeeds and refreshes audit
    let scans_before = source.scan_count();
    tap(vcx, "audit-archive-restore-1");
    settle(vcx, |_| source.restored_ids().len() == 1);
    settle(vcx, |_| source.scan_count() > scans_before);
    assert_eq!(
        source.restored_ids(),
        vec!["20260410-120500-codex-clean-cc22dd".to_string()]
    );

    // Move to Trash on remaining row 0 -> must open secondary confirmation dialog first!
    tap(vcx, "audit-archive-trash-0");
    assert!(
        modal_ids(vcx)
            .iter()
            .any(|id| id == "audit-archive-trash-confirm"),
        "Move to Trash must require a secondary confirmation dialog"
    );
    assert!(source.trashed_ids().is_empty());

    // Confirm trash -> deletes archive and shows empty state
    tap(vcx, "audit-archive-trash-confirm-btn");
    settle(vcx, |_| source.trashed_ids().len() == 1);
    assert_eq!(
        source.trashed_ids(),
        vec!["20260410-120000-codex-conflict-aa11bb".to_string()]
    );
}

#[gpui::test]
fn copy_optimization_prompt_writes_clipboard_and_exports_match_archive_and_diff_schema(
    cx: &mut TestAppContext,
) {
    let source = ScriptedAuditSource::new(selection_report);
    let (harness, vcx) = mount_audit(cx, &source);
    settle(vcx, |cx| harness.skill_audit.read(cx).report().is_some());
    resize(vcx, 1360., 900.);

    // Row 0 is w1-heavy (HeavyCatalog) -> Inspector shows Copy Optimization Prompt
    assert!(has(vcx, "audit-inspector-copy-prompt"));
    tap(vcx, "audit-inspector-copy-prompt");

    let clipboard = vcx
        .update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()))
        .expect("clipboard should contain optimization prompt");
    assert!(
        clipboard.contains("w1-heavy"),
        "prompt must reference the selected skill name: {clipboard}"
    );
    assert!(
        clipboard.contains("skillport-audit"),
        "prompt must reference the skillport-audit workflow: {clipboard}"
    );
    assert!(
        !clipboard.contains('\u{2014}'),
        "prompt must not contain U+2014 em-dashes"
    );
    assert!(
        !toast_messages(vcx).is_empty(),
        "copy prompt should emit transient success toast"
    );

    // Export menu trigger is rendered in header
    assert!(has(vcx, "audit-export-menu"));

    // Verify pure JSON snapshot & Markdown formatters against archive_and_diff.py compare schema
    let report = harness
        .skill_audit
        .read_with(vcx, |m, _| m.report().cloned().unwrap());
    let json_text = format_snapshot_json(&report, Some(std::path::Path::new("C:/fixture")))
        .expect("snapshot JSON serializes");
    let parsed: serde_json::Value = serde_json::from_str(&json_text).unwrap();
    assert_eq!(parsed["schema_version"], AUDIT_SCHEMA_VERSION);
    assert!(parsed["generated_at_utc"].as_str().unwrap().ends_with('Z'));
    assert!(parsed["summary"]["total_physical_disk_bytes"].is_number());
    assert!(parsed["summary"]["total_skill_instances"].is_number());
    assert!(parsed["summary"]["max_agent_catalog_tokens_estimate"].is_number());
    assert!(parsed["summary"]["skills_with_issues"].is_number());
    assert!(parsed["agents"][0]["agent_id"].is_string());
    assert!(parsed["agents"][0]["catalog_tokens_estimate"].is_number());
    assert!(parsed["agents"][0]["skill_count"].is_number());
    let first_instance = parsed["skills"][0]["instance_key"].as_str().unwrap();
    assert!(
        first_instance.contains("~/"),
        "exported JSON paths must redact home prefix to ~: {first_instance}"
    );

    let md = format_report_markdown(&report, Some(std::path::Path::new("C:/fixture")));
    assert!(md.contains("# Skill Audit Report"));
    assert!(md.contains("w1-heavy"));
    assert!(
        !md.contains('\u{2014}'),
        "Markdown report must not contain U+2014"
    );
    assert!(
        !md.contains("C:/fixture/"),
        "Markdown report must redact home prefix"
    );
    let _ = Duration::from_millis(0);
}
