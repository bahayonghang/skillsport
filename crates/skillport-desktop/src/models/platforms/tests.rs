use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::TestAppContext;

use super::*;

#[tokio::test]
async fn platform_refresh_rejects_a_different_active_target_before_scanning() {
    use skillport_core::test_support;

    let core = CoreState::pending();
    assert!(core.install(test_support::app_state(test_support::mem_pool().await)));
    let source = CorePlatformSource::new(core);
    assert!(scan_and_reload(&source, Some("wsl-stale")).await.is_err());
}

/// Snapshot `n` reports `central = n`; `scan` can be held open.
struct FakeSource {
    snapshots: AtomicUsize,
    scans: AtomicUsize,
    fail_first: bool,
    gate: Arc<Mutex<bool>>,
}

impl FakeSource {
    fn new(fail_first: bool) -> Arc<Self> {
        Arc::new(Self {
            snapshots: AtomicUsize::new(0),
            scans: AtomicUsize::new(0),
            fail_first,
            gate: Arc::new(Mutex::new(true)),
        })
    }
}

impl PlatformSource for FakeSource {
    fn snapshot(&self) -> CoreFuture<PlatformSnapshot> {
        let n = self.snapshots.fetch_add(1, Ordering::SeqCst) + 1;
        let fail = self.fail_first;
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(2)).await;
            if fail {
                return Err(IpcError::new("input.invalid", "failed", true));
            }
            Ok(PlatformSnapshot {
                counts: HashMap::from([("central".to_string(), n)]),
                collection_count: 2,
                ..PlatformSnapshot::default()
            })
        })
    }

    fn scan(&self) -> CoreFuture<()> {
        self.scans.fetch_add(1, Ordering::SeqCst);
        let gate = self.gate.clone();
        Box::pin(async move {
            while !*gate.lock().unwrap() {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            Ok(())
        })
    }
}

fn settle(
    cx: &mut TestAppContext,
    model: &Entity<PlatformModel>,
    done: impl Fn(&PlatformModel) -> bool,
) {
    for _ in 0..300 {
        cx.run_until_parked();
        if model.read_with(cx, |m, _| done(m)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("platform model did not settle");
}

#[gpui::test]
fn first_snapshot_shows_then_background_scan_refreshes(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source = FakeSource::new(false);
    *source.gate.lock().unwrap() = false;
    let model = cx.update(|cx| PlatformModel::create(source.clone(), cx));
    model.read_with(cx, |m, _| {
        assert_eq!(m.phase(), &PlatformPhase::Loading);
        assert_eq!(m.central_count(), None);
    });
    settle(cx, &model, |m| m.phase() == &PlatformPhase::Ready);
    model.read_with(cx, |m, _| {
        assert_eq!(m.central_count(), Some(1), "cached counts first");
        assert_eq!(m.collection_count(), Some(2));
        assert!(m.is_refreshing(), "scan runs in the background");
    });
    *source.gate.lock().unwrap() = true;
    settle(cx, &model, |m| !m.is_refreshing());
    model.read_with(cx, |m, _| assert_eq!(m.central_count(), Some(2)));
    assert_eq!(source.scans.load(Ordering::SeqCst), 1);
}

#[gpui::test]
fn a_failed_first_snapshot_reports_and_skips_the_scan(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source = FakeSource::new(true);
    let model = cx.update(|cx| PlatformModel::create(source.clone(), cx));
    settle(cx, &model, |m| {
        matches!(m.phase(), PlatformPhase::Failed(_))
    });
    model.read_with(cx, |m, _| assert!(!m.is_refreshing()));
    assert_eq!(source.scans.load(Ordering::SeqCst), 0);
}

#[gpui::test]
fn rescan_keeps_data_and_ignores_overlapping_requests(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source = FakeSource::new(false);
    let model = cx.update(|cx| PlatformModel::create(source.clone(), cx));
    settle(cx, &model, |m| {
        m.phase() == &PlatformPhase::Ready && !m.is_refreshing()
    });
    *source.gate.lock().unwrap() = false;
    model.update(cx, |m, cx| {
        m.rescan(cx);
        m.rescan(cx);
    });
    model.read_with(cx, |m, _| {
        assert!(m.is_refreshing());
        assert_eq!(m.central_count(), Some(2), "old counts stay");
    });
    *source.gate.lock().unwrap() = true;
    settle(cx, &model, |m| !m.is_refreshing());
    assert_eq!(source.scans.load(Ordering::SeqCst), 2);
}
