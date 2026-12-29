//! Start-up in the shell (W1-09): the recovery view and its actions, the
//! migration notice and toasts, the first-run onboarding (skip, finish,
//! re-open from Settings) and the external-change reload.

mod support;

use std::sync::atomic::Ordering;

use gpui::{SharedString, TestAppContext, VisualTestContext};
use skillport_core::events::MigrationProgress;
use skillport_core::services::startup::{StartupDiagnostic, StartupIssue, StartupStatus};
use skillport_desktop::models::data_watch::DEBOUNCE;
use skillport_desktop::models::startup::MIGRATION_NOTICE_DELAY;
use skillport_desktop::shell::route::Route;
use support::shell::{mount_shell_with, settle, Harness, ShellOptions};
use support::ui::{click, modal_ids, redraw, toast_messages};

fn corrupt() -> StartupStatus {
    StartupStatus::RecoveryRequired {
        issue: StartupIssue::DatabaseOpenFailed,
        diagnostic: StartupDiagnostic::Corrupt,
        can_rebuild: true,
        backup_created: false,
    }
}

fn shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    redraw(cx);
    cx.debug_bounds(selector).is_some()
}

fn click_on(cx: &mut VisualTestContext, selector: &'static str) {
    redraw(cx);
    let center = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
        .center();
    click(cx, center.x, center.y);
}

fn writes(harness: &Harness) -> Vec<(String, String)> {
    harness.store.take()
}

fn onboarding_open(cx: &mut VisualTestContext) -> bool {
    redraw(cx);
    modal_ids(cx).contains(&SharedString::from("onboarding"))
}

#[gpui::test]
fn a_warm_deep_link_opens_import_on_the_current_page(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Dashboard,
            ..Default::default()
        },
    );
    assert!(shown(cx, "dashboard-central"));
    harness
        .view
        .update(cx, |view, cx| view.navigate(Route::Settings, cx));
    assert!(shown(cx, "settings-show-onboarding"));
    assert!(!shown(cx, "import-notice"));
    let intent = skillport_core::services::deep_link::parse_import_deep_link(
        "skillport://import?source=https%3A%2F%2Fgithub.com%2Fowner%2Frepo",
    )
    .unwrap();
    harness
        .intents
        .update(cx, |model, cx| model.deliver(&intent, cx));
    assert!(shown(cx, "import-notice"));
    harness.intents.update(cx, |model, cx| model.dismiss(cx));
    assert!(!shown(cx, "import-notice"));
    assert!(shown(cx, "settings-show-onboarding"));
    harness
        .view
        .update(cx, |view, cx| view.navigate(Route::Dashboard, cx));
    harness
        .intents
        .update(cx, |model, cx| model.deliver(&intent, cx));
    assert!(shown(cx, "github-input"));
    assert!(shown(cx, "dashboard-central"));
    assert_eq!(
        harness.view.read_with(cx, |view, _| view.route().clone()),
        Route::Dashboard
    );
    click_on(cx, "dialog-close");
    assert!(!shown(cx, "import-notice"));
    assert!(shown(cx, "dashboard-central"));
}

#[gpui::test]
fn dashboard_startup_preserves_a_pending_import_through_onboarding(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Dashboard,
            pending_import: Some(
                skillport_core::services::deep_link::parse_import_deep_link(
                    "skillport://import?source=https%3A%2F%2Fgithub.com%2Fowner%2Frepo",
                )
                .unwrap(),
            ),
            onboarding_completed: false,
            ..ShellOptions::default()
        },
    );
    assert!(onboarding_open(cx));
    click_on(cx, "onboarding-skip");
    assert!(shown(cx, "import-notice"));
    harness.intents.update(cx, |model, cx| model.dismiss(cx));
    assert!(!shown(cx, "import-notice"));
    assert!(shown(cx, "dashboard-central"));
}

// ── Recovery ────────────────────────────────────────────────────────

#[gpui::test]
fn a_corrupt_database_replaces_the_body_with_the_recovery_view(cx: &mut TestAppContext) {
    let (_, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Dashboard,
            startup: corrupt(),
            ..ShellOptions::default()
        },
    );
    assert!(shown(cx, "startup-recovery"));
    assert!(!shown(cx, "dashboard-central"));
    assert!(!shown(cx, "sidebar") && !shown(cx, "content"));
    assert!(shown(cx, "title-sidebar-toggle"), "the title bar stays");
    for action in ["startup-retry", "startup-rebuild", "startup-exit"] {
        assert!(shown(cx, action), "{action}");
    }
    assert!(
        !onboarding_open(cx),
        "no onboarding before start-up is ready"
    );
}

#[gpui::test]
fn rebuild_is_offered_only_for_a_confirmed_corruption(cx: &mut TestAppContext) {
    let (_, cx) = mount_shell_with(
        cx,
        ShellOptions {
            startup: StartupStatus::RecoveryRequired {
                issue: StartupIssue::SchemaInitializationFailed,
                diagnostic: StartupDiagnostic::Healthy,
                can_rebuild: false,
                backup_created: false,
            },
            ..ShellOptions::default()
        },
    );
    assert!(shown(cx, "startup-retry") && shown(cx, "startup-exit"));
    assert!(!shown(cx, "startup-rebuild"));
}

#[gpui::test]
fn retry_that_still_fails_keeps_the_recovery_view(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            startup: corrupt(),
            ..ShellOptions::default()
        },
    );
    *harness.startup_source.retry.lock().unwrap() = corrupt();
    click_on(cx, "startup-retry");
    settle(cx, |cx| harness.startup.read(cx).state().action().is_none());
    assert_eq!(*harness.startup_source.calls.lock().unwrap(), ["retry"]);
    assert!(shown(cx, "startup-recovery"));
}

#[gpui::test]
fn rebuild_reaches_the_shell_and_then_offers_the_onboarding(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Dashboard,
            startup: corrupt(),
            onboarding_completed: false,
            ..ShellOptions::default()
        },
    );
    click_on(cx, "startup-rebuild");
    settle(cx, |cx| harness.startup.read(cx).state().is_ready());
    assert_eq!(*harness.startup_source.calls.lock().unwrap(), ["rebuild"]);
    assert!(!shown(cx, "startup-recovery"));
    assert!(shown(cx, "sidebar") && shown(cx, "content"));
    assert!(shown(cx, "dashboard-central"));
    assert!(onboarding_open(cx), "first run once start-up is ready");
}

#[gpui::test]
fn a_refused_rebuild_shows_the_action_error_and_stays(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            startup: corrupt(),
            ..ShellOptions::default()
        },
    );
    *harness.startup_source.rebuild.lock().unwrap() = None;
    assert!(!shown(cx, "startup-action-error"));
    click_on(cx, "startup-rebuild");
    settle(cx, |cx| harness.startup.read(cx).state().action_failed());
    assert!(shown(cx, "startup-action-error"));
    assert!(shown(cx, "startup-recovery"));
}

// ── Migration ───────────────────────────────────────────────────────

#[gpui::test]
fn migration_failure_before_mount_is_shown_once_without_details(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            early_migration: Some(MigrationProgress::Failed {
                error: "private path".into(),
            }),
            ..ShellOptions::default()
        },
    );
    assert_eq!(
        toast_messages(cx),
        ["Legacy Central migration failed. Check the runtime logs."]
    );
    harness.startup.update(cx, |model, cx| {
        model.on_migration(&MigrationProgress::Started, cx)
    });
    redraw(cx);
    assert_eq!(toast_messages(cx).len(), 1);
}

#[gpui::test]
fn a_long_migration_shows_the_notice_then_the_1x_toast(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell_with(cx, ShellOptions::default());
    harness.startup.update(cx, |model, cx| {
        model.on_migration(&MigrationProgress::Started, cx)
    });
    assert!(!shown(cx, "startup-migration"), "not before the delay");
    cx.executor().advance_clock(MIGRATION_NOTICE_DELAY * 2);
    assert!(shown(cx, "startup-migration"));

    harness.startup.update(cx, |model, cx| {
        model.on_migration(
            &MigrationProgress::Completed {
                copied: 2,
                skipped: 1,
                failed: 0,
            },
            cx,
        )
    });
    assert!(!shown(cx, "startup-migration"));
    assert_eq!(
        toast_messages(cx),
        ["Legacy Central migration finished: copied 2, skipped 1, failed 0"]
    );
}

// ── Onboarding ──────────────────────────────────────────────────────

#[gpui::test]
fn first_run_onboarding_can_be_skipped_and_stays_closed(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            onboarding_completed: false,
            ..ShellOptions::default()
        },
    );
    assert!(onboarding_open(cx));
    click_on(cx, "onboarding-skip");
    assert!(!onboarding_open(cx));
    cx.run_until_parked();
    assert_eq!(
        writes(&harness),
        [("onboarding_completed_v2".to_string(), "true".to_string())]
    );
    // Later settings / start-up notifications do not reopen it.
    harness
        .settings
        .update(cx, |settings, cx| settings.set_facets_pinned(true, cx));
    assert!(!onboarding_open(cx));
}

#[gpui::test]
fn onboarding_walks_four_steps_and_finishes(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            onboarding_completed: false,
            ..ShellOptions::default()
        },
    );
    assert!(!shown(cx, "onboarding-back"), "no back on the first step");
    click_on(cx, "onboarding-next");
    assert!(shown(cx, "onboarding-back"));
    click_on(cx, "onboarding-back");
    assert!(!shown(cx, "onboarding-back"));
    for _ in 0..3 {
        click_on(cx, "onboarding-next");
    }
    assert!(!shown(cx, "onboarding-next") && shown(cx, "onboarding-finish"));
    click_on(cx, "onboarding-finish");
    assert!(!onboarding_open(cx));
    cx.run_until_parked();
    assert_eq!(
        writes(&harness),
        [("onboarding_completed_v2".to_string(), "true".to_string())]
    );
}

#[gpui::test]
fn a_completed_onboarding_stays_closed_and_reopens_from_settings(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell_with(cx, ShellOptions::default());
    assert!(!onboarding_open(cx));
    cx.update(|window, cx| {
        assert!(harness.view.update(cx, |shell, cx| shell.open_settings(
            "about-onboarding",
            window,
            cx
        )));
    });
    redraw(cx);
    redraw(cx);
    click_on(cx, "settings-show-onboarding");
    assert!(onboarding_open(cx));
    assert!(!shown(cx, "onboarding-back"), "re-opened at the first step");
    cx.simulate_keystrokes("escape");
    assert!(!onboarding_open(cx));
    cx.run_until_parked();
    assert!(writes(&harness).is_empty(), "already stored");
}

// ── External changes ────────────────────────────────────────────────

#[gpui::test]
fn activation_reloads_the_lists_only_after_an_external_change(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell_with(cx, ShellOptions::default());
    let loads = || harness.central_loads.load(Ordering::SeqCst);
    let before = loads();

    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.executor().advance_clock(DEBOUNCE);
    settle(cx, |_| true);
    assert_eq!(loads(), before, "marker unchanged");

    *harness.marker.value.lock().unwrap() = 5;
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.executor().advance_clock(DEBOUNCE);
    settle(cx, |cx| {
        harness.data_watch.read(cx).baseline().last() == Some(5)
    });
    settle(cx, |_| loads() == before + 1);
}
