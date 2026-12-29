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
    Arc, RwLock,
};
use support::shell::{mount_shell, Platforms};
use support::shell::{mount_shell_with, ShellOptions};
use support::ui::{click, press, redraw};

/// Guards process-global `i18n::CURRENT`: tests that keep English hold a read
/// lock in parallel while the language-switching test acquires the write lock
/// and restores English via [`RestoreLanguage`] even on panic.
static LANG_LOCK: RwLock<()> = RwLock::new(());

struct RestoreLanguage;

impl Drop for RestoreLanguage {
    fn drop(&mut self) {
        skillport_desktop::i18n::set_language(skillport_desktop::i18n::Language::En);
    }
}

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
                    count: if i % 4 == 0 { 0 } else { i },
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
    let _lang = LANG_LOCK.read().unwrap_or_else(|e| e.into_inner());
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
    let _lang = LANG_LOCK.read().unwrap_or_else(|e| e.into_inner());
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
    let _lang = LANG_LOCK.read().unwrap_or_else(|e| e.into_inner());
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
    wait(cx, "dashboard-readiness-65");
    wait(cx, "dashboard-activity-logs");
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
    let _lang = LANG_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let (h, cx) = mount_shell(cx, Platforms::default());
    tap(cx, "nav-dashboard");
    wait(cx, "dashboard-marketplace");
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
    wait(cx, "dashboard-central");
    tap(cx, "dashboard-central");
    assert_eq!(
        h.view.read_with(cx, |v, _| v.route().clone()),
        Route::Central
    );
    press(cx, "alt-left");
    wait(cx, "dashboard-platform-claude-code");
    tap(cx, "dashboard-platform-claude-code");
    assert_eq!(
        h.view.read_with(cx, |v, _| v.route().clone()),
        Route::Platform("claude-code".into())
    );
    press(cx, "alt-left");
    wait(cx, "dashboard-manage");
    tap(cx, "dashboard-manage");
    assert_eq!(
        h.view
            .read_with(cx, |v, cx| v.settings_page().read(cx).category()),
        Category::SkillsPlatforms
    );
    press(cx, "alt-left");
    wait(cx, "dashboard-migrate");
    tap(cx, "dashboard-migrate");
    assert_eq!(
        h.view
            .read_with(cx, |v, cx| v.settings_page().read(cx).category()),
        Category::ConnectionsIntegrations
    );
    assert!(cx.debug_bounds("sync-dialog").is_some());
}

#[gpui::test]
fn dashboard_scrolls_smoothly_without_rebuilding_cache_and_invalidates_on_updates(
    cx: &mut TestAppContext,
) {
    let lang_read = LANG_LOCK.read().unwrap_or_else(|e| e.into_inner());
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
    drop(lang_read);
    let _lang_write = LANG_LOCK.write().unwrap_or_else(|e| e.into_inner());
    let _restore = RestoreLanguage;
    cx.update(|_, cx| i18n::switch_language(Language::Zh, cx));
    redraw(cx);
    let after_lang = dashboard.read_with(cx, |p, _| p.cache_rebuilds());
    assert!(
        after_lang > after_target,
        "language switch must invalidate cache"
    );
    cx.update(|_, cx| i18n::switch_language(Language::En, cx));
}

#[gpui::test]
fn dashboard_work_queues_render_six_equal_height_stat_tiles_across_6_3_2_breakpoints(
    cx: &mut TestAppContext,
) {
    let _lang = LANG_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Dashboard,
            dashboard: Some(Arc::new(Sample::default())),
            ..Default::default()
        },
    );
    wait(cx, "dashboard-readiness-65");
    wait(cx, "dashboard-queue-central");
    wait(cx, "dashboard-queue-sources");

    let tile_ids = [
        "dashboard-queue-central",
        "dashboard-updates",
        "dashboard-review",
        "dashboard-uncategorized",
        "dashboard-unassigned",
        "dashboard-queue-sources",
    ];

    // 1) Wide default 1200x800 (~968 px content >= 960 px): 6 columns on 1 row, equal height.
    let panel = cx
        .debug_bounds("dashboard-work-queues")
        .expect("dashboard-work-queues bounds");
    let wide_bounds: Vec<_> = tile_ids
        .iter()
        .map(|id| {
            cx.debug_bounds(id)
                .unwrap_or_else(|| panic!("missing {id}"))
        })
        .collect();
    let row_y = wide_bounds[0].origin.y;
    let row_h = wide_bounds[0].size.height;
    for (id, b) in tile_ids.iter().zip(&wide_bounds) {
        assert!(
            (f32::from(b.origin.y) - f32::from(row_y)).abs() <= 1.0,
            "6-col wide: {id} should sit on row 1 (y={:?} vs {:?})",
            b.origin.y,
            row_y
        );
        assert!(
            (f32::from(b.size.height) - f32::from(row_h)).abs() <= 1.0,
            "6-col wide: {id} should have equal height ({:?} vs {:?})",
            b.size.height,
            row_h
        );
        assert!(
            f32::from(b.right()) <= f32::from(panel.right()) + 1.0,
            "6-col wide: {id} right edge {:?} overflows panel {:?}",
            b.right(),
            panel.right()
        );
    }

    // 2) Medium 1024x700 (~792 px content in 720..960 px): 3 columns across 2 rows.
    cx.simulate_resize(gpui::size(gpui::px(1024.), gpui::px(700.)));
    redraw(cx);
    let med_bounds: Vec<_> = tile_ids
        .iter()
        .map(|id| {
            cx.debug_bounds(id)
                .unwrap_or_else(|| panic!("missing {id}"))
        })
        .collect();
    assert_eq!(med_bounds[0].origin.y, med_bounds[1].origin.y);
    assert_eq!(med_bounds[1].origin.y, med_bounds[2].origin.y);
    assert!(med_bounds[3].origin.y > med_bounds[0].origin.y);
    assert_eq!(med_bounds[3].origin.y, med_bounds[4].origin.y);
    assert_eq!(med_bounds[4].origin.y, med_bounds[5].origin.y);

    // 3) Narrow 760x480 (~708 px content < 720 px): 2 columns across 3 rows.
    cx.simulate_resize(gpui::size(gpui::px(760.), gpui::px(480.)));
    wait(cx, "dashboard-compact-totals");
    let narrow_bounds: Vec<_> = tile_ids
        .iter()
        .map(|id| {
            cx.debug_bounds(id)
                .unwrap_or_else(|| panic!("missing {id}"))
        })
        .collect();
    assert_eq!(narrow_bounds[0].origin.y, narrow_bounds[1].origin.y);
    assert!(narrow_bounds[2].origin.y > narrow_bounds[0].origin.y);
    assert_eq!(narrow_bounds[2].origin.y, narrow_bounds[3].origin.y);
    assert!(narrow_bounds[4].origin.y > narrow_bounds[2].origin.y);
    assert_eq!(narrow_bounds[4].origin.y, narrow_bounds[5].origin.y);

    // Clicking Central skills or Sources navigates to Central.
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(800.)));
    redraw(cx);
    tap(cx, "dashboard-queue-central");
    assert_eq!(
        h.view.read_with(cx, |v, _| v.route().clone()),
        Route::Central
    );
    press(cx, "alt-left");
    wait(cx, "dashboard-queue-sources");
    tap(cx, "dashboard-queue-sources");
    assert_eq!(
        h.view.read_with(cx, |v, _| v.route().clone()),
        Route::Central
    );
}

#[gpui::test]
fn dashboard_readiness_platforms_asymmetry_circular_icons_and_activity_header(
    cx: &mut TestAppContext,
) {
    let _lang = LANG_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Dashboard,
            dashboard: Some(Arc::new(Sample::default())),
            ..Default::default()
        },
    );
    wait(cx, "dashboard-readiness-65");
    wait(cx, "dashboard-readiness-panel");
    wait(cx, "dashboard-platforms-panel");

    // 1) Unified top bar places all 3 actions on the same header row at 1200x800.
    let central_cta = cx
        .debug_bounds("dashboard-central")
        .expect("dashboard-central");
    let market_cta = cx
        .debug_bounds("dashboard-marketplace")
        .expect("dashboard-marketplace");
    let migrate_cta = cx
        .debug_bounds("dashboard-migrate")
        .expect("dashboard-migrate");
    assert!(
        (f32::from(central_cta.origin.y) - f32::from(market_cta.origin.y)).abs() <= 2.0
            && (f32::from(market_cta.origin.y) - f32::from(migrate_cta.origin.y)).abs() <= 2.0,
        "unified top bar should align all 3 actions on one row at wide width"
    );

    // 2) Readiness : Enabled platforms uses ~1.25 : 0.85 width ratio on wide viewports.
    let readiness = cx
        .debug_bounds("dashboard-readiness-panel")
        .expect("readiness panel");
    let platforms = cx
        .debug_bounds("dashboard-platforms-panel")
        .expect("platforms panel");
    assert!(
        (f32::from(readiness.origin.y) - f32::from(platforms.origin.y)).abs() <= 1.0,
        "Readiness and Platforms should sit side by side on wide viewport"
    );
    let ratio = f32::from(readiness.size.width) / f32::from(platforms.size.width);
    assert!(
        (1.35..=1.60).contains(&ratio),
        "expected ~1.25:0.85 (~1.47) ratio, got {ratio:.3} ({:?} vs {:?})",
        readiness.size.width,
        platforms.size.width
    );

    // Readiness score tile sits left of the 4 factor rails.
    let score_tile = cx
        .debug_bounds("dashboard-readiness-65")
        .expect("readiness score tile");
    let factors = cx
        .debug_bounds("dashboard-readiness-factors")
        .expect("readiness factors");
    assert!(
        score_tile.origin.x < factors.origin.x,
        "Readiness inset StatTile should sit left of the quality factor rails"
    );
    for (index, selector) in [
        "dashboard-readiness-factor-rail-0",
        "dashboard-readiness-factor-rail-1",
        "dashboard-readiness-factor-rail-2",
        "dashboard-readiness-factor-rail-3",
    ]
    .into_iter()
    .enumerate()
    {
        let rail = cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("readiness factor rail {index} should render"));
        assert!(
            f32::from(rail.size.height) >= 4.0 && f32::from(rail.size.width) >= 80.0,
            "readiness factor rail {index} must have visible non-zero height and width, got {:?}",
            rail.size
        );
    }

    // Circular PlatformIcon renders inside platform row.
    let icon = cx
        .debug_bounds("dashboard-platform-icon-claude-code")
        .expect("circular platform icon");
    assert!(
        f32::from(icon.size.width) >= 20.0
            && (f32::from(icon.size.width) - f32::from(icon.size.height)).abs() <= 1.0,
        "platform icon container should be circular, got {:?}",
        icon.size
    );

    // 3) Activity panel displays total ops and date range on the same row.
    if cx.debug_bounds("dashboard-retry-activity").is_some() {
        tap(cx, "dashboard-retry-activity");
    }
    wait(cx, "dashboard-activity-plot");
    let total = cx
        .debug_bounds("dashboard-activity-total")
        .expect("activity total");
    let range = cx
        .debug_bounds("dashboard-activity-range")
        .expect("activity date range");
    assert!(
        total.origin.x < range.origin.x,
        "activity total should sit left of date range"
    );
    assert!(
        (f32::from(total.bottom()) - f32::from(range.bottom())).abs() <= 12.0,
        "activity total and date range should share the same summary row"
    );

    // 4) Narrow viewport (760x480) stacks Readiness above Enabled platforms.
    cx.simulate_resize(gpui::size(gpui::px(760.), gpui::px(480.)));
    wait(cx, "dashboard-compact-totals");
    let narrow_readiness = cx
        .debug_bounds("dashboard-readiness-panel")
        .expect("narrow readiness panel");
    let narrow_platforms = cx
        .debug_bounds("dashboard-platforms-panel")
        .expect("narrow platforms panel");
    assert!(
        narrow_readiness.origin.y < narrow_platforms.origin.y,
        "narrow viewport should stack Readiness above Enabled platforms"
    );
    assert!(
        (f32::from(narrow_readiness.origin.x) - f32::from(narrow_platforms.origin.x)).abs() <= 1.0,
        "stacked panels should align horizontally"
    );
    let scroll_bounds = cx
        .debug_bounds("dashboard-scroll")
        .expect("narrow dashboard-scroll");
    for id in [
        "dashboard-central",
        "dashboard-marketplace",
        "dashboard-migrate",
    ] {
        let b = cx
            .debug_bounds(id)
            .unwrap_or_else(|| panic!("missing {id}"));
        assert!(
            f32::from(b.right()) <= f32::from(scroll_bounds.right()) + 1.0,
            "narrow viewport: {id} right {:?} must not overflow scroll viewport {:?}",
            b.right(),
            scroll_bounds.right()
        );
    }
}
