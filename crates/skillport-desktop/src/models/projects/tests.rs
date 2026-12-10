use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::TestAppContext;

use super::*;

fn project(id: &str, pinned: bool, count: u32) -> ProjectDto {
    ProjectDto {
        id: id.to_string(),
        path: format!("C:/work/{id}"),
        name: id.to_string(),
        pinned,
        added_at: "2026-01-01".to_string(),
        last_scanned_at: None,
        skill_count: count,
    }
}

struct FakeSource {
    fail_pin: bool,
    rescan_gate: Arc<Mutex<bool>>,
}

impl ProjectsSource for FakeSource {
    fn list(&self) -> CoreFuture<Vec<ProjectDto>> {
        Box::pin(async {
            tokio::time::sleep(Duration::from_millis(2)).await;
            Ok(vec![project("a", false, 1), project("b", true, 3)])
        })
    }

    fn set_pinned(&self, _: String, _: bool) -> CoreFuture<()> {
        let fail = self.fail_pin;
        Box::pin(async move {
            if fail {
                Err(IpcError::new("input.invalid", "Pin failed.", true))
            } else {
                Ok(())
            }
        })
    }

    fn rescan(&self, _: String) -> CoreFuture<u32> {
        let gate = self.rescan_gate.clone();
        Box::pin(async move {
            while !*gate.lock().unwrap() {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            Ok(9)
        })
    }
}

fn create(cx: &mut TestAppContext, fail_pin: bool) -> (Entity<ProjectsModel>, Arc<Mutex<bool>>) {
    cx.executor().allow_parking();
    let gate = Arc::new(Mutex::new(false));
    let source = Arc::new(FakeSource {
        fail_pin,
        rescan_gate: gate.clone(),
    });
    let model = cx.update(|cx| ProjectsModel::create(source, cx));
    settle(cx, &model, |m| m.phase() == &ProjectsPhase::Ready);
    (model, gate)
}

fn settle(
    cx: &mut TestAppContext,
    model: &Entity<ProjectsModel>,
    done: impl Fn(&ProjectsModel) -> bool,
) {
    for _ in 0..300 {
        cx.run_until_parked();
        if model.read_with(cx, |m, _| done(m)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("projects model did not settle");
}

#[gpui::test]
fn rescan_marks_the_project_scanning_until_the_count_arrives(cx: &mut TestAppContext) {
    let (model, gate) = create(cx, false);
    model.update(cx, |m, cx| m.rescan("a", cx));
    model.read_with(cx, |m, _| assert!(m.is_scanning("a")));
    *gate.lock().unwrap() = true;
    settle(cx, &model, |m| !m.is_scanning("a"));
    model.read_with(cx, |m, _| assert_eq!(m.projects()[0].skill_count, 9));
}

#[gpui::test]
fn the_scanned_event_ends_the_scan(cx: &mut TestAppContext) {
    let (model, _gate) = create(cx, false);
    model.update(cx, |m, cx| {
        m.rescan("b", cx);
        m.on_scanned(
            &ProjectScannedPayload {
                project_id: "b".to_string(),
                skill_count: 4,
            },
            cx,
        );
    });
    model.read_with(cx, |m, _| {
        assert!(!m.is_scanning("b"));
        assert_eq!(m.projects()[1].skill_count, 4);
    });
}

#[gpui::test]
fn a_failed_pin_is_reverted(cx: &mut TestAppContext) {
    let (model, _gate) = create(cx, true);
    model.update(cx, |m, cx| m.set_pinned("a", true, cx));
    model.read_with(cx, |m, _| assert!(m.projects()[0].pinned, "optimistic"));
    settle(cx, &model, |m| m.last_error().is_some());
    model.read_with(cx, |m, _| assert!(!m.projects()[0].pinned));
}
