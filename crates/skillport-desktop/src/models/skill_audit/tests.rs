use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{AppContext as _, TestAppContext};
use skillport_core::{
    ipc_error::IpcError,
    services::skill_audit::{
        AuditOptions, AuditSummary, SkillAuditReport, AUDIT_SCHEMA_VERSION, TOKEN_METHODOLOGY,
    },
};

use super::{LoadState, SkillAuditModel, SkillAuditSource};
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
    fail: bool,
}

#[derive(Clone, Default)]
struct StubSource(Arc<Mutex<StubState>>);

impl StubSource {
    fn push_gate(&self) -> Arc<Mutex<bool>> {
        let gate = Arc::new(Mutex::new(false));
        self.0.lock().unwrap().gates.push(gate.clone());
        gate
    }

    fn set_fail(&self, fail: bool) {
        self.0.lock().unwrap().fail = fail;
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
            if state.lock().unwrap().fail {
                Err(IpcError::new(
                    "skill_audit.scan_failed",
                    "Simulated failure",
                    true,
                ))
            } else {
                Ok(stub_report(&options))
            }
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
