use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{AppContext as _, TestAppContext};
use skillport_core::{
    ipc_error::IpcError,
    services::skill_audit::{
        simulate_batch_plan, AuditAgentSummary, AuditBatchPlan, AuditBatchResult,
        AuditBatchSelection, AuditExecutionItemResult, AuditExecutionStatus, AuditLinkType,
        AuditOptimizationAction, AuditOptions, AuditSkillItem, AuditSourceKind, AuditSummary,
        BrokenLinkKind, BudgetTier, CollisionPolicy, RepairableCentralPreview,
        SkillArchiveManifest, SkillArchiveRecord, SkillArchiveRestoreResult, SkillAuditReport,
        SkillOwnership, SkillVisibility, UsageCoverage, AUDIT_SCHEMA_VERSION, TOKEN_METHODOLOGY,
    },
};

use super::{ArchivesState, LoadState, SkillAuditModel, SkillAuditSource, StagingQueue};
use crate::models::core_future::CoreFuture;

fn stub_report(options: &AuditOptions) -> SkillAuditReport {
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

#[derive(Default)]
struct StubState {
    calls: Vec<AuditOptions>,
    gates: Vec<Arc<Mutex<bool>>>,
    sim_gates: Vec<Arc<Mutex<bool>>>,
    exports: Vec<(PathBuf, String)>,
    fail: bool,
    custom_report: Option<SkillAuditReport>,
    archives: Vec<SkillArchiveRecord>,
    restore_conflict: bool,
    exec_drifted_once: bool,
    exec_calls: usize,
}

#[derive(Clone, Default)]
struct StubSource(Arc<Mutex<StubState>>);

impl StubSource {
    fn push_gate(&self) -> Arc<Mutex<bool>> {
        let gate = Arc::new(Mutex::new(false));
        self.0.lock().unwrap().gates.push(gate.clone());
        gate
    }

    fn push_sim_gate(&self) -> Arc<Mutex<bool>> {
        let gate = Arc::new(Mutex::new(false));
        self.0.lock().unwrap().sim_gates.push(gate.clone());
        gate
    }

    fn exports(&self) -> Vec<(PathBuf, String)> {
        self.0.lock().unwrap().exports.clone()
    }

    fn set_fail(&self, fail: bool) {
        self.0.lock().unwrap().fail = fail;
    }

    fn set_report(&self, report: SkillAuditReport) {
        self.0.lock().unwrap().custom_report = Some(report);
    }

    fn set_archives(&self, archives: Vec<SkillArchiveRecord>) {
        self.0.lock().unwrap().archives = archives;
    }

    fn set_restore_conflict(&self, conflict: bool) {
        self.0.lock().unwrap().restore_conflict = conflict;
    }

    fn set_exec_drifted_once(&self, drifted: bool) {
        self.0.lock().unwrap().exec_drifted_once = drifted;
    }

    fn calls(&self) -> Vec<AuditOptions> {
        self.0.lock().unwrap().calls.clone()
    }
}

impl SkillAuditSource for StubSource {
    fn scan(&self, options: AuditOptions) -> CoreFuture<SkillAuditReport> {
        let gate = {
            let mut st = self.0.lock().unwrap();
            st.calls.push(options.clone());
            if st.gates.is_empty() {
                None
            } else {
                Some(st.gates.remove(0))
            }
        };
        let state = self.0.clone();
        Box::pin(async move {
            if let Some(gate) = gate {
                while !*gate.lock().unwrap() {
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            }
            let (fail, custom) = {
                let st = state.lock().unwrap();
                (st.fail, st.custom_report.clone())
            };
            if fail {
                Err(IpcError::new(
                    "skill_audit.scan_failed",
                    "Simulated failure",
                    true,
                ))
            } else {
                Ok(custom.unwrap_or_else(|| stub_report(&options)))
            }
        })
    }

    fn simulate(
        &self,
        report: SkillAuditReport,
        selections: Vec<AuditBatchSelection>,
    ) -> CoreFuture<AuditBatchPlan> {
        let gate = {
            let mut st = self.0.lock().unwrap();
            if st.sim_gates.is_empty() {
                None
            } else {
                Some(st.sim_gates.remove(0))
            }
        };
        Box::pin(async move {
            if let Some(gate) = gate {
                while !*gate.lock().unwrap() {
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
            }
            Ok(simulate_batch_plan(&report, &selections))
        })
    }

    fn execute(&self, plan: AuditBatchPlan) -> CoreFuture<AuditBatchResult> {
        let state = self.0.clone();
        Box::pin(async move {
            let drift_now = {
                let mut st = state.lock().unwrap();
                st.exec_calls += 1;
                if st.exec_drifted_once {
                    st.exec_drifted_once = false;
                    true
                } else {
                    false
                }
            };
            let mut items = Vec::new();
            let mut succeeded = 0;
            let mut drifted = 0;
            for item in plan.items {
                if drift_now {
                    drifted += 1;
                    items.push(AuditExecutionItemResult {
                        mount_key: item.mount_key,
                        path: item.path,
                        slug: item.slug,
                        affected_agents: item.affected_agents,
                        action: item.action,
                        status: AuditExecutionStatus::SkippedDrift,
                        archive_id: None,
                        reason_code: Some("toctou_drift".into()),
                        message: "Content drifted under lock".into(),
                    });
                } else {
                    succeeded += 1;
                    items.push(AuditExecutionItemResult {
                        mount_key: item.mount_key,
                        path: item.path,
                        slug: item.slug,
                        affected_agents: item.affected_agents,
                        action: item.action,
                        status: AuditExecutionStatus::Succeeded,
                        archive_id: None,
                        reason_code: None,
                        message: "OK".into(),
                    });
                }
            }
            Ok(AuditBatchResult {
                items,
                succeeded_count: succeeded,
                skipped_drift_count: drifted,
                blocked_count: 0,
                failed_count: 0,
            })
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
            if st.restore_conflict {
                return Err(IpcError::new(
                    "skill_audit.destination_exists",
                    "The original skill path already exists and cannot be overwritten.",
                    false,
                ));
            }
            st.archives.retain(|a| a.manifest.archive_id != archive_id);
            Ok(SkillArchiveRestoreResult {
                archive_id,
                restored_path: "C:/fixture/restored".into(),
                content_sha256: "abc".into(),
                byte_size: 1024,
            })
        })
    }

    fn trash_archive(&self, archive_id: String) -> CoreFuture<()> {
        let state = self.0.clone();
        Box::pin(async move {
            state
                .lock()
                .unwrap()
                .archives
                .retain(|a| a.manifest.archive_id != archive_id);
            Ok(())
        })
    }

    fn write_export(&self, path: PathBuf, content: String) -> CoreFuture<()> {
        let state = self.0.clone();
        Box::pin(async move {
            state.lock().unwrap().exports.push((path, content));
            Ok(())
        })
    }
}

fn wait_until(cx: &mut TestAppContext, done: impl Fn(&gpui::App) -> bool) {
    for _ in 0..400 {
        cx.run_until_parked();
        if cx.read(&done) {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("condition did not settle");
}

#[gpui::test]
fn non_local_blocks_scan_and_cancels_in_flight_work(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source = StubSource::default();
    let gate = source.push_gate();
    let model = cx.new(|_| SkillAuditModel::new(Arc::new(source.clone())));

    // Not local yet -> scan is a no-op
    model.update(cx, |m, cx| m.scan(cx));
    assert!(source.calls().is_empty());
    assert!(matches!(
        model.read_with(cx, |m, _| m.state().clone()),
        LoadState::Idle
    ));

    // Switch to Local and start scan -> Loading
    model.update(cx, |m, cx| {
        m.set_local(true, cx);
        m.scan(cx);
    });
    assert_eq!(source.calls().len(), 1);
    assert!(matches!(
        model.read_with(cx, |m, _| m.state().clone()),
        LoadState::Loading
    ));

    // Switch off Local before completion -> cancels and drops state
    model.update(cx, |m, cx| m.set_local(false, cx));
    *gate.lock().unwrap() = true;
    for _ in 0..10 {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(matches!(
        model.read_with(cx, |m, _| m.state().clone()),
        LoadState::Idle
    ));
    assert!(!model.read_with(cx, |m, _| m.is_refreshing()));
}

#[gpui::test]
fn rapid_rescans_ignore_stale_generation_and_handle_error_retry(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source = StubSource::default();
    let gate1 = source.push_gate();
    let gate2 = source.push_gate();
    let model = cx.new(|_| SkillAuditModel::new(Arc::new(source.clone())));

    model.update(cx, |m, cx| {
        m.set_local(true, cx);
        m.scan(cx);
        m.set_unused_days(90, cx);
    });
    assert_eq!(source.calls().len(), 2);
    assert_eq!(source.calls()[0].unused_threshold_days, 30);
    assert_eq!(source.calls()[1].unused_threshold_days, 90);

    // Finish newer scan first, then release stale older scan
    *gate2.lock().unwrap() = true;
    wait_until(cx, |cx| model.read(cx).report().is_some());
    *gate1.lock().unwrap() = true;
    for _ in 0..10 {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        model.read_with(cx, |m, _| m.report().unwrap().unused_threshold_days),
        90
    );

    // Toggle include_projects with failure -> Error, then retry -> Ready
    source.set_fail(true);
    model.update(cx, |m, cx| m.set_include_projects(true, cx));
    wait_until(cx, |cx| {
        matches!(model.read(cx).state(), LoadState::Error(_))
    });

    source.set_fail(false);
    model.update(cx, |m, cx| m.scan(cx));
    wait_until(cx, |cx| {
        model.read(cx).report().is_some_and(|r| r.include_projects)
    });
}

fn make_item(agent: &str, slug: &str, mount_key: &str, writable: bool) -> AuditSkillItem {
    AuditSkillItem {
        display_key: format!("{agent}::{mount_key}"),
        mount_key: mount_key.into(),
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
        path: mount_key.into(),
        root_path: format!("C:/fixture/{agent}/skills"),
        link_type: AuditLinkType::Symlink,
        broken_link_kind: None,
        symlink_target: Some(format!("C:/fixture/central/{slug}")),
        ownership: if writable {
            SkillOwnership::ManagedCentral
        } else {
            SkillOwnership::ReadOnlyPlugin
        },
        writable,
        write_block_reason: (!writable).then(|| "read_only_plugin".into()),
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
        disk_bytes: 4096,
        file_count: 2,
        disk_truncated: false,
        top_files: Vec::new(),
        raw_catalog_tokens: Some(100),
        effective_catalog_tokens: 100,
        estimated_catalog_bytes: 400,
        description_chars: 100,
        description_text: "desc".into(),
        body_tokens: Some(300),
        body_lines: 40,
        skill_md_sha256: Some("sha".into()),
        usage_coverage: UsageCoverage::Available,
        call_count: Some(1),
        last_used_ms: Some(1_700_000_000_000),
        unused_days_elapsed: Some(40),
        issues: Vec::new(),
        issue_details: Vec::new(),
        observation_row_id: None,
    }
}

fn report_with(skills: Vec<AuditSkillItem>) -> SkillAuditReport {
    let mut r = stub_report(&AuditOptions::default());
    r.agents = vec![AuditAgentSummary {
        agent_id: "claude-code".into(),
        display_name: "Claude Code".into(),
        roots: vec!["C:/fixture/claude-code/skills".into()],
        collision_policy: CollisionPolicy::KeepAll,
        skill_count: skills.len(),
        automatic_count: skills.len(),
        name_only_count: 0,
        manual_or_conditional_count: 0,
        disabled_count: 0,
        catalog_tokens_estimate: 100,
        estimated_catalog_bytes: 400,
        host_catalog_byte_limit: None,
        included_count: None,
        host_truncation_risk: false,
        budget_tier: BudgetTier::Ok,
        body_tokens_sum_estimate: 300,
        logical_disk_bytes: 4096,
        usage_coverage: UsageCoverage::Available,
    }];
    r.skills = skills;
    r
}

#[test]
fn staging_queue_merges_shared_mounts_reconciles_and_counts_outside_filter() {
    let shared_mk = "C:/fixture/universal/skills/shared";
    let mut s1 = make_item("claude-code", "shared", shared_mk, true);
    s1.affected_agents = vec!["claude-code".into(), "codex".into()];
    let mut s2 = make_item("codex", "shared", shared_mk, true);
    s2.affected_agents = vec!["claude-code".into(), "codex".into()];
    let s3 = make_item("codex", "ro", "C:/fixture/codex/skills/ro", false);
    let s4 = make_item("codex", "other", "C:/fixture/codex/skills/other", true);
    let rep = report_with(vec![s1, s2, s3, s4]);

    let mut q = StagingQueue::default();
    assert!(q.toggle(&rep, shared_mk, Some(rep.skills[0].display_key.clone())));
    // Toggling non-writable mount is rejected
    assert!(!q.toggle(&rep, "C:/fixture/codex/skills/ro", None));
    // Range selection across 0..=3 skips non-writable index 2 and merges shared mount indices 0 & 1
    assert!(q.stage_range_visible(&rep, &[0, 1, 2, 3], Some(0), 3));
    assert_eq!(q.len(), 2);
    // Visible rows [0] only show shared_mk -> `other` is outside filter (1)
    assert_eq!(q.outside_filter_count(&rep, &[0]), 1);

    // Reconcile drops disappeared `other` and newly locked `shared`
    let mut locked = make_item("claude-code", "shared", shared_mk, false);
    locked.ownership = SkillOwnership::SkillsCliManaged;
    let rep2 = report_with(vec![locked]);
    assert!(q.reconcile(&rep2));
    assert!(q.is_empty());
}

#[gpui::test]
fn model_simulates_positive_repair_delta_executes_retries_and_manages_archives(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    let mut repair = make_item(
        "claude-code",
        "broken-fix",
        "C:/fixture/claude-code/skills/broken-fix",
        true,
    );
    repair.link_type = AuditLinkType::BrokenLink;
    repair.broken_link_kind = Some(BrokenLinkKind::DanglingTarget);
    repair.effective_catalog_tokens = 0;
    repair.raw_catalog_tokens = None;
    repair.repairable_central_uid = Some("central-fix".into());
    repair.repairable_central_preview = Some(RepairableCentralPreview {
        name: "broken-fix".into(),
        normalized_name: "broken-fix".into(),
        description_text: "Fixed".into(),
        visibility: SkillVisibility::Automatic,
        raw_catalog_tokens: Some(150),
        effective_catalog_tokens: 150,
        estimated_catalog_bytes: 600,
        body_tokens: Some(400),
        physical_key: "C:/fixture/central/broken-fix".into(),
    });

    let source = StubSource::default();
    source.set_report(report_with(vec![repair]));
    source.set_exec_drifted_once(true);
    source.set_restore_conflict(true);
    source.set_archives(vec![SkillArchiveRecord {
        manifest: SkillArchiveManifest {
            schema_version: 1,
            archive_id: "arch-1".into(),
            archived_at_ms: 1_760_000_000_000,
            mount_key: "C:/fixture/claude-code/skills/old".into(),
            affected_agents: vec!["claude-code".into()],
            skill_id: "old".into(),
            skill_name: "Old Skill".into(),
            original_path: "C:/fixture/claude-code/skills/old".into(),
            original_link_type: AuditLinkType::Copy,
            symlink_target: None,
            reason: "Archive".into(),
            content_sha256: "sha".into(),
            byte_size: 2048,
            catalog_tokens: 50,
            body_tokens: 200,
        },
        archive_dir: "C:/fixture/archive/arch-1".into(),
        payload_exists: true,
    }]);

    let model = cx.new(|_| SkillAuditModel::new(Arc::new(source.clone())));
    model.update(cx, |m, cx| {
        m.set_local(true, cx);
        m.scan(cx);
    });
    wait_until(cx, |cx| model.read(cx).report().is_some());

    model.update(cx, |m, cx| {
        m.toggle_stage_mount("C:/fixture/claude-code/skills/broken-fix", None, cx);
    });
    wait_until(cx, |cx| {
        !model.read(cx).is_simulating() && model.read(cx).staged_plan().is_some()
    });
    let plan = model.read_with(cx, |m, _| m.staged_plan().cloned().unwrap());
    assert_eq!(plan.agent_catalog_deltas[0].net_catalog_tokens_delta, 150);

    // Execute -> first attempt returns SkippedDrift
    model.update(cx, |m, cx| m.execute_plan(plan, cx));
    wait_until(cx, |cx| model.read(cx).last_execution().is_some());
    assert_eq!(
        model.read_with(cx, |m, _| m
            .last_execution()
            .unwrap()
            .as_ref()
            .unwrap()
            .skipped_drift_count),
        1
    );

    // Single-item retry -> succeeds and updates merged counts
    model.update(cx, |m, cx| {
        m.retry_execution_item(
            "C:/fixture/claude-code/skills/broken-fix".into(),
            AuditOptimizationAction::RepairBrokenLinkToCentral,
            cx,
        );
    });
    wait_until(cx, |cx| {
        model.read(cx).last_execution().is_some_and(|r| {
            r.as_ref()
                .is_ok_and(|batch| batch.succeeded_count == 1 && batch.skipped_drift_count == 0)
        })
    });

    // Archive load, conflict error on restore, then trash
    model.update(cx, |m, cx| m.load_archives(cx));
    wait_until(cx, |cx| {
        matches!(model.read(cx).archives_state(), ArchivesState::Ready(_))
    });
    model.update(cx, |m, cx| {
        m.restore_archive("arch-1".into(), "Old Skill".into(), cx)
    });
    wait_until(cx, |cx| model.read(cx).archive_error().is_some());
    assert_eq!(model.read_with(cx, |m, _| m.archives().unwrap().len()), 1);

    model.update(cx, |m, cx| {
        m.trash_archive("arch-1".into(), "Old Skill".into(), cx)
    });
    wait_until(cx, |cx| {
        model
            .read(cx)
            .archives()
            .is_some_and(|list| list.is_empty())
    });
}

#[gpui::test]
fn async_simulation_drops_stale_replies_and_write_export_routes_through_source(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    let s1 = make_item("claude-code", "skill-one", "C:/fixture/claude/one", true);
    let s2 = make_item("claude-code", "skill-two", "C:/fixture/claude/two", true);

    let source = StubSource::default();
    source.set_report(report_with(vec![s1, s2]));
    let sim_gate_1 = source.push_sim_gate();
    let sim_gate_2 = source.push_sim_gate();

    let model = cx.new(|_| SkillAuditModel::new(Arc::new(source.clone())));
    model.update(cx, |m, cx| {
        m.set_local(true, cx);
        m.scan(cx);
    });
    wait_until(cx, |cx| model.read(cx).report().is_some());

    // Trigger two rapid staging changes so simulation #1 and #2 overlap
    model.update(cx, |m, cx| {
        m.toggle_stage_mount("C:/fixture/claude/one", None, cx);
        m.toggle_stage_mount("C:/fixture/claude/two", None, cx);
    });
    assert!(model.read_with(cx, |m, _| m.is_simulating()));

    // Finish newer simulation #2 first (2 items), then release stale simulation #1 (1 item)
    *sim_gate_2.lock().unwrap() = true;
    wait_until(cx, |cx| {
        !model.read(cx).is_simulating()
            && model
                .read(cx)
                .staged_plan()
                .is_some_and(|p| p.items.len() == 2)
    });
    *sim_gate_1.lock().unwrap() = true;
    for _ in 0..10 {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        model.read_with(cx, |m, _| m.staged_plan().unwrap().items.len()),
        2,
        "stale simulation reply must be dropped"
    );

    // Export writes route through SkillAuditSource::write_export (never UI-thread std::fs)
    let task = model.update(cx, |m, cx| {
        m.write_export(PathBuf::from("C:/fixture/out.json"), "{}".into(), cx)
    });
    wait_until(cx, |_| !source.exports().is_empty());
    drop(task);
    assert_eq!(
        source.exports(),
        vec![(PathBuf::from("C:/fixture/out.json"), "{}".to_string())]
    );
}
