use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{Entity, TestAppContext};
use skillport_core::events::MigrationProgress;
use skillport_core::services::startup::{StartupDiagnostic, StartupIssue, StartupStatus};

use super::*;

fn corrupt() -> StartupStatus {
    StartupStatus::RecoveryRequired {
        issue: StartupIssue::DatabaseOpenFailed,
        diagnostic: StartupDiagnostic::Corrupt,
        can_rebuild: true,
        backup_created: false,
    }
}

fn schema_failed() -> StartupStatus {
    StartupStatus::RecoveryRequired {
        issue: StartupIssue::SchemaInitializationFailed,
        diagnostic: StartupDiagnostic::Healthy,
        can_rebuild: false,
        backup_created: false,
    }
}

// ── StartupState (pure) ─────────────────────────────────────────────

#[test]
fn checking_is_neither_ready_nor_recovery() {
    let state = StartupState::default();
    assert!(!state.is_ready());
    assert!(!state.needs_recovery());
}

#[test]
fn a_failed_initial_attempt_needs_recovery_and_offers_rebuild_only_when_corrupt() {
    let mut state = StartupState::default();
    state.settle(Some(corrupt()));
    assert!(state.needs_recovery());
    assert!(state.can_rebuild());

    state.settle(Some(schema_failed()));
    assert!(state.needs_recovery());
    assert!(!state.can_rebuild());

    state.settle(Some(StartupStatus::Fatal {
        issue: StartupIssue::DataDirectoryUnavailable,
    }));
    assert!(state.needs_recovery());
    assert!(!state.can_rebuild());
}

#[test]
fn an_unreported_initial_attempt_is_unavailable_and_retryable() {
    let mut state = StartupState::default();
    state.settle(None);
    assert!(state.is_unavailable());
    assert!(state.needs_recovery());
    assert!(!state.can_rebuild());
    assert!(state.begin(RecoveryAction::Retry));
    state.finish(Some(StartupStatus::Ready));
    assert!(state.is_ready());
    assert!(!state.is_unavailable());
}

#[test]
fn one_action_at_a_time_and_only_on_the_recovery_surface() {
    let mut state = StartupState::default();
    assert!(!state.begin(RecoveryAction::Retry), "still checking");

    state.settle(Some(schema_failed()));
    assert!(!state.begin(RecoveryAction::Rebuild), "not offered");
    assert!(state.begin(RecoveryAction::Retry));
    assert!(!state.begin(RecoveryAction::Retry), "busy");
    assert_eq!(state.action(), Some(RecoveryAction::Retry));

    state.finish(Some(StartupStatus::Ready));
    assert_eq!(state.action(), None);
    assert!(state.is_ready());
    assert!(!state.begin(RecoveryAction::Retry), "ready");
}

#[test]
fn an_unfinished_action_keeps_the_status_and_reports_the_failure() {
    let mut state = StartupState::default();
    state.settle(Some(corrupt()));
    assert!(state.begin(RecoveryAction::Rebuild));
    state.finish(None);
    assert_eq!(state.status(), &corrupt());
    assert!(state.action_failed());

    // The next action clears the error.
    assert!(state.begin(RecoveryAction::Retry));
    assert!(!state.action_failed());
}

// ── StartupModel ────────────────────────────────────────────────────

/// Initial status given at construction; retry / rebuild results scripted.
struct Scripted {
    initial: Mutex<Option<Option<StartupStatus>>>,
    retry: Mutex<StartupStatus>,
    rebuild: Mutex<Option<StartupStatus>>,
    calls: AtomicUsize,
}

impl Scripted {
    fn new(initial: Option<StartupStatus>) -> Arc<Self> {
        Arc::new(Self {
            initial: Mutex::new(Some(initial)),
            retry: Mutex::new(corrupt()),
            rebuild: Mutex::new(Some(StartupStatus::Ready)),
            calls: AtomicUsize::new(0),
        })
    }
}

impl StartupSource for Scripted {
    fn initial(&self) -> StartupFuture<Option<StartupStatus>> {
        let status = self.initial.lock().unwrap().take().flatten();
        Box::pin(async move { status })
    }

    fn retry(&self) -> StartupFuture<StartupStatus> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let status = self.retry.lock().unwrap().clone();
        Box::pin(async move { status })
    }

    fn rebuild(&self) -> StartupFuture<Option<StartupStatus>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let status = self.rebuild.lock().unwrap().clone();
        Box::pin(async move { status })
    }
}

fn settle_until(
    cx: &mut TestAppContext,
    model: &Entity<StartupModel>,
    done: impl Fn(&StartupModel) -> bool,
) {
    for _ in 0..400 {
        cx.run_until_parked();
        if cx.read(|cx| done(model.read(cx))) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the startup model did not settle");
}

#[gpui::test]
fn model_settles_on_the_initial_status(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source = Scripted::new(Some(StartupStatus::Ready));
    let model = cx.update(|cx| StartupModel::create(source, cx));
    settle_until(cx, &model, |model| model.state().is_ready());
}

#[gpui::test]
fn recovery_needed_resolves_only_for_a_failed_initial_attempt(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    for (status, expected) in [(corrupt(), true), (StartupStatus::Ready, false)] {
        let model = cx.update(|cx| StartupModel::create(Scripted::new(Some(status)), cx));
        let fired = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let wait = cx.read(|cx| model.read(cx).recovery_needed());
        let flag = fired.clone();
        cx.spawn(async move |_| {
            wait.await;
            flag.store(true, Ordering::SeqCst);
        })
        .detach();
        settle_until(cx, &model, |model| {
            model.state().needs_recovery() || model.state().is_ready()
        });
        cx.run_until_parked();
        assert_eq!(fired.load(Ordering::SeqCst), expected);
    }
}

#[gpui::test]
fn rebuild_recovers_and_retry_reports_the_same_recovery(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source = Scripted::new(Some(corrupt()));
    let model = cx.update(|cx| StartupModel::create(source.clone(), cx));
    settle_until(cx, &model, |model| model.state().needs_recovery());

    model.update(cx, |model, cx| model.retry(cx));
    assert_eq!(
        cx.read(|cx| model.read(cx).state().action()),
        Some(RecoveryAction::Retry)
    );
    // A second click while busy does nothing.
    model.update(cx, |model, cx| model.rebuild(cx));
    settle_until(cx, &model, |model| model.state().action().is_none());
    assert_eq!(source.calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        cx.read(|cx| model.read(cx).state().status().clone()),
        corrupt()
    );

    model.update(cx, |model, cx| model.rebuild(cx));
    settle_until(cx, &model, |model| model.state().is_ready());
}

#[gpui::test]
fn a_refused_rebuild_shows_the_action_error(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source = Scripted::new(Some(corrupt()));
    *source.rebuild.lock().unwrap() = None;
    let model = cx.update(|cx| StartupModel::create(source, cx));
    settle_until(cx, &model, |model| model.state().needs_recovery());

    model.update(cx, |model, cx| model.rebuild(cx));
    settle_until(cx, &model, |model| model.state().action_failed());
    assert_eq!(
        cx.read(|cx| model.read(cx).state().status().clone()),
        corrupt()
    );
}

#[gpui::test]
fn migration_notice_waits_for_the_delay_and_toasts_like_1x(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let model = cx.update(|cx| StartupModel::create(Scripted::new(Some(StartupStatus::Ready)), cx));
    let events = Arc::new(Mutex::new(Vec::new()));
    cx.update(|cx| {
        let events = events.clone();
        cx.subscribe(&model, move |_, event: &StartupEvent, _| {
            events.lock().unwrap().push(event.clone())
        })
        .detach();
    });

    // A quick run shows nothing and has nothing to report.
    model.update(cx, |model, cx| {
        model.on_migration(&MigrationProgress::Started, cx)
    });
    assert_eq!(
        cx.read(|cx| model.read(cx).migration()),
        MigrationState::Running
    );
    model.update(cx, |model, cx| {
        model.on_migration(
            &MigrationProgress::Completed {
                copied: 0,
                skipped: 3,
                failed: 0,
            },
            cx,
        )
    });
    cx.executor().advance_clock(MIGRATION_NOTICE_DELAY * 2);
    cx.run_until_parked();
    assert_eq!(
        cx.read(|cx| model.read(cx).migration()),
        MigrationState::Idle
    );
    assert!(events.lock().unwrap().is_empty());

    // A long run shows the notice, then the completion toast.
    model.update(cx, |model, cx| {
        model.on_migration(&MigrationProgress::Started, cx)
    });
    cx.executor().advance_clock(MIGRATION_NOTICE_DELAY * 2);
    cx.run_until_parked();
    assert_eq!(
        cx.read(|cx| model.read(cx).migration()),
        MigrationState::Visible
    );
    model.update(cx, |model, cx| {
        model.on_migration(
            &MigrationProgress::Completed {
                copied: 2,
                skipped: 1,
                failed: 0,
            },
            cx,
        )
    });
    model.update(cx, |model, cx| {
        model.on_migration(
            &MigrationProgress::Failed {
                error: "disk full".into(),
            },
            cx,
        )
    });
    assert_eq!(
        *events.lock().unwrap(),
        vec![
            StartupEvent::MigrationCompleted {
                copied: 2,
                skipped: 1,
                failed: 0
            },
            StartupEvent::MigrationFailed("disk full".into()),
        ]
    );
}
