mod support;

use gpui::{TestAppContext, VisualTestContext};
use skillport_core::db::{
    CentralTopTag, DailyOperationCount, OperationLogFilter, OperationLogPage,
};
use skillport_desktop::models::{core_future::CoreFuture, dashboard::DashboardSource};
use skillport_desktop::shell::route::Route;
use skillport_desktop::views::dashboard::{Census, Overview};
use skillport_desktop::views::settings::Category;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use support::shell::{mount_shell, Platforms};
use support::shell::{mount_shell_with, ShellOptions};
use support::ui::{click, press, redraw};

#[derive(Default)]
struct Sample(AtomicBool, std::sync::atomic::AtomicU32);

impl DashboardSource for Sample {
    fn summary(&self, _: String) -> CoreFuture<Overview> {
        let score = self.1.load(Ordering::SeqCst) + 65;
        Box::pin(async move {
            Ok(Overview::from(
                &skillport_core::services::dashboard::DashboardCentralSummary {
                    central_skill_count: 3,
                    updates_available: 0,
                    ai_review_count: 0,
                    uncategorized_count: 1,
                    unassigned_source_count: 0,
                    readiness: skillport_core::services::dashboard::DashboardReadiness {
                        score,
                        ..Default::default()
                    },
                    source_repositories: vec![],
                },
            ))
        })
    }

    fn tags(&self, _: String, _: u32) -> CoreFuture<Vec<CentralTopTag>> {
        Box::pin(async {
            Ok(vec![CentralTopTag {
                id: "docs".into(),
                name: "Docs".into(),
                count: 1,
            }])
        })
    }

    fn daily(&self, days: u32) -> CoreFuture<Vec<DailyOperationCount>> {
        let retried = self.0.swap(true, Ordering::SeqCst);
        Box::pin(async move {
            if !retried {
                return Err(skillport_core::ipc_error::IpcError::new(
                    "input.invalid",
                    "failed",
                    true,
                ));
            }
            Ok((1..=days)
                .map(|i| DailyOperationCount {
                    date: format!("2026-07-{i:02}"),
                    count: i,
                })
                .collect())
        })
    }

    fn logs(&self, _: OperationLogFilter) -> CoreFuture<OperationLogPage> {
        Box::pin(async {
            Ok(OperationLogPage{entries: vec![serde_json::from_value(serde_json::json!({
            "id":"scan","createdAt":"2026-08-08T00:00:00Z","level":"info","targetKind":"local","targetId":"local",
            "category":"scan","action":"skills.scan","status":"succeeded","summary":"Scanned 3 skills"
        })).unwrap()],total:1,limit:5,offset:0})
        })
    }

    fn census(&self) -> CoreFuture<Census> {
        Box::pin(async { Ok(Census::new([], [])) })
    }
}

fn wait(cx: &mut VisualTestContext, id: &'static str) {
    for _ in 0..100 {
        cx.update(|window, cx| window.simulate_next_frame(cx));
        redraw(cx);
        if cx.debug_bounds(id).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
    panic!("missing {id}");
}

#[gpui::test]
fn dashboard_reloads_after_a_rescan_and_after_live_update_progress_finishes(
    cx: &mut TestAppContext,
) {
    use skillport_core::{
        events::CoreEvent, services::central_updates::CentralSkillUpdateProgressPayload,
    };
    let sample = Arc::new(Sample::default());
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            dashboard: Some(sample.clone()),
            ..Default::default()
        },
    );
    tap(cx, "nav-dashboard");
    wait(cx, "dashboard-readiness-65");
    sample.1.store(10, Ordering::SeqCst);
    h.platforms.update(cx, |m, cx| m.rescan(cx));
    wait(cx, "dashboard-readiness-75");
    let progress = |status: &str, completed| {
        CoreEvent::SkillUpdateProgress(CentralSkillUpdateProgressPayload {
            job_id: "job".into(),
            phase: "checking".into(),
            status: status.into(),
            total: 3,
            completed,
            succeeded: completed,
            failed: 0,
            skipped: 0,
            skill_id: None,
            skill_name: None,
            error: None,
        })
    };
    h.central
        .update(cx, |m, cx| m.on_progress(&progress("started", 1), cx));
    wait(cx, "dashboard-job-1-3");
    sample.1.store(20, Ordering::SeqCst);
    h.central
        .update(cx, |m, cx| m.on_progress(&progress("completed", 3), cx));
    wait(cx, "dashboard-readiness-85");
    assert!(cx.debug_bounds("dashboard-job-1-3").is_none());
    wait(cx, "dashboard-log-scan");
    wait(cx, "dashboard-census");
    h.target.update(cx, |m, cx| m.switch("wsl-ubuntu", cx));
    support::shell::settle(cx, |cx| {
        h.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    redraw(cx);
    assert!(cx.debug_bounds("dashboard-census").is_none());
    wait(cx, "dashboard-log-scan");
}

#[gpui::test]
fn dashboard_keeps_the_summary_and_queues_readable_after_a_resize(cx: &mut TestAppContext) {
    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Dashboard,
            dashboard: Some(Arc::new(Sample::default())),
            ..Default::default()
        },
    );
    wait(cx, "dashboard-updates");
    let queue_y = |cx: &mut VisualTestContext, id| cx.debug_bounds(id).unwrap().origin.y;
    assert_eq!(
        queue_y(cx, "dashboard-updates"),
        queue_y(cx, "dashboard-uncategorized")
    );
    cx.simulate_resize(gpui::size(gpui::px(760.), gpui::px(480.)));
    wait(cx, "dashboard-compact-totals");
    assert!(queue_y(cx, "dashboard-updates") < queue_y(cx, "dashboard-uncategorized"));
}

#[gpui::test]
fn dashboard_retries_only_activity_and_opens_filtered_results_then_all_logs(
    cx: &mut TestAppContext,
) {
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            dashboard: Some(Arc::new(Sample::default())),
            ..Default::default()
        },
    );
    tap(cx, "nav-dashboard");
    wait(cx, "dashboard-retry-activity");
    wait(cx, "dashboard-tag-docs");
    wait(cx, "dashboard-readiness-65");
    tap(cx, "dashboard-retry-activity");
    wait(cx, "dashboard-activity-plot");
    tap(cx, "dashboard-updates");
    wait(cx, "central-no-match");
    press(cx, "alt-left");
    wait(cx, "dashboard-uncategorized");
    tap(cx, "dashboard-uncategorized");
    wait(cx, "skill-card-alpha-skill");
    press(cx, "alt-left");
    tap(cx, "dashboard-activity-logs");
    assert_eq!(
        h.view.read_with(cx, |v, _| v.route().clone()),
        Route::OperationLogs
    );
}

fn tap(cx: &mut VisualTestContext, id: &'static str) {
    redraw(cx);
    let p = cx
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .center();
    click(cx, p.x, p.y);
    redraw(cx);
}

#[gpui::test]
fn dashboard_header_opens_marketplace_library_platforms_and_sync_review(cx: &mut TestAppContext) {
    let (h, cx) = mount_shell(cx, Platforms::default());
    tap(cx, "nav-dashboard");
    tap(cx, "dashboard-marketplace");
    assert_eq!(
        h.view.read_with(cx, |v, _| v.route().clone()),
        Route::Marketplace
    );
    press(cx, "alt-left");
    assert_eq!(
        h.view.read_with(cx, |v, _| v.route().clone()),
        Route::Dashboard
    );
    tap(cx, "dashboard-central");
    assert_eq!(
        h.view.read_with(cx, |v, _| v.route().clone()),
        Route::Central
    );
    press(cx, "alt-left");
    tap(cx, "dashboard-platform-claude-code");
    assert_eq!(
        h.view.read_with(cx, |v, _| v.route().clone()),
        Route::Platform("claude-code".into())
    );
    press(cx, "alt-left");
    tap(cx, "dashboard-manage");
    assert_eq!(
        h.view
            .read_with(cx, |v, cx| v.settings_page().read(cx).category()),
        Category::Platforms
    );
    press(cx, "alt-left");
    tap(cx, "dashboard-migrate");
    assert_eq!(
        h.view
            .read_with(cx, |v, cx| v.settings_page().read(cx).category()),
        Category::Connections
    );
    assert!(cx.debug_bounds("sync-dialog").is_some());
}

#[gpui::test]
fn dashboard_scrolls_smoothly_without_rebuilding_cache_and_invalidates_on_updates(
    cx: &mut TestAppContext,
) {
    use skillport_core::{
        events::CoreEvent, services::central_updates::CentralSkillUpdateProgressPayload,
    };
    use skillport_desktop::i18n::{self, Language};
    use std::time::Duration;

    let sample = Arc::new(Sample::default());
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Dashboard,
            dashboard: Some(sample.clone()),
            ..Default::default()
        },
    );
    wait(cx, "dashboard-readiness-65");
    wait(cx, "dashboard-log-scan");
    wait(cx, "dashboard-census");
    if cx.debug_bounds("dashboard-retry-activity").is_some() {
        tap(cx, "dashboard-retry-activity");
    }
    wait(cx, "dashboard-activity-plot");
    // Shrink height so the dashboard content overflows vertically.
    cx.simulate_resize(gpui::size(gpui::px(900.), gpui::px(420.)));
    redraw(cx);

    let dashboard = h.view.read_with(cx, |v, _| v.dashboard_page().clone());
    let viewport = cx
        .debug_bounds("dashboard-scroll")
        .expect("dashboard-scroll bounds");
    assert!(
        cx.debug_bounds("dashboard-scroll-scrollbar").is_some(),
        "dashboard scrollbar overlay should mount"
    );
    assert!(
        dashboard.read_with(cx, |p, _| p.scroll_controller().thumb_bounds().is_some()),
        "dashboard scrollbar thumb should render when content overflows"
    );

    let baseline_rebuilds = dashboard.read_with(cx, |p, _| p.cache_rebuilds());
    assert!(
        baseline_rebuilds >= 1,
        "cache should build before scrolling"
    );

    // Discrete wheel down on Dashboard.
    cx.simulate_event(gpui::ScrollEvent {
        position: viewport.center(),
        delta: gpui::ScrollDelta::Lines(gpui::point(0., -3.)),
        ..Default::default()
    });
    assert!(dashboard.read_with(cx, |p, _| p.scroll_controller().is_scrolling()));

    cx.executor().advance_clock(Duration::from_millis(16));
    redraw(cx);
    let mid_y: f32 =
        dashboard.read_with(cx, |p, _| p.scroll_controller().handle().offset().y.into());
    assert!(
        mid_y < 0.0 && mid_y > -120.0,
        "expected smooth step, got {mid_y}"
    );

    let mut frames = 1;
    while dashboard.read_with(cx, |p, _| p.scroll_controller().is_scrolling()) {
        cx.executor().advance_clock(Duration::from_millis(16));
        let scheduled = cx.update(|w, cx| w.simulate_next_frame(cx));
        assert!(scheduled > 0);
        redraw(cx);
        frames += 1;
        assert!(frames < 60, "dashboard scroll did not settle");
    }
    assert!(frames >= 2);
    assert_eq!(
        dashboard.read_with(cx, |p, _| p.cache_rebuilds()),
        baseline_rebuilds,
        "scroll frames must not rebuild DashboardRenderCache"
    );
    assert_eq!(
        cx.update(|w, cx| w.simulate_next_frame(cx)),
        0,
        "settled dashboard scroll must schedule zero idle frames"
    );

    // 1) Rescan invalidates cache.
    sample.1.store(10, Ordering::SeqCst);
    h.platforms.update(cx, |m, cx| m.rescan(cx));
    wait(cx, "dashboard-readiness-75");
    let after_rescan = dashboard.read_with(cx, |p, _| p.cache_rebuilds());
    assert!(
        after_rescan > baseline_rebuilds,
        "rescan must invalidate cache"
    );

    // 2) Summary refresh (Central update completion) invalidates cache.
    sample.1.store(20, Ordering::SeqCst);
    let done = CoreEvent::SkillUpdateProgress(CentralSkillUpdateProgressPayload {
        job_id: "job".into(),
        phase: "checking".into(),
        status: "completed".into(),
        total: 1,
        completed: 1,
        succeeded: 1,
        failed: 0,
        skipped: 0,
        skill_id: None,
        skill_name: None,
        error: None,
    });
    h.central.update(cx, |m, cx| m.on_progress(&done, cx));
    wait(cx, "dashboard-readiness-85");
    let after_summary = dashboard.read_with(cx, |p, _| p.cache_rebuilds());
    assert!(
        after_summary > after_rescan,
        "summary refresh must invalidate cache"
    );

    // 3) Target switch invalidates cache.
    h.target.update(cx, |m, cx| m.switch("wsl-ubuntu", cx));
    support::shell::settle(cx, |cx| {
        h.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    redraw(cx);
    let after_target = dashboard.read_with(cx, |p, _| p.cache_rebuilds());
    assert!(
        after_target > after_summary,
        "target switch must invalidate cache"
    );

    // 4) Language switch invalidates cache.
    cx.update(|_, cx| i18n::switch_language(Language::Zh, cx));
    redraw(cx);
    let after_lang = dashboard.read_with(cx, |p, _| p.cache_rebuilds());
    assert!(
        after_lang > after_target,
        "language switch must invalidate cache"
    );
    cx.update(|_, cx| i18n::switch_language(Language::En, cx));
}
