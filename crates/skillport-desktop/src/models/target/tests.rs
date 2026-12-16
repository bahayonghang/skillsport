use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::TestAppContext;
use skillport_core::targets::{TargetKind, TargetSummary};

use super::*;

fn target(id: &str, kind: TargetKind, active: bool) -> TargetSummary {
    TargetSummary {
        id: id.to_string(),
        kind,
        label: id.to_string(),
        host: (kind == TargetKind::Ssh).then(|| "example.test".to_string()),
        username: (kind == TargetKind::Ssh).then(|| "me".to_string()),
        port: None,
        is_active: active,
        ..local_target()
    }
}

fn list(active: &str) -> Vec<TargetSummary> {
    vec![
        target("local", TargetKind::Local, active == "local"),
        target("ssh-a", TargetKind::Ssh, active == "ssh-a"),
        target("wsl-ubuntu", TargetKind::Wsl, active == "wsl-ubuntu"),
    ]
}

#[test]
fn placeholder_is_local_and_unresolved() {
    let state = TargetState::default();
    assert_eq!(state.active().id, "local");
    assert!(!state.is_resolved());
    assert_eq!(state.reachability(), &Reachability::Idle);
}

#[test]
fn an_active_ssh_target_is_probed_once_and_kept_while_reachable() {
    let mut state = TargetState::default();
    let probe = state.apply_list(list("ssh-a")).expect("probe");
    assert_eq!(probe.0, "ssh-a");
    assert_eq!(
        state.reachability(),
        &Reachability::Checking("ssh-a".into())
    );
    assert!(state.finish_probe("ssh-a", probe.1, true));
    assert_eq!(
        state.reachability(),
        &Reachability::Reachable("ssh-a".into())
    );
    // Same endpoint again: no new probe.
    assert_eq!(state.apply_list(list("ssh-a")), None);
    assert_eq!(
        state.reachability(),
        &Reachability::Reachable("ssh-a".into())
    );
}

#[test]
fn stale_probe_results_are_ignored() {
    let mut state = TargetState::default();
    let (_, first) = state.apply_list(list("ssh-a")).unwrap();
    assert!(state.finish_probe("ssh-a", first, false));
    let (_, second) = state.apply_list(list("ssh-a")).unwrap();
    assert!(!state.finish_probe("ssh-a", first, true), "older serial");
    assert!(state.finish_probe("ssh-a", second, true));
    state.apply_list(list("local"));
    assert!(
        !state.finish_probe("ssh-a", second, false),
        "no longer active"
    );
    assert_eq!(state.reachability(), &Reachability::Idle);
}

#[test]
fn switch_plans() {
    let mut state = TargetState::default();
    state.apply_list(list("local"));
    assert_eq!(state.begin_switch("local"), SwitchPlan::Nothing);
    assert_eq!(state.begin_switch("missing"), SwitchPlan::Nothing);
    assert_eq!(
        state.begin_switch("ssh-a"),
        SwitchPlan::ProbeThenActivate {
            id: "ssh-a".into(),
            label: "ssh-a".into()
        }
    );
    assert_eq!(state.switching(), Some("ssh-a"));
    assert_eq!(
        state.begin_switch("wsl-ubuntu"),
        SwitchPlan::Nothing,
        "busy"
    );
    state.fail_switch(SwitchError::Unreachable {
        label: "ssh-a".into(),
    });
    assert_eq!(state.switching(), None);
    assert_eq!(
        state.error(),
        Some(&SwitchError::Unreachable {
            label: "ssh-a".into()
        })
    );
    assert_eq!(
        state.begin_switch("wsl-ubuntu"),
        SwitchPlan::Activate("wsl-ubuntu".into())
    );
    assert_eq!(state.error(), None, "a new switch clears the error");
    state.finish_switch(target("wsl-ubuntu", TargetKind::Wsl, true));
    assert_eq!(state.active().id, "wsl-ubuntu");
    assert!(state
        .targets()
        .iter()
        .all(|t| t.is_active == (t.id == "wsl-ubuntu")));
}

#[gpui::test]
fn settings_reload_after_removing_the_active_remote_refreshes_local_pages(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source = Arc::new(FakeSource {
        active: Mutex::new("wsl-ubuntu".into()),
        reachable: true,
        calls: Arc::new(Mutex::new(Vec::new())),
    });
    let model = cx.update(|cx| TargetModel::create(source.clone(), cx));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let events = seen.clone();
    cx.update(|cx| {
        cx.subscribe(&model, move |_, event: &TargetSwitched, _| {
            events.lock().unwrap().push(event.0.clone())
        })
        .detach()
    });
    settle(cx, &model, |s| {
        s.is_resolved() && s.active().id == "wsl-ubuntu"
    });
    // The core transaction for delete_target selected Local.
    *source.active.lock().unwrap() = "local".into();
    model.update(cx, |m, cx| m.reload(cx));
    settle(cx, &model, |s| s.active().id == "local");
    assert_eq!(*seen.lock().unwrap(), ["local"]);
}

/// A scripted source: `reachable` answers probes; every call is recorded.
struct FakeSource {
    active: Mutex<String>,
    reachable: bool,
    calls: Arc<Mutex<Vec<String>>>,
}

impl TargetSource for FakeSource {
    fn list(&self) -> CoreFuture<Vec<TargetSummary>> {
        self.calls.lock().unwrap().push("list".into());
        let active = self.active.lock().unwrap().clone();
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(2)).await;
            Ok(list(&active))
        })
    }

    fn activate(&self, target: String) -> CoreFuture<TargetSummary> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("activate {target}"));
        *self.active.lock().unwrap() = target.clone();
        Box::pin(async move {
            let kind = if target.starts_with("ssh-") {
                TargetKind::Ssh
            } else {
                TargetKind::Wsl
            };
            Ok(self::target(&target, kind, true))
        })
    }

    fn probe_ssh(&self, target: String) -> CoreFuture<bool> {
        self.calls.lock().unwrap().push(format!("probe {target}"));
        let reachable = self.reachable;
        Box::pin(async move { Ok(reachable) })
    }
}

fn settle(
    cx: &mut TestAppContext,
    model: &Entity<TargetModel>,
    done: impl Fn(&TargetState) -> bool,
) {
    for _ in 0..300 {
        cx.run_until_parked();
        if model.read_with(cx, |m, _| done(m.state())) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("target model did not settle");
}

#[gpui::test]
fn switching_to_an_unreachable_ssh_target_keeps_the_current_one(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let source = Arc::new(FakeSource {
        active: Mutex::new("local".into()),
        reachable: false,
        calls: calls.clone(),
    });
    let model = cx.update(|cx| TargetModel::create(source, cx));
    settle(cx, &model, TargetState::is_resolved);
    model.update(cx, |m, cx| m.switch("ssh-a", cx));
    settle(cx, &model, |s| s.switching().is_none());
    model.read_with(cx, |m, _| {
        assert_eq!(m.state().active().id, "local");
        assert_eq!(
            m.state().error(),
            Some(&SwitchError::Unreachable {
                label: "ssh-a".into()
            })
        );
    });
    assert_eq!(*calls.lock().unwrap(), ["list", "probe ssh-a"]);
}

#[gpui::test]
fn switching_to_a_wsl_target_activates_reloads_and_emits(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let source = Arc::new(FakeSource {
        active: Mutex::new("local".into()),
        reachable: true,
        calls: calls.clone(),
    });
    let model = cx.update(|cx| TargetModel::create(source, cx));
    let switched = Arc::new(Mutex::new(Vec::new()));
    let seen = switched.clone();
    cx.update(|cx| {
        cx.subscribe(&model, move |_, event: &TargetSwitched, _| {
            seen.lock().unwrap().push(event.0.clone());
        })
        .detach();
    });
    settle(cx, &model, TargetState::is_resolved);
    model.update(cx, |m, cx| m.switch("wsl-ubuntu", cx));
    settle(cx, &model, |s| {
        s.switching().is_none() && s.active().id == "wsl-ubuntu" && s.targets()[2].is_active
    });
    assert_eq!(*switched.lock().unwrap(), ["wsl-ubuntu"]);
    assert_eq!(
        *calls.lock().unwrap(),
        ["list", "activate wsl-ubuntu", "list"]
    );
}
