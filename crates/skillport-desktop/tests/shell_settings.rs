//! The Settings page in the shell (W2-17): the category rail, persisted
//! whole-row expanders, search that jumps into an expander and highlights,
//! and appearance choices that apply at once.

mod support;

use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use std::time::Duration;

use gpui::{px, TestAppContext, VisualTestContext};
use skillport_core::ipc_error::IpcError;
use skillport_desktop::i18n::Language;
use skillport_desktop::models::appearance::ThemePreference;
use skillport_desktop::models::platforms::PlatformSource;
use skillport_desktop::models::settings_data::SettingsDataSource;
use skillport_desktop::platform::material::{Backdrop, BackdropPreference, HostOs};
use skillport_desktop::platform::SystemSettings;
use skillport_desktop::shell::route::Route;
use skillport_desktop::shell::settings::HIGHLIGHT;
use skillport_desktop::theme::tokens::{size as token_size, Mode};
use skillport_desktop::theme::Appearance;
use skillport_desktop::views::settings::Category;
use support::shell::{mount_shell, mount_shell_with, Harness, Platforms, ShellOptions};
use support::ui::{bounds, click, press, redraw};

const COLLAPSED: &str = "settings_sections_collapsed_v2";
const TAB_GENERAL: &str = "settings-tabs-0";
const TAB_SKILLS: &str = "settings-tabs-1";
const TAB_CONNECTIONS: &str = "settings-tabs-2";

#[gpui::test]
fn update_hint_jumps_to_the_release_and_recheck_removes_stale_metadata(cx: &mut TestAppContext) {
    use skillport_desktop::updater::{Delivery, Release, UpdateError};
    let release = Release {
        version: "2.10.0".into(),
        notes: Some("Bug fixes".into()),
        pub_date: Some("2026-12-01T10:00:00Z".into()),
        delivery: Delivery::DownloadPage,
    };
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            updates: vec![Ok(Some(release)), Err(UpdateError::Network), Ok(None)],
            ..Default::default()
        },
    );
    cx.update(|window, cx| window.simulate_next_frame(cx));
    wait(cx, "title-update");
    click_on(cx, "title-update");
    assert_eq!(category(&harness, cx), Category::GeneralAppearance);
    assert_eq!(highlighted(&harness, cx), Some("about-updates"));
    assert!(shown(cx, "settings-update-notes"));
    // The release date belongs on the same line as the version on a wide page.
    assert!(bounds(cx, "update-offer").size.height < px(30.));
    assert!(shown(cx, "settings-open-releases"));
    assert!(!shown(cx, "settings-install-update"));
    click_on(cx, "settings-open-releases");
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://github.com/bahayonghang/skillsport/releases")
    );
    click_on(cx, "settings-check-update");
    wait(cx, "settings-update-error");
    assert!(!shown(cx, "title-update"));
    assert!(!shown(cx, "settings-update-notes"));
    click_on(cx, "settings-check-update");
    wait(cx, "settings-update-current");
    assert!(!shown(cx, "settings-update-error"));
}

#[gpui::test]
fn windows_update_action_displays_a_signature_failure_and_keeps_settings_open(
    cx: &mut TestAppContext,
) {
    use skillport_desktop::updater::{Delivery, Release};
    let release = Release {
        version: "2.10.0".into(),
        notes: None,
        pub_date: None,
        delivery: Delivery::Windows(
            serde_json::from_str(r#"{"url":"mock","signature":"mock"}"#).unwrap(),
        ),
    };
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            updates: vec![Ok(Some(release))],
            ..Default::default()
        },
    );
    cx.update(|window, cx| window.simulate_next_frame(cx));
    wait(cx, "title-update");
    click_on(cx, "title-update");
    click_on(cx, "settings-install-update");
    wait(cx, "settings-update-error");
    assert!(!shown(cx, "settings-install-update"));
    assert_eq!(category(&harness, cx), Category::GeneralAppearance);
    assert!(cx.opened_url().is_none());
}

fn wait(cx: &mut VisualTestContext, selector: &'static str) {
    for _ in 0..400 {
        if shown(cx, selector) {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("missing {selector}");
}

fn open(harness: &Harness, cx: &mut VisualTestContext) {
    harness
        .view
        .update(cx, |shell, cx| shell.navigate(Route::Settings, cx));
    redraw(cx);
}

fn shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    redraw(cx);
    cx.debug_bounds(selector).is_some()
}

fn click_on(cx: &mut VisualTestContext, selector: &'static str) {
    let center = bounds(cx, selector).center();
    click(cx, center.x, center.y);
}

/// Click just inside the left edge (the first segment of a `Segmented`).
fn click_start(cx: &mut VisualTestContext, selector: &'static str) {
    let area = bounds(cx, selector);
    click(cx, area.origin.x + px(12.), area.center().y);
}

fn category(harness: &Harness, cx: &mut VisualTestContext) -> Category {
    cx.update(|_, cx| harness.view.read(cx).settings_page().read(cx).category())
}

fn highlighted(harness: &Harness, cx: &mut VisualTestContext) -> Option<&'static str> {
    cx.update(|_, cx| harness.view.read(cx).settings_page().read(cx).highlighted())
}

fn writes(harness: &Harness, key: &str) -> Vec<String> {
    harness
        .store
        .take()
        .into_iter()
        .filter(|(k, _)| k == key)
        .map(|(_, value)| value)
        .collect()
}

fn appearance(cx: &mut VisualTestContext) -> Appearance {
    cx.update(|_, cx| *cx.global::<Appearance>())
}

// ── Layout and navigation ───────────────────────────────────────────

#[gpui::test]
fn skill_sources_exposes_the_update_policy_and_scan_folders(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open(&harness, cx);
    click_on(cx, TAB_SKILLS);
    assert!(shown(cx, "setting-scan-directories"));
    assert!(shown(cx, "setting-central-update-check-mode"));
}

#[gpui::test]
fn top_tabs_switch_categories_without_nested_rail_or_duplicate_accent_bar(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open(&harness, cx);
    assert_eq!(category(&harness, cx), Category::GeneralAppearance);

    // No nested secondary left rail or duplicate 3 px accent indicator inside Settings.
    assert!(!shown(cx, "settings-rail"));
    assert!(!shown(cx, "settings-nav-general"));
    assert!(!shown(cx, "settings-nav-general-indicator"));
    assert!(!shown(cx, "settings-nav-appearance-indicator"));
    // The global main sidebar retains the sole 3 px left accent bar.
    assert_eq!(
        bounds(cx, "nav-settings-indicator").size.width,
        token_size::SELECTION_BAR
    );

    // Top 56 px header with right-aligned 260-320 px inline search + min 44 px tabs bar.
    let header = bounds(cx, "settings-header");
    let title = bounds(cx, "page-header-title");
    let search = bounds(cx, "settings-search");
    let tabs_bar = bounds(cx, "settings-tabs-bar");
    assert!(header.size.height >= px(56.), "header={header:?}");
    assert!(
        search.origin.x >= title.right(),
        "inline search sits right of Settings title: title={title:?}, search={search:?}"
    );
    assert!(
        (search.center().y - title.center().y).abs() <= px(8.),
        "single-row header aligns title and search: title={title:?}, search={search:?}"
    );
    assert!(
        search.size.width >= px(260.) && search.size.width <= px(320.),
        "inline search width must be 260-320 px, got {:?}",
        search.size.width
    );
    assert!(tabs_bar.size.height >= px(44.), "tabs_bar={tabs_bar:?}");
    assert!(
        tabs_bar.origin.y >= header.bottom() - px(1.),
        "tabs bar sits below header: header={header:?}, tabs_bar={tabs_bar:?}"
    );

    assert!(shown(cx, "setting-theme"));
    assert!(shown(cx, "setting-about"));
    assert!(!shown(cx, "setting-custom-platforms"));
    assert!(bounds(cx, "setting-theme").size.height >= px(64.));

    click_on(cx, TAB_SKILLS);
    assert_eq!(category(&harness, cx), Category::SkillsPlatforms);
    assert!(shown(cx, "setting-scan-directories"));
    assert!(shown(cx, "setting-custom-platforms"));
    assert!(!shown(cx, "setting-theme"));

    click_on(cx, TAB_CONNECTIONS);
    assert_eq!(category(&harness, cx), Category::ConnectionsIntegrations);
    assert!(shown(cx, "setting-remote-targets"));
    assert!(!shown(cx, "setting-theme"));

    click_on(cx, TAB_GENERAL);
    assert_eq!(category(&harness, cx), Category::GeneralAppearance);
    assert!(shown(cx, "setting-theme") && shown(cx, "setting-about"));
    assert!(!shown(cx, "setting-remote-targets"));
}

#[gpui::test]
fn an_expander_header_toggles_its_rows_and_persists(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open(&harness, cx);
    assert!(shown(cx, "setting-backdrop"), "expanders start open");

    click_on(cx, "setting-appearance-material-toggle");
    assert!(!shown(cx, "setting-backdrop"));
    cx.run_until_parked();
    let saved = writes(&harness, COLLAPSED);
    assert_eq!(saved.len(), 1);
    assert!(saved[0].contains("appearance-material"), "{saved:?}");

    // Leaving to another tab and coming back keeps it closed.
    click_on(cx, TAB_CONNECTIONS);
    click_on(cx, TAB_GENERAL);
    assert!(!shown(cx, "setting-backdrop"));

    click_on(cx, "setting-appearance-material-toggle");
    assert!(shown(cx, "setting-backdrop"));
    cx.run_until_parked();
    let saved = writes(&harness, COLLAPSED);
    assert_eq!(saved.len(), 1);
    assert!(!saved[0].contains("appearance-material"), "{saved:?}");
}

#[gpui::test]
fn legacy_collapsed_section_keys_remain_compatible(cx: &mut TestAppContext) {
    use std::collections::HashMap;
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            stored_settings: HashMap::from([(
                COLLAPSED.into(),
                r#"{"appearance-material":true,"legacy-obsolete-section":true}"#.into(),
            )]),
            ..ShellOptions::default()
        },
    );
    open(&harness, cx);
    assert!(!shown(cx, "settings-error"));
    assert!(!shown(cx, "setting-backdrop"));
    click_on(cx, "setting-appearance-material-toggle");
    assert!(shown(cx, "setting-backdrop"));
    cx.run_until_parked();
    assert!(!shown(cx, "settings-error"));
}

fn install_settings(harness: &Harness) {
    let core = harness.settings_core.clone();
    skillport_core::runtime::spawn(async move {
        let db = skillport_core::test_support::mem_pool_single_conn().await;
        core.install(skillport_core::test_support::app_state(db));
    })
    .detach();
}

#[gpui::test]
fn connections_list_and_edit_forms_share_the_shell_target(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    install_settings(&harness);
    open(&harness, cx);
    click_on(cx, TAB_CONNECTIONS);
    assert!(shown(cx, "setting-target-wsl-ubuntu"));
    click_on(cx, "add-ssh");
    assert!(shown(cx, "target-ssh-form"));
    press(cx, "escape");
    click_on(cx, "add-wsl");
    assert!(shown(cx, "target-wsl-form"));
    press(cx, "escape");
    click_on(cx, "use-wsl-ubuntu");
    support::shell::settle(cx, |cx| {
        harness.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    assert!(shown(cx, "setting-target-wsl-ubuntu"));
}

#[gpui::test]
fn a_remote_sync_opens_a_dismissible_review_before_any_preview(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    install_settings(&harness);
    let opened = cx.update(|window, cx| {
        harness.view.update(cx, |shell, cx| {
            shell.open_settings("target-sync", window, cx)
        })
    });
    assert!(opened);
    redraw(cx);
    click_on(cx, "sync-wsl-ubuntu");
    assert!(shown(cx, "sync-dialog"));
    press(cx, "escape");
    assert!(!shown(cx, "sync-dialog"));
    assert!(shown(cx, "setting-target-sync"));
}

#[gpui::test]
fn platform_search_filters_inside_universal_and_excludes_central(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open(&harness, cx);
    click_on(cx, TAB_SKILLS);
    assert!(shown(cx, "setting-custom-platforms"));
    assert!(shown(cx, "setting-visibility-universal"));
    assert!(shown(cx, "visibility-cursor"));
    assert!(!shown(cx, "visibility-central"));
    // An auto-sized trailing control used to collapse this field to its icon.
    assert!(bounds(cx, "settings-platform-search").size.width >= px(200.));
    click_on(cx, "settings-platform-search");
    cx.simulate_input(" CoDeX ");
    assert!(shown(cx, "visibility-codex"));
    assert!(!shown(cx, "visibility-cursor"));
    assert!(!shown(cx, "visibility-kiro"));
}

#[gpui::test]
fn live_search_can_open_a_secret_editor_without_exposing_a_saved_value(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    install_settings(&harness);
    open(&harness, cx);
    click_on(cx, "settings-search");
    cx.simulate_input("ai_api_key");
    click_on(cx, "settings-result-ai-key");
    assert_eq!(category(&harness, cx), Category::ConnectionsIntegrations);
    for _ in 0..500 {
        if shown(cx, "setting-ai-key") {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
        cx.run_until_parked();
    }
    click_on(cx, "edit-ai-key");
    assert!(shown(cx, "secret-entry"));
    let area = bounds(cx, "secret-entry");
    click(cx, area.center().x, area.bottom() - px(10.));
    press(cx, "enter");
    assert!(shown(cx, "secret-required"));
    cx.simulate_input("in-memory-test-value");
    press(cx, "enter");
    assert!(!shown(cx, "secret-entry"));
    for _ in 0..500 {
        click_on(cx, "edit-ai-key");
        if shown(cx, "secret-entry") {
            break;
        }
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(shown(cx, "secret-entry"));
    let area = bounds(cx, "secret-entry");
    click(cx, area.center().x, area.bottom() - px(10.));
    press(cx, "enter");
    assert!(shown(cx, "secret-required"), "a saved key is never echoed");
    press(cx, "escape");
    assert!(!shown(cx, "secret-entry"));
}

// ── Search ──────────────────────────────────────────────────────────

#[gpui::test]
fn search_jumps_into_a_collapsed_expander_and_highlights_the_row(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open(&harness, cx);
    click_on(cx, "setting-appearance-material-toggle");
    click_on(cx, TAB_CONNECTIONS);
    cx.run_until_parked();
    harness.store.take();

    click_on(cx, "settings-search");
    cx.simulate_input("mica alt");
    assert!(shown(cx, "settings-result-backdrop"));
    assert!(
        !shown(cx, "setting-remote-targets"),
        "results replace the category"
    );

    press(cx, "enter");
    assert_eq!(category(&harness, cx), Category::GeneralAppearance);
    assert_eq!(highlighted(&harness, cx), Some("backdrop"));
    assert!(!shown(cx, "settings-result-backdrop"), "the query clears");
    assert!(shown(cx, "setting-backdrop"), "the owning expander opened");
    cx.run_until_parked();
    let saved = writes(&harness, COLLAPSED);
    assert!(
        saved
            .last()
            .is_some_and(|v| !v.contains("appearance-material")),
        "{saved:?}"
    );
    let row = bounds(cx, "setting-backdrop");
    let detail = bounds(cx, "settings-detail");
    assert!(detail.contains(&row.center()), "{row:?} in {detail:?}");

    cx.executor()
        .advance_clock(HIGHLIGHT + Duration::from_millis(50));
    cx.run_until_parked();
    assert_eq!(highlighted(&harness, cx), None, "the highlight fades");
}

#[gpui::test]
fn keyboard_shortcuts_focus_inline_search_and_escape_restores_focus(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open(&harness, cx);

    // Focus tab 1 (Skills & Platforms) via click + arrow so focus lives on the tab list.
    click_on(cx, TAB_SKILLS);
    assert_eq!(category(&harness, cx), Category::SkillsPlatforms);
    // Click tab 0 then press right to focus TAB_SKILLS cleanly.
    click_on(cx, TAB_GENERAL);
    press(cx, "right");
    assert_eq!(category(&harness, cx), Category::SkillsPlatforms);

    // Ctrl+F focuses inline search; Esc clears query and restores focus to TAB_SKILLS.
    press(cx, "ctrl-f");
    cx.simulate_input("theme");
    redraw(cx);
    assert!(shown(cx, "settings-result-theme"));
    press(cx, "escape");
    redraw(cx);
    assert!(!shown(cx, "settings-result-theme"));
    assert_eq!(
        cx.update(|_, cx| harness
            .view
            .read(cx)
            .settings_page()
            .read(cx)
            .query()
            .to_string()),
        ""
    );
    // Focus was restored to the tab list, so Right arrow moves TAB_SKILLS -> TAB_CONNECTIONS.
    press(cx, "right");
    assert_eq!(category(&harness, cx), Category::ConnectionsIntegrations);

    // `/` outside text fields focuses inline search without inserting `/`; arrow + Enter jumps.
    press(cx, "/");
    redraw(cx);
    assert_eq!(
        cx.update(|_, cx| harness
            .view
            .read(cx)
            .settings_page()
            .read(cx)
            .query()
            .to_string()),
        ""
    );
    cx.simulate_input("github");
    redraw(cx);
    assert!(shown(cx, "settings-result-github-pat"));
    assert!(shown(cx, "settings-result-about-repository"));
    press(cx, "down");
    press(cx, "up");
    press(cx, "escape");
    redraw(cx);
    assert_eq!(
        cx.update(|_, cx| harness
            .view
            .read(cx)
            .settings_page()
            .read(cx)
            .query()
            .to_string()),
        ""
    );

    // `/` inside another text input (platform filter) keeps focus in that field instead of
    // hijacking focus to the header search.
    click_on(cx, TAB_SKILLS);
    click_on(cx, "settings-platform-search");
    press(cx, "/");
    cx.simulate_input("zzz-no-match");
    redraw(cx);
    assert_eq!(
        cx.update(|_, cx| harness
            .view
            .read(cx)
            .settings_page()
            .read(cx)
            .query()
            .to_string()),
        ""
    );
    assert!(shown(cx, "setting-visibility-none"));
}

#[gpui::test]
fn highlight_timer_waits_for_async_mount_and_handles_rapid_jumps_and_target_switch(
    cx: &mut TestAppContext,
) {
    let (gate_tx, gate_rx) = async_channel::bounded::<()>(1);
    let source = Arc::new(GatedSettingsSource {
        gate: gate_rx,
        sources_fail_first: false,
        sources_calls: AtomicUsize::new(0),
    });
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            settings_source: Some(source),
            ..ShellOptions::default()
        },
    );
    open(&harness, cx);

    // 1. Delayed async load: jump to `ai-key` while IntegrationsModel is blocked in Load::Loading.
    click_on(cx, "settings-search");
    cx.simulate_input("ai_api_key");
    click_on(cx, "settings-result-ai-key");
    assert_eq!(category(&harness, cx), Category::ConnectionsIntegrations);
    assert!(!shown(cx, "setting-ai-key"), "still loading asynchronously");
    assert_eq!(highlighted(&harness, cx), Some("ai-key"));

    // Even if more than HIGHLIGHT (1.8 s) passes while loading, highlight must NOT burn down.
    cx.executor()
        .advance_clock(HIGHLIGHT + Duration::from_millis(600));
    cx.run_until_parked();
    assert_eq!(
        highlighted(&harness, cx),
        Some("ai-key"),
        "highlight timer must not start until target mounts"
    );

    // Release async load so `setting-ai-key` mounts and paints; timer starts NOW.
    gate_tx.send_blocking(()).unwrap();
    wait(cx, "setting-ai-key");
    redraw(cx);
    cx.executor().advance_clock(Duration::from_millis(1000));
    cx.run_until_parked();
    assert_eq!(
        highlighted(&harness, cx),
        Some("ai-key"),
        "full 1.8 s highlight remains active 1.0 s after mount"
    );
    cx.executor().advance_clock(Duration::from_millis(900));
    cx.run_until_parked();
    assert_eq!(
        highlighted(&harness, cx),
        None,
        "highlight clears 1.8 s after mount"
    );

    // 2. Rapid consecutive jumps: jump A then immediately jump B; A's timer must not clear B.
    let page = cx.update(|_, cx| harness.view.read(cx).settings_page().clone());
    cx.update(|window, cx| {
        page.update(cx, |p, cx| {
            assert!(p.reveal("theme", window, cx));
        });
    });
    redraw(cx);
    redraw(cx);
    assert_eq!(highlighted(&harness, cx), Some("theme"));
    cx.executor().advance_clock(Duration::from_millis(1000));
    cx.run_until_parked();

    cx.update(|window, cx| {
        page.update(cx, |p, cx| {
            assert!(p.reveal("about-updates", window, cx));
        });
    });
    redraw(cx);
    redraw(cx);
    assert_eq!(highlighted(&harness, cx), Some("about-updates"));

    // Past jump A's 1.8 s deadline (1000 + 900 = 1900 ms), jump B is only 900 ms in.
    cx.executor().advance_clock(Duration::from_millis(900));
    cx.run_until_parked();
    assert_eq!(
        highlighted(&harness, cx),
        Some("about-updates"),
        "stale jump A timer must not clear jump B"
    );
    cx.executor().advance_clock(Duration::from_millis(1000));
    cx.run_until_parked();
    assert_eq!(highlighted(&harness, cx), None);

    // 3. Target switch & tab switch: switching active target reloads target-scoped sources
    // without panicking, and switching tabs clears any active jump highlight.
    cx.update(|window, cx| {
        page.update(cx, |p, cx| {
            assert!(p.reveal("scan-add", window, cx));
        });
    });
    redraw(cx);
    harness
        .target
        .update(cx, |m, cx| m.switch("wsl-ubuntu", cx));
    support::shell::settle(cx, |cx| {
        harness.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    wait(cx, "setting-scan-add");
    click_on(cx, TAB_GENERAL);
    assert_eq!(highlighted(&harness, cx), None);
}

#[gpui::test]
fn concurrent_sources_and_platforms_failures_retry_independently(cx: &mut TestAppContext) {
    let (_, gate_rx) = async_channel::bounded::<()>(1);
    let settings_source = Arc::new(GatedSettingsSource {
        gate: gate_rx,
        sources_fail_first: true,
        sources_calls: AtomicUsize::new(0),
    });
    let platform_source = Arc::new(FailFirstPlatforms {
        calls: AtomicUsize::new(0),
    });
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            platforms: Platforms {
                open: Arc::new(std::sync::Mutex::new(false)),
                ..Platforms::default()
            },
            settings_source: Some(settings_source.clone()),
            platform_source: Some(platform_source.clone()),
            ..ShellOptions::default()
        },
    );
    open(&harness, cx);
    click_on(cx, TAB_SKILLS);
    wait(cx, "settings-retry-sources");
    wait(cx, "settings-retry-platforms");

    // Both unique retry buttons render concurrently without ID collision.
    let src_calls_before = settings_source.sources_calls.load(Ordering::SeqCst);
    let plat_calls_before = platform_source.calls.load(Ordering::SeqCst);
    assert!(src_calls_before >= 1);
    assert!(plat_calls_before >= 1);

    // Retrying sources recovers ONLY sources; platforms remains failed and untouched.
    click_on(cx, "settings-retry-sources");
    wait(cx, "setting-scan-add");
    assert!(!shown(cx, "settings-retry-sources"));
    assert!(shown(cx, "settings-retry-platforms"));
    assert_eq!(
        platform_source.calls.load(Ordering::SeqCst),
        plat_calls_before,
        "retrying sources must not reload platforms"
    );

    // Retrying platforms recovers ONLY platforms.
    click_on(cx, "settings-retry-platforms");
    wait(cx, "visibility-cursor");
    assert!(!shown(cx, "settings-retry-platforms"));
    assert!(platform_source.calls.load(Ordering::SeqCst) > plat_calls_before);
}

fn mock_err(message: &'static str) -> IpcError {
    IpcError::from_legacy_boundary(message)
}

struct FailFirstPlatforms {
    calls: AtomicUsize,
}

impl PlatformSource for FailFirstPlatforms {
    fn snapshot(
        &self,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_desktop::models::platforms::PlatformSnapshot,
    > {
        let attempt = self.calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move {
            if attempt == 0 {
                return Err(mock_err("mock platforms load failure"));
            }
            Platforms::default().snapshot().await
        })
    }

    fn scan(&self) -> skillport_desktop::models::core_future::CoreFuture<()> {
        Box::pin(async { Ok(()) })
    }
}

struct GatedSettingsSource {
    gate: async_channel::Receiver<()>,
    sources_fail_first: bool,
    sources_calls: AtomicUsize,
}

impl SettingsDataSource for GatedSettingsSource {
    fn settings(
        &self,
        keys: Vec<String>,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        std::collections::HashMap<String, Option<String>>,
    > {
        let gate = self.gate.clone();
        let needs_gate = keys.iter().any(|k| k.starts_with("ai_"));
        Box::pin(async move {
            if needs_gate {
                let _ = gate.recv().await;
            }
            Ok(std::collections::HashMap::new())
        })
    }

    fn set_settings(
        &self,
        _: std::collections::HashMap<String, String>,
    ) -> skillport_desktop::models::core_future::CoreFuture<()> {
        Box::pin(async { Ok(()) })
    }

    fn scan_directories(
        &self,
    ) -> skillport_desktop::models::core_future::CoreFuture<Vec<skillport_core::db::ScanDirectory>>
    {
        let attempt = self.sources_calls.fetch_add(1, Ordering::SeqCst);
        let fail = self.sources_fail_first && attempt == 0;
        Box::pin(async move {
            if fail {
                Err(mock_err("mock sources load failure"))
            } else {
                Ok(Vec::new())
            }
        })
    }

    fn add_scan_directory(
        &self,
        _: String,
    ) -> skillport_desktop::models::core_future::CoreFuture<skillport_core::db::ScanDirectory> {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn remove_scan_directory(
        &self,
        _: String,
    ) -> skillport_desktop::models::core_future::CoreFuture<()> {
        Box::pin(async { Ok(()) })
    }

    fn set_scan_directory_active(
        &self,
        _: String,
        _: bool,
    ) -> skillport_desktop::models::core_future::CoreFuture<()> {
        Box::pin(async { Ok(()) })
    }

    fn github_pat(
        &self,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::services::github_import::GitHubPatState,
    > {
        Box::pin(async {
            Ok(skillport_core::services::github_import::GitHubPatState {
                configured: false,
                storage_state: skillport_core::secrets::SecretStorageState::Missing,
                error: None,
            })
        })
    }

    fn set_github_pat(
        &self,
        _: String,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::services::github_import::GitHubPatState,
    > {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn clear_github_pat(
        &self,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::services::github_import::GitHubPatState,
    > {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn test_github_pat(
        &self,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::services::github_import::GitHubPatTestResult,
    > {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn ai_key(
        &self,
        provider: String,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::services::ai_provider::AiApiKeyState,
    > {
        Box::pin(async move {
            Ok(skillport_core::services::ai_provider::AiApiKeyState {
                provider,
                configured: false,
                storage_state: skillport_core::secrets::SecretStorageState::Missing,
                fingerprint: None,
                error: None,
            })
        })
    }

    fn set_ai_key(
        &self,
        _: String,
        _: String,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::services::ai_provider::AiApiKeyState,
    > {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn clear_ai_key(
        &self,
        _: String,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::services::ai_provider::AiApiKeyState,
    > {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn test_ai(
        &self,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::operations::marketplace::AiConnectionTestResult,
    > {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn add_platform(
        &self,
        _: skillport_core::services::agents::CustomAgentConfig,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::services::agents::AgentWithStatus,
    > {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn update_platform(
        &self,
        _: String,
        _: skillport_core::services::agents::UpdateCustomAgentConfig,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::services::agents::AgentWithStatus,
    > {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn remove_platform(&self, _: String) -> skillport_desktop::models::core_future::CoreFuture<()> {
        Box::pin(async { Ok(()) })
    }

    fn set_platform_enabled(
        &self,
        _: String,
        _: bool,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::services::agents::AgentWithStatus,
    > {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn quarantine(
        &self,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::targets::TargetConfigQuarantineStatus,
    > {
        Box::pin(async { Ok(skillport_core::targets::TargetConfigQuarantineStatus::default()) })
    }

    fn wsl_distributions(
        &self,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        Vec<skillport_core::targets::WslDistributionSummary>,
    > {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn create_ssh(
        &self,
        _: skillport_core::targets::CreateSshTargetRequest,
    ) -> skillport_desktop::models::core_future::CoreFuture<skillport_core::targets::TargetSummary>
    {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn update_ssh(
        &self,
        _: skillport_core::targets::UpdateSshTargetRequest,
    ) -> skillport_desktop::models::core_future::CoreFuture<skillport_core::targets::TargetSummary>
    {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn test_ssh(
        &self,
        _: skillport_core::targets::TestSshTargetRequest,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::targets::SshTargetTestResult,
    > {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn update_password(
        &self,
        _: String,
        _: String,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::targets::SshTargetTestResult,
    > {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn create_wsl(
        &self,
        _: skillport_core::targets::CreateWslTargetRequest,
    ) -> skillport_desktop::models::core_future::CoreFuture<skillport_core::targets::TargetSummary>
    {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn update_wsl(
        &self,
        _: skillport_core::targets::UpdateWslTargetRequest,
    ) -> skillport_desktop::models::core_future::CoreFuture<skillport_core::targets::TargetSummary>
    {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn test_wsl(
        &self,
        _: skillport_core::targets::TestWslTargetRequest,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::targets::WslTargetTestResult,
    > {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn delete_target(&self, _: String) -> skillport_desktop::models::core_future::CoreFuture<()> {
        Box::pin(async { Ok(()) })
    }

    fn sync_preview(
        &self,
        _: String,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::services::local_remote_sync::LocalRemoteSyncPreview,
    > {
        Box::pin(async { Err(mock_err("unused")) })
    }

    fn sync_apply(
        &self,
        _: String,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::services::local_remote_sync::LocalRemoteSyncApplyResult,
    > {
        Box::pin(async { Err(mock_err("unused")) })
    }
}

#[gpui::test]
fn a_jump_scrolls_a_far_row_into_the_middle(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open(&harness, cx);
    cx.simulate_resize(gpui::size(px(1200.), px(520.)));
    redraw(cx);

    click_on(cx, "settings-search");
    cx.simulate_input("fallback");
    click_on(cx, "settings-result-font-fallback");
    redraw(cx);
    redraw(cx);
    let row = bounds(cx, "setting-font-fallback");
    let detail = bounds(cx, "settings-detail");
    assert!(detail.contains(&row.center()), "{row:?} in {detail:?}");
    assert_eq!(highlighted(&harness, cx), Some("font-fallback"));
}

#[gpui::test]
fn open_settings_reveals_an_entry_from_elsewhere(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    let opened = cx.update(|window, cx| {
        harness.view.update(cx, |shell, cx| {
            shell.open_settings("about-onboarding", window, cx)
        })
    });
    assert!(opened);
    redraw(cx);
    assert_eq!(
        cx.update(|_, cx| harness.view.read(cx).route().clone()),
        Route::Settings
    );
    assert_eq!(category(&harness, cx), Category::GeneralAppearance);
    assert_eq!(highlighted(&harness, cx), Some("about-onboarding"));
    assert!(shown(cx, "settings-show-onboarding"));

    let unknown = cx.update(|window, cx| {
        harness.view.update(cx, |shell, cx| {
            shell.open_settings("no-such-setting", window, cx)
        })
    });
    assert!(!unknown);
}

// ── Appearance applies at once ──────────────────────────────────────

#[gpui::test]
fn theme_and_material_apply_live(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open(&harness, cx);

    click_start(cx, "setting-theme-control");
    press(cx, "right");
    cx.run_until_parked();
    let stored = cx.update(|_, cx| harness.appearance.read(cx).stored());
    assert_eq!(stored.theme, ThemePreference::Light);
    assert_eq!(appearance(cx).mode, Mode::Light);
    press(cx, "right");
    cx.run_until_parked();
    assert_eq!(appearance(cx).mode, Mode::Dark);
    assert_eq!(
        harness.appearance_store.take(),
        [("theme_v2", "light"), ("theme_v2", "dark")]
    );

    click_on(cx, "setting-backdrop-control");
    press(cx, "down");
    press(cx, "enter");
    cx.run_until_parked();
    let stored = cx.update(|_, cx| harness.appearance.read(cx).stored());
    assert_eq!(stored.backdrop, BackdropPreference::MicaAlt);
    assert_eq!(appearance(cx).backdrop, Backdrop::MicaAlt);
    assert_eq!(harness.appearance_store.take(), [("backdrop", "mica_alt")]);
}

#[gpui::test]
fn without_mica_support_only_solid_is_offered(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            system: SystemSettings {
                os: HostOs::Windows { build: Some(22000) },
                ..SystemSettings::WINDOWS_11_DEFAULTS
            },
            ..ShellOptions::default()
        },
    );
    open(&harness, cx);
    assert!(!cx.update(|_, cx| harness.appearance.read(cx).mica_supported()));
    assert_eq!(appearance(cx).backdrop, Backdrop::Opaque);

    click_on(cx, "setting-backdrop-control");
    press(cx, "down");
    press(cx, "enter");
    cx.run_until_parked();
    assert!(
        harness.appearance_store.take().is_empty(),
        "nothing to choose"
    );
}

#[gpui::test]
fn language_and_text_size_apply_live(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open(&harness, cx);

    // 中文 | English, English current.
    click_start(cx, "setting-language-control");
    cx.run_until_parked();
    assert_eq!(
        harness.applied_languages.borrow().last(),
        Some(&Language::Zh)
    );
    assert_eq!(writes(&harness, "ui_language_v2"), ["zh"]);

    // A pointer-opened menu highlights its first option (80 %).
    click_on(cx, "setting-font-scale-control");
    for _ in 0..3 {
        press(cx, "down");
    }
    press(cx, "enter");
    cx.run_until_parked();
    let applied = harness
        .applied_fonts
        .borrow()
        .last()
        .map(|font| font.scale.percent());
    assert_eq!(applied, Some(110));
    assert_eq!(writes(&harness, "font_scale_v1").len(), 1);
}

#[gpui::test]
fn font_pickers_apply_bilingual_choices_reset_and_show_upgraded_specimen(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open(&harness, cx);

    // Wait for the mock font catalog to finish loading.
    support::shell::settle(cx, |cx| {
        !harness
            .view
            .read(cx)
            .settings_page()
            .read(cx)
            .installed_fonts()
            .entries()
            .is_empty()
    });
    assert!(shown(cx, "setting-font-family"));
    assert!(shown(cx, "setting-font-fallback"));
    assert!(shown(cx, "settings-font-specimen-ui"));
    assert!(shown(cx, "settings-font-specimen-code"));

    // Pick interface font by Chinese localized alias ("雅黑" -> "Microsoft YaHei").
    click_on(cx, "settings-font-family");
    assert!(shown(cx, "settings-font-family-flyout"));
    cx.simulate_input("雅黑");
    redraw(cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| harness
            .settings
            .read(cx)
            .font()
            .family
            .as_deref()
            .map(str::to_string)),
        Some("Microsoft YaHei".to_string())
    );
    assert!(
        !shown(cx, "settings-font-family-warning"),
        "installed canonical GPUI family needs no warning"
    );
    assert_eq!(writes(&harness, "ui_font_custom_v3"), ["Microsoft YaHei"]);

    // Pick fallback font by English name ("SimSun") and then clear it via one-click reset.
    click_on(cx, "settings-font-fallback");
    cx.simulate_input("SimSun");
    redraw(cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| harness
            .settings
            .read(cx)
            .font()
            .fallback
            .as_deref()
            .map(str::to_string)),
        Some("SimSun".to_string())
    );

    click_on(cx, "settings-font-fallback-reset");
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| harness.settings.read(cx).font().fallback.clone()),
        None
    );

    // One-click reset returns interface font to system default.
    click_on(cx, "settings-font-family-reset");
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| harness.settings.read(cx).font().family.clone()),
        None
    );
}

#[gpui::test]
fn font_picker_validates_custom_entries_and_reconciles_legacy_gdi_names(cx: &mut TestAppContext) {
    use skillport_desktop::shell::settings::FontField;
    use std::collections::HashMap;

    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            stored_settings: HashMap::from([
                ("ui_font_v3".into(), "custom".into()),
                ("ui_font_custom_v3".into(), "Microsoft YaHei Light".into()),
            ]),
            ..ShellOptions::default()
        },
    );
    open(&harness, cx);
    support::shell::settle(cx, |cx| {
        !harness
            .view
            .read(cx)
            .settings_page()
            .read(cx)
            .installed_fonts()
            .entries()
            .is_empty()
    });

    // Legacy GDI weight-split name gets a non-blocking warning and one-click canonical fix.
    assert!(shown(cx, "settings-font-family-warning"));
    assert!(shown(cx, "settings-font-family-apply-suggested"));
    click_on(cx, "settings-font-family-apply-suggested");
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| harness
            .settings
            .read(cx)
            .font()
            .family
            .as_deref()
            .map(str::to_string)),
        Some("Microsoft YaHei".to_string())
    );
    assert!(!shown(cx, "settings-font-family-warning"));

    // Uninstalled custom entry is accepted with a non-blocking missing-font warning.
    click_on(cx, "settings-font-family");
    cx.simulate_input("Ghost Sans");
    redraw(cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| harness
            .settings
            .read(cx)
            .font()
            .family
            .as_deref()
            .map(str::to_string)),
        Some("Ghost Sans".to_string())
    );
    assert!(shown(cx, "settings-font-family-warning"));

    // Invalid family name (control character / >256 bytes) is rejected without overwriting.
    let page = cx.update(|_, cx| harness.view.read(cx).settings_page().clone());
    page.update(cx, |page, cx| {
        page.select_font(FontField::Family, Some("Bad\nFont".into()), cx);
    });
    redraw(cx);
    assert!(shown(cx, "settings-font-family-error"));
    assert_eq!(
        cx.update(|_, cx| harness
            .settings
            .read(cx)
            .font()
            .family
            .as_deref()
            .map(str::to_string)),
        Some("Ghost Sans".to_string())
    );
}

#[gpui::test]
fn late_async_font_catalog_never_overwrites_a_user_selection(cx: &mut TestAppContext) {
    use skillport_desktop::platform::fonts::build_font_entries;
    use skillport_desktop::shell::settings::FontCatalog;
    use std::collections::HashMap;
    use std::sync::Arc;

    let (tx, rx) = async_channel::bounded(1);
    let delayed_catalog = FontCatalog::Custom(Arc::new(move || {
        let rx = rx.clone();
        Box::pin(async move { rx.recv().await.ok() })
    }));

    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            fonts: Some(delayed_catalog),
            ..ShellOptions::default()
        },
    );
    open(&harness, cx);

    // Pick a font while the async catalog is still pending.
    click_on(cx, "settings-font-family");
    cx.simulate_input("Cascadia Code");
    redraw(cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| harness
            .settings
            .read(cx)
            .font()
            .family
            .as_deref()
            .map(str::to_string)),
        Some("Cascadia Code".to_string())
    );

    // Now deliver the late async catalog; user selection must remain untouched.
    tx.send_blocking(build_font_entries(
        vec!["Cascadia Code".into(), "Segoe UI".into()],
        &HashMap::new(),
        false,
    ))
    .unwrap();
    support::shell::settle(cx, |cx| {
        !harness
            .view
            .read(cx)
            .settings_page()
            .read(cx)
            .installed_fonts()
            .entries()
            .is_empty()
    });
    assert_eq!(
        cx.update(|_, cx| harness
            .settings
            .read(cx)
            .font()
            .family
            .as_deref()
            .map(str::to_string)),
        Some("Cascadia Code".to_string())
    );
    assert!(!shown(cx, "settings-font-family-warning"));
}

#[gpui::test]
fn skills_platforms_bilingual_visible_names_and_breadcrumbs(cx: &mut TestAppContext) {
    use support::ui::accessible_tree;

    struct LanguageReset;
    impl Drop for LanguageReset {
        fn drop(&mut self) {
            skillport_desktop::i18n::set_language(Language::En);
        }
    }
    let _reset_lang = LanguageReset;

    let (harness, cx) = mount_shell(cx, Platforms::default());
    cx.update(|_, cx| skillport_desktop::i18n::switch_language(Language::En, cx));
    cx.simulate_accessibility_activation();
    open(&harness, cx);
    click_on(cx, TAB_SKILLS);
    wait(cx, "setting-platforms");

    let collect_texts = |cx: &mut VisualTestContext| -> Vec<(String, String)> {
        redraw(cx);
        let json = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .expect("accessibility tree");
        let tree = accessible_tree(&json);
        let mut texts = Vec::new();
        for node in tree["nodes"].as_object().unwrap().values() {
            let role = node["aria"]["role"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            for field in ["label", "value", "description"] {
                if let Some(s) = node["aria"][field].as_str() {
                    if !s.is_empty() {
                        texts.push((role.clone(), s.to_string()));
                    }
                }
            }
        }
        texts
    };

    // English visible surfaces
    let en_texts = collect_texts(cx);
    assert!(en_texts
        .iter()
        .any(|(r, s)| r == "Heading" && s == "Skills & Platforms"));
    assert!(en_texts
        .iter()
        .any(|(r, s)| r == "Heading" && s == "Platforms"));
    assert!(en_texts.iter().any(|(_, s)| s == "Custom Platforms"));
    assert!(en_texts.iter().any(|(_, s)| s == "Platform Visibility"));
    assert!(
        !en_texts
            .iter()
            .any(|(_, s)| s.contains("Platform Management")),
        "redundant 'Platform Management' must not appear: {en_texts:?}"
    );

    // English breadcrumbs in live search
    click_on(cx, "settings-search");
    cx.simulate_input("custom platforms");
    let en_search_texts = collect_texts(cx);
    assert!(
        en_search_texts
            .iter()
            .any(|(r, s)| r == "ListItem" && s == "Skills & Platforms › Platforms"),
        "expected EN breadcrumb 'Skills & Platforms › Platforms', got {en_search_texts:?}"
    );
    assert!(
        !en_search_texts
            .iter()
            .any(|(_, s)| s.contains("Platform Management")),
        "EN search breadcrumbs must not contain 'Platform Management': {en_search_texts:?}"
    );
    press(cx, "escape");

    click_on(cx, "settings-search");
    cx.simulate_input("add platform");
    let en_row_search = collect_texts(cx);
    assert!(
        en_row_search
            .iter()
            .any(|(r, s)| r == "ListItem"
                && s == "Skills & Platforms › Platforms › Custom Platforms"),
        "expected EN row breadcrumb, got {en_row_search:?}"
    );
    press(cx, "escape");

    // Switch to Chinese and verify every visible surface & breadcrumb
    cx.update(|_, cx| skillport_desktop::i18n::switch_language(Language::Zh, cx));
    cx.run_until_parked();
    redraw(cx);

    let zh_texts = collect_texts(cx);
    assert!(zh_texts
        .iter()
        .any(|(r, s)| r == "Heading" && s == "技能与平台"));
    assert!(zh_texts.iter().any(|(r, s)| r == "Heading" && s == "平台"));
    assert!(zh_texts.iter().any(|(_, s)| s == "自定义平台"));
    assert!(zh_texts.iter().any(|(_, s)| s == "平台可见性"));
    assert!(
        !zh_texts.iter().any(|(_, s)| s.contains("平台管理")),
        "redundant '平台管理' must not appear: {zh_texts:?}"
    );

    click_on(cx, "settings-search");
    cx.simulate_input("自定义平台");
    let zh_search_texts = collect_texts(cx);
    assert!(
        zh_search_texts
            .iter()
            .any(|(r, s)| r == "ListItem" && s == "技能与平台 › 平台"),
        "expected ZH breadcrumb '技能与平台 › 平台', got {zh_search_texts:?}"
    );
    assert!(
        !zh_search_texts.iter().any(|(_, s)| s.contains("平台管理")),
        "ZH search breadcrumbs must not contain '平台管理': {zh_search_texts:?}"
    );
    press(cx, "escape");
}

#[gpui::test]
fn skills_platforms_inline_deletes_use_danger_ghost_confirm_and_target_isolation(
    cx: &mut TestAppContext,
) {
    use skillport_core::db::ScanDirectory;
    use skillport_core::services::agents::AgentWithStatus;
    use skillport_desktop::models::core_future::CoreFuture;
    use skillport_desktop::models::platforms::PlatformSnapshot;
    use std::sync::Mutex;
    use support::ui::modal_ids;

    // Verify both Section 2 inline delete buttons wire Button::danger_ghost() (not .ghost()).
    let sources_src = include_str!("../src/shell/settings/sources.rs");
    let platforms_src = include_str!("../src/shell/settings/platforms.rs");
    let scan_remove_snippet = sources_src
        .split("\"scan-remove\"")
        .nth(1)
        .expect("scan-remove button in sources.rs");
    assert!(
        scan_remove_snippet
            .lines()
            .take(5)
            .any(|l| l.contains(".danger_ghost()")),
        "scan directory delete button must use .danger_ghost()"
    );
    let platform_remove_snippet = platforms_src
        .split("format!(\"remove-{id}\")")
        .nth(1)
        .expect("custom platform remove button in platforms.rs");
    assert!(
        platform_remove_snippet
            .lines()
            .take(5)
            .any(|l| l.contains(".danger_ghost()")),
        "custom platform delete button must use .danger_ghost()"
    );

    struct CustomPlatformsFixture;
    impl PlatformSource for CustomPlatformsFixture {
        fn snapshot(&self) -> CoreFuture<PlatformSnapshot> {
            Box::pin(async move {
                let mut snap = Platforms::default().snapshot().await?;
                snap.agents.push(AgentWithStatus {
                    id: "custom-acme".into(),
                    display_name: "Acme IDE".into(),
                    category: "coding".into(),
                    global_skills_dir: "C:/fixture/acme".into(),
                    project_skills_dir: None,
                    icon_name: None,
                    is_detected: true,
                    is_builtin: false,
                    is_enabled: true,
                });
                Ok(snap)
            })
        }

        fn scan(&self) -> CoreFuture<()> {
            Box::pin(async { Ok(()) })
        }
    }

    struct RecordingSources {
        dir_loads: AtomicUsize,
        removed_dirs: Mutex<Vec<String>>,
        removed_platforms: Mutex<Vec<String>>,
    }

    impl SettingsDataSource for RecordingSources {
        fn settings(
            &self,
            _: Vec<String>,
        ) -> CoreFuture<std::collections::HashMap<String, Option<String>>> {
            Box::pin(async { Ok(std::collections::HashMap::new()) })
        }
        fn set_settings(&self, _: std::collections::HashMap<String, String>) -> CoreFuture<()> {
            Box::pin(async { Ok(()) })
        }
        fn scan_directories(&self) -> CoreFuture<Vec<ScanDirectory>> {
            self.dir_loads.fetch_add(1, Ordering::SeqCst);
            let removed = self.removed_dirs.lock().unwrap().clone();
            Box::pin(async move {
                let mut list = vec![ScanDirectory {
                    id: 1,
                    path: "C:/builtin/skills".into(),
                    label: None,
                    is_active: true,
                    is_builtin: true,
                    added_at: "2026-01-01T00:00:00Z".into(),
                }];
                if !removed.iter().any(|p| p == "D:/workspace/skills") {
                    list.push(ScanDirectory {
                        id: 10,
                        path: "D:/workspace/skills".into(),
                        label: None,
                        is_active: true,
                        is_builtin: false,
                        added_at: "2026-01-02T00:00:00Z".into(),
                    });
                }
                Ok(list)
            })
        }
        fn add_scan_directory(&self, _: String) -> CoreFuture<ScanDirectory> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn remove_scan_directory(&self, path: String) -> CoreFuture<()> {
            self.removed_dirs.lock().unwrap().push(path);
            Box::pin(async { Ok(()) })
        }
        fn set_scan_directory_active(&self, _: String, _: bool) -> CoreFuture<()> {
            Box::pin(async { Ok(()) })
        }
        fn github_pat(
            &self,
        ) -> CoreFuture<skillport_core::services::github_import::GitHubPatState> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn set_github_pat(
            &self,
            _: String,
        ) -> CoreFuture<skillport_core::services::github_import::GitHubPatState> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn clear_github_pat(
            &self,
        ) -> CoreFuture<skillport_core::services::github_import::GitHubPatState> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn test_github_pat(
            &self,
        ) -> CoreFuture<skillport_core::services::github_import::GitHubPatTestResult> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn ai_key(
            &self,
            _: String,
        ) -> CoreFuture<skillport_core::services::ai_provider::AiApiKeyState> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn set_ai_key(
            &self,
            _: String,
            _: String,
        ) -> CoreFuture<skillport_core::services::ai_provider::AiApiKeyState> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn clear_ai_key(
            &self,
            _: String,
        ) -> CoreFuture<skillport_core::services::ai_provider::AiApiKeyState> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn test_ai(
            &self,
        ) -> CoreFuture<skillport_core::operations::marketplace::AiConnectionTestResult> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn add_platform(
            &self,
            _: skillport_core::services::agents::CustomAgentConfig,
        ) -> CoreFuture<AgentWithStatus> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn update_platform(
            &self,
            _: String,
            _: skillport_core::services::agents::UpdateCustomAgentConfig,
        ) -> CoreFuture<AgentWithStatus> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn remove_platform(&self, id: String) -> CoreFuture<()> {
            self.removed_platforms.lock().unwrap().push(id);
            Box::pin(async { Ok(()) })
        }
        fn set_platform_enabled(&self, _: String, _: bool) -> CoreFuture<AgentWithStatus> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn quarantine(&self) -> CoreFuture<skillport_core::targets::TargetConfigQuarantineStatus> {
            Box::pin(async { Ok(skillport_core::targets::TargetConfigQuarantineStatus::default()) })
        }
        fn wsl_distributions(
            &self,
        ) -> CoreFuture<Vec<skillport_core::targets::WslDistributionSummary>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn create_ssh(
            &self,
            _: skillport_core::targets::CreateSshTargetRequest,
        ) -> CoreFuture<skillport_core::targets::TargetSummary> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn update_ssh(
            &self,
            _: skillport_core::targets::UpdateSshTargetRequest,
        ) -> CoreFuture<skillport_core::targets::TargetSummary> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn test_ssh(
            &self,
            _: skillport_core::targets::TestSshTargetRequest,
        ) -> CoreFuture<skillport_core::targets::SshTargetTestResult> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn update_password(
            &self,
            _: String,
            _: String,
        ) -> CoreFuture<skillport_core::targets::SshTargetTestResult> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn create_wsl(
            &self,
            _: skillport_core::targets::CreateWslTargetRequest,
        ) -> CoreFuture<skillport_core::targets::TargetSummary> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn update_wsl(
            &self,
            _: skillport_core::targets::UpdateWslTargetRequest,
        ) -> CoreFuture<skillport_core::targets::TargetSummary> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn test_wsl(
            &self,
            _: skillport_core::targets::TestWslTargetRequest,
        ) -> CoreFuture<skillport_core::targets::WslTargetTestResult> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn delete_target(&self, _: String) -> CoreFuture<()> {
            Box::pin(async { Ok(()) })
        }
        fn sync_preview(
            &self,
            _: String,
        ) -> CoreFuture<skillport_core::services::local_remote_sync::LocalRemoteSyncPreview>
        {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn sync_apply(
            &self,
            _: String,
        ) -> CoreFuture<skillport_core::services::local_remote_sync::LocalRemoteSyncApplyResult>
        {
            Box::pin(async { Err(mock_err("unused")) })
        }
    }

    let source = Arc::new(RecordingSources {
        dir_loads: AtomicUsize::new(0),
        removed_dirs: Mutex::new(Vec::new()),
        removed_platforms: Mutex::new(Vec::new()),
    });
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            settings_source: Some(source.clone()),
            platform_source: Some(Arc::new(CustomPlatformsFixture)),
            ..ShellOptions::default()
        },
    );
    open(&harness, cx);
    click_on(cx, TAB_SKILLS);
    wait(cx, "scan-remove-10");
    wait(cx, "custom-platform-remove-custom-acme");

    // Built-in directory row starts collapsed, expands cleanly, and has no delete button.
    assert!(!shown(cx, "setting-directory-1"));
    let builtin_btn = bounds(cx, "setting-scan-builtins-control").center();
    click(cx, builtin_btn.x, builtin_btn.y);
    assert!(shown(cx, "setting-directory-1"));
    assert!(!shown(cx, "scan-remove-1"));

    // Scan directory delete: opens confirmation dialog, Escape cancels, confirm deletes.
    click_on(cx, "scan-remove-10");
    assert_eq!(modal_ids(cx), ["settings-confirm"]);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    assert!(source.removed_dirs.lock().unwrap().is_empty());

    click_on(cx, "scan-remove-10");
    assert_eq!(modal_ids(cx), ["settings-confirm"]);
    press(cx, "tab tab enter");
    support::shell::settle(cx, |_| !source.removed_dirs.lock().unwrap().is_empty());
    assert_eq!(
        *source.removed_dirs.lock().unwrap(),
        vec!["D:/workspace/skills".to_string()]
    );

    // Custom platform delete: opens confirmation dialog, Escape cancels, confirm deletes.
    click_on(cx, "custom-platform-remove-custom-acme");
    assert_eq!(modal_ids(cx), ["settings-confirm"]);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    assert!(source.removed_platforms.lock().unwrap().is_empty());

    click_on(cx, "custom-platform-remove-custom-acme");
    assert_eq!(modal_ids(cx), ["settings-confirm"]);
    press(cx, "tab tab enter");
    support::shell::settle(cx, |_| !source.removed_platforms.lock().unwrap().is_empty());
    assert_eq!(
        *source.removed_platforms.lock().unwrap(),
        vec!["custom-acme".to_string()]
    );

    // Target isolation: switching active target discards old SkillSourcesModel and reloads.
    let loads_before = source.dir_loads.load(Ordering::SeqCst);
    harness
        .target
        .update(cx, |t, cx| t.switch("wsl-ubuntu", cx));
    support::shell::settle(cx, |_| {
        source.dir_loads.load(Ordering::SeqCst) > loads_before
    });
}
