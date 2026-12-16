use super::*;
use gpui::{AppContext as _, Entity, TestAppContext};
use skillport_core::ipc_error::IpcError;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

#[derive(Default)]
struct Source {
    snapshot: AtomicUsize,
    reads: AtomicUsize,
}

impl DashboardSource for Source {
    fn summary(&self, _: String) -> CoreFuture<Overview> {
        let n = self.snapshot.load(SeqCst);
        Box::pin(async move {
            Ok(Overview::from(
                &skillport_core::services::dashboard::DashboardCentralSummary {
                    central_skill_count: n,
                    updates_available: 3,
                    ai_review_count: 0,
                    uncategorized_count: 0,
                    unassigned_source_count: 0,
                    readiness: Default::default(),
                    source_repositories: vec![],
                },
            ))
        })
    }
    fn tags(&self, _: String, limit: u32) -> CoreFuture<Vec<CentralTopTag>> {
        let n = self.snapshot.load(SeqCst) as u32;
        Box::pin(async move {
            Ok((0..limit)
                .map(|i| CentralTopTag {
                    id: i.to_string(),
                    name: "Web".into(),
                    count: n,
                })
                .collect())
        })
    }
    fn daily(&self, days: u32) -> CoreFuture<Vec<DailyOperationCount>> {
        let n = self.snapshot.load(SeqCst) as u32;
        Box::pin(async move {
            if n == 0 {
                return Err(IpcError::new("input.invalid", "failed", true));
            }
            Ok((1..=days)
                .map(|i| DailyOperationCount {
                    date: format!("2026-07-{i:02}"),
                    count: n,
                })
                .collect())
        })
    }
    fn logs(&self, filter: OperationLogFilter) -> CoreFuture<OperationLogPage> {
        Box::pin(async move {
            Ok(OperationLogPage {
                entries: vec![],
                total: 8,
                limit: filter.limit.unwrap(),
                offset: filter.offset.unwrap(),
            })
        })
    }
    fn census(&self) -> CoreFuture<Census> {
        self.reads.fetch_add(1, SeqCst);
        Box::pin(async { Err(IpcError::new("input.invalid", "failed", true)) })
    }
}

fn settle(
    cx: &mut TestAppContext,
    model: &Entity<DashboardModel>,
    done: impl Fn(&DashboardModel) -> bool,
) {
    for _ in 0..300 {
        cx.run_until_parked();
        if model.read_with(cx, |model, _| done(model)) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("dashboard did not settle");
}

#[gpui::test]
fn mount_waits_for_resolution_and_keeps_cross_target_history_while_local_census_fails(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    let source = Arc::new(Source::default());
    source.snapshot.store(12, SeqCst);
    let model = cx.new(|_| DashboardModel::new(source.clone()));
    model.update(cx, |m, cx| m.sync(true, None, cx));
    settle(cx, &model, |m| {
        m.daily.data().is_some() && m.logs.data().is_some()
    });
    model.read_with(cx, |m, _| {
        assert!(m.summary.data().is_none() && m.census.is_none());
        assert_eq!(m.daily.data().unwrap().len(), 14);
        let logs = m.logs.data().unwrap();
        assert_eq!((logs.limit, logs.offset), (5, 0));
    });
    let mut target = crate::models::target::local_target();
    target.kind = TargetKind::Wsl;
    target.id = "wsl".into();
    model.update(cx, |m, cx| m.sync(true, Some(&target), cx));
    settle(cx, &model, |m| {
        m.summary.data().is_some() && m.tags.data().is_some()
    });
    assert_eq!(source.reads.load(SeqCst), 0);
    source.snapshot.store(5, SeqCst);
    model.update(cx, |m, cx| {
        assert_eq!(m.summary.data().unwrap().central, 12);
        assert_eq!(m.tags.data().unwrap().len(), 6);
        m.sync(true, Some(&crate::models::target::local_target()), cx);
        assert!(m.summary.data().is_none() && m.tags.data().is_none());
        assert_eq!(m.logs.data().unwrap().total, 8);
        assert_eq!(m.daily.data().unwrap()[0].count, 12);
    });
    settle(cx, &model, |m| {
        m.summary.data().is_some() && m.census.as_ref().unwrap().failed()
    });
    model.update(cx, |m, cx| {
        assert_eq!(m.summary.data().unwrap().central, 5);
        m.sync(true, Some(&target), cx);
        assert!(m.census.is_none());
    });
    assert_eq!(source.reads.load(SeqCst), 1);
}

#[gpui::test]
fn chart_retry_is_independent_and_newest_scan_wins_before_a_job_refresh(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source = Arc::new(Source::default());
    let model = cx.new(|_| DashboardModel::new(source.clone()));
    let local = crate::models::target::local_target();
    model.update(cx, |m, cx| m.sync(true, Some(&local), cx));
    settle(cx, &model, |m| {
        m.daily.failed() && m.tags.data().is_some() && m.summary.data().is_some()
    });
    source.snapshot.store(1, SeqCst);
    model.update(cx, |m, cx| m.refresh(Section::Activity, cx));
    settle(cx, &model, |m| m.daily.data().is_some());
    model.update(cx, |m, cx| {
        assert_eq!(m.daily.data().unwrap()[0].count, 1);
        assert_eq!(m.tags.data().unwrap()[0].count, 0);
        assert_eq!(m.summary.data().unwrap().central, 0);
        m.scanned(cx);
        source.snapshot.store(2, SeqCst);
        m.scanned(cx);
    });
    settle(cx, &model, |m| {
        m.summary.data().unwrap().central == 2
            && m.daily.data().unwrap()[0].count == 2
            && m.tags.data().unwrap()[0].count == 2
    });
    source.snapshot.store(3, SeqCst);
    model.update(cx, |m, cx| m.refresh(Section::Summary, cx));
    settle(cx, &model, |m| m.summary.data().unwrap().central == 3);
    assert_eq!(source.reads.load(SeqCst), 1);
}
