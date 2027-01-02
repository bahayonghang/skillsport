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

static LANG_LOCK: std::sync::RwLock<()> = std::sync::RwLock::new(());

fn lang_read() -> std::sync::RwLockReadGuard<'static, ()> {
    LANG_LOCK.read().unwrap_or_else(|e| e.into_inner())
}

struct LangWriteGuard(Option<std::sync::RwLockWriteGuard<'static, ()>>);

impl Drop for LangWriteGuard {
    fn drop(&mut self) {
        skillport_desktop::i18n::set_language(Language::En);
        self.0.take();
    }
}

fn lang_write() -> LangWriteGuard {
    let guard = LANG_LOCK.write().unwrap_or_else(|e| e.into_inner());
    LangWriteGuard(Some(guard))
}

#[gpui::test]
fn update_hint_jumps_to_the_release_and_recheck_removes_stale_metadata(cx: &mut TestAppContext) {
    let _lang = lang_read();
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
    assert!(shown(cx, "settings-update-manual"));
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
    let _lang = lang_read();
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
    let _lang = lang_read();
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open(&harness, cx);
    click_on(cx, TAB_SKILLS);
    assert!(shown(cx, "setting-scan-directories"));
    assert!(shown(cx, "setting-central-update-check-mode"));
}

#[gpui::test]
fn top_tabs_switch_categories_without_nested_rail_or_duplicate_accent_bar(cx: &mut TestAppContext) {
    let _lang = lang_read();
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
    let _lang = lang_read();
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open(&harness, cx);
    assert!(shown(cx, "setting-font-family"), "expanders start open");

    click_on(cx, "setting-appearance-typography-toggle");
    assert!(!shown(cx, "setting-font-family"));
    cx.run_until_parked();
    let saved = writes(&harness, COLLAPSED);
    assert_eq!(saved.len(), 1);
    assert!(saved[0].contains("appearance-typography"), "{saved:?}");

    // Leaving to another tab and coming back keeps it closed.
    click_on(cx, TAB_CONNECTIONS);
    click_on(cx, TAB_GENERAL);
    assert!(!shown(cx, "setting-font-family"));

    click_on(cx, "setting-appearance-typography-toggle");
    assert!(shown(cx, "setting-font-family"));
    cx.run_until_parked();
    let saved = writes(&harness, COLLAPSED);
    assert_eq!(saved.len(), 1);
    assert!(!saved[0].contains("appearance-typography"), "{saved:?}");
}

#[gpui::test]
fn legacy_collapsed_section_keys_remain_compatible(cx: &mut TestAppContext) {
    let _lang = lang_read();
    use std::collections::HashMap;
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            stored_settings: HashMap::from([(
                COLLAPSED.into(),
                r#"{"appearance-material":true,"appearance-typography":true,"legacy-obsolete-section":true}"#.into(),
            )]),
            ..ShellOptions::default()
        },
    );
    open(&harness, cx);
    assert!(!shown(cx, "settings-error"));
    assert!(
        shown(cx, "setting-appearance-material")
            && !shown(cx, "setting-appearance-material-toggle"),
        "flattened material card stays visible even with legacy collapsed key"
    );
    assert!(!shown(cx, "setting-font-family"));
    click_on(cx, "setting-appearance-typography-toggle");
    assert!(shown(cx, "setting-font-family"));
    cx.run_until_parked();
    assert!(!shown(cx, "settings-error"));
    let saved = writes(&harness, COLLAPSED);
    assert!(
        saved.iter().all(|v| !v.contains("appearance-material")),
        "flattened appearance-material key must never be written back: {saved:?}"
    );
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
    let _lang = lang_read();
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
    let _lang = lang_read();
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
    let _lang = lang_read();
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
    let _lang = lang_read();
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
    let _lang = lang_read();
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open(&harness, cx);
    click_on(cx, "setting-appearance-typography-toggle");
    click_on(cx, TAB_CONNECTIONS);
    cx.run_until_parked();
    harness.store.take();

    click_on(cx, "settings-search");
    cx.simulate_input("fallback");
    assert!(shown(cx, "settings-result-font-fallback"));
    assert!(
        !shown(cx, "setting-remote-targets"),
        "results replace the category"
    );

    press(cx, "enter");
    assert_eq!(category(&harness, cx), Category::GeneralAppearance);
    assert_eq!(highlighted(&harness, cx), Some("font-fallback"));
    assert!(
        !shown(cx, "settings-result-font-fallback"),
        "the query clears"
    );
    assert!(
        shown(cx, "setting-font-fallback"),
        "the owning expander opened"
    );
    cx.run_until_parked();
    let saved = writes(&harness, COLLAPSED);
    assert!(
        saved
            .last()
            .is_some_and(|v| !v.contains("appearance-typography")),
        "{saved:?}"
    );
    let row = bounds(cx, "setting-font-fallback");
    let detail = bounds(cx, "settings-detail");
    assert!(detail.contains(&row.center()), "{row:?} in {detail:?}");

    cx.executor()
        .advance_clock(HIGHLIGHT - Duration::from_millis(100));
    cx.run_until_parked();
    assert_eq!(highlighted(&harness, cx), Some("font-fallback"));
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    assert_eq!(highlighted(&harness, cx), None, "the highlight fades");

    // Legacy IDs and material keywords all resolve to the flattened card.
    for legacy in ["backdrop", "backdrop-status"] {
        assert!(cx.update(|window, cx| {
            harness
                .view
                .update(cx, |shell, cx| shell.open_settings(legacy, window, cx))
        }));
        redraw(cx);
        assert_eq!(highlighted(&harness, cx), Some("appearance-material"));
    }
    cx.executor()
        .advance_clock(HIGHLIGHT + Duration::from_millis(50));
    cx.run_until_parked();
    assert_eq!(highlighted(&harness, cx), None);
}

#[gpui::test]
fn keyboard_shortcuts_focus_inline_search_and_escape_restores_focus(cx: &mut TestAppContext) {
    let _lang = lang_read();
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
    let _lang = lang_read();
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
    let _lang = lang_read();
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
    let _lang = lang_read();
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
    let _lang = lang_read();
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
    let _lang = lang_read();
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

    click_on(cx, "setting-appearance-material-control");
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
    let _lang = lang_read();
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
    cx.simulate_accessibility_activation();
    redraw(cx);
    assert!(!cx.update(|_, cx| harness.appearance.read(cx).mica_supported()));
    assert_eq!(appearance(cx).backdrop, Backdrop::Opaque);
    let tree_json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("a11y tree active");
    assert!(
        tree_json.contains("22H2") || tree_json.contains("Mica needs Windows 11"),
        "forced-opaque reason must render inside flattened Window material card description"
    );

    click_on(cx, "setting-appearance-material-control");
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
    let _lang = lang_read();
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

    // Menu initial highlight starts on the current option (100%); one Down selects 110%.
    click_on(cx, "setting-font-scale-control");
    press(cx, "down");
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
    let _lang = lang_read();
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
    let _lang = lang_read();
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
    let _lang = lang_read();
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

// ── Section 3: Connections & Integrations (#195) ────────────────────

struct LocalOnlyTargets;

impl skillport_desktop::models::target::TargetSource for LocalOnlyTargets {
    fn list(
        &self,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        Vec<skillport_core::targets::TargetSummary>,
    > {
        Box::pin(async { Ok(vec![skillport_desktop::models::target::local_target()]) })
    }

    fn activate(
        &self,
        _: String,
    ) -> skillport_desktop::models::core_future::CoreFuture<skillport_core::targets::TargetSummary>
    {
        Box::pin(async { Ok(skillport_desktop::models::target::local_target()) })
    }

    fn probe_ssh(&self, _: String) -> skillport_desktop::models::core_future::CoreFuture<bool> {
        Box::pin(async { Ok(false) })
    }
}

struct PasswordTargetSource {
    active_id: std::sync::Mutex<String>,
    deleted: Arc<std::sync::Mutex<Vec<String>>>,
}

impl PasswordTargetSource {
    fn new() -> Self {
        Self {
            active_id: std::sync::Mutex::new("local".into()),
            deleted: Arc::new(std::sync::Mutex::new(Vec::new())),
        }
    }

    fn build_targets(&self) -> Vec<skillport_core::targets::TargetSummary> {
        use skillport_core::targets::{SshAuthMethod, TargetCredentialStatus, TargetKind};
        let active = self.active_id.lock().unwrap().clone();
        let deleted = self.deleted.lock().unwrap();
        let mut local = skillport_desktop::models::target::local_target();
        local.is_active = active == "local";
        let wsl = skillport_core::targets::TargetSummary {
            id: "wsl-ubuntu".into(),
            kind: TargetKind::Wsl,
            label: "Ubuntu".into(),
            distribution: Some("Ubuntu".into()),
            is_active: active == "wsl-ubuntu",
            ..skillport_desktop::models::target::local_target()
        };
        let ssh = skillport_core::targets::TargetSummary {
            id: "ssh-lab".into(),
            kind: TargetKind::Ssh,
            label: "Test Lab".into(),
            host: Some("10.0.0.8".into()),
            username: Some("dev".into()),
            port: Some(22),
            auth_method: Some(SshAuthMethod::Password),
            has_stored_password: Some(true),
            credential_status: Some(TargetCredentialStatus::Stored),
            is_active: active == "ssh-lab",
            ..skillport_desktop::models::target::local_target()
        };
        [local, wsl, ssh]
            .into_iter()
            .filter(|t| !deleted.contains(&t.id))
            .collect()
    }
}

impl skillport_desktop::models::target::TargetSource for PasswordTargetSource {
    fn list(
        &self,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        Vec<skillport_core::targets::TargetSummary>,
    > {
        let targets = self.build_targets();
        Box::pin(async move { Ok(targets) })
    }

    fn activate(
        &self,
        target: String,
    ) -> skillport_desktop::models::core_future::CoreFuture<skillport_core::targets::TargetSummary>
    {
        *self.active_id.lock().unwrap() = target.clone();
        let chosen = self
            .build_targets()
            .into_iter()
            .find(|t| t.id == target)
            .unwrap_or_else(skillport_desktop::models::target::local_target);
        Box::pin(async move { Ok(chosen) })
    }

    fn probe_ssh(&self, _: String) -> skillport_desktop::models::core_future::CoreFuture<bool> {
        Box::pin(async { Ok(true) })
    }
}

struct ConfiguredSecretsSource {
    pat_configured: std::sync::Mutex<bool>,
    ai_configured: std::sync::Mutex<bool>,
    deleted_targets: Arc<std::sync::Mutex<Vec<String>>>,
    pat_clears: AtomicUsize,
    ai_clears: AtomicUsize,
}

impl ConfiguredSecretsSource {
    fn new(deleted_targets: Arc<std::sync::Mutex<Vec<String>>>) -> Self {
        Self {
            pat_configured: std::sync::Mutex::new(true),
            ai_configured: std::sync::Mutex::new(true),
            deleted_targets,
            pat_clears: AtomicUsize::new(0),
            ai_clears: AtomicUsize::new(0),
        }
    }
}

impl SettingsDataSource for ConfiguredSecretsSource {
    fn settings(
        &self,
        _: Vec<String>,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        std::collections::HashMap<String, Option<String>>,
    > {
        Box::pin(async { Ok(std::collections::HashMap::new()) })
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
        Box::pin(async { Ok(Vec::new()) })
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
        let configured = *self.pat_configured.lock().unwrap();
        let storage_state = if configured {
            skillport_core::secrets::SecretStorageState::Stored
        } else {
            skillport_core::secrets::SecretStorageState::Missing
        };
        Box::pin(async move {
            Ok(skillport_core::services::github_import::GitHubPatState {
                configured,
                storage_state,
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
        *self.pat_configured.lock().unwrap() = true;
        self.github_pat()
    }

    fn clear_github_pat(
        &self,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::services::github_import::GitHubPatState,
    > {
        self.pat_clears.fetch_add(1, Ordering::SeqCst);
        *self.pat_configured.lock().unwrap() = false;
        self.github_pat()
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
        let configured = *self.ai_configured.lock().unwrap();
        let storage_state = if configured {
            skillport_core::secrets::SecretStorageState::Stored
        } else {
            skillport_core::secrets::SecretStorageState::Missing
        };
        let fingerprint = configured.then(|| "sk-***test".into());
        Box::pin(async move {
            Ok(skillport_core::services::ai_provider::AiApiKeyState {
                provider,
                configured,
                storage_state,
                fingerprint,
                error: None,
            })
        })
    }

    fn set_ai_key(
        &self,
        provider: String,
        _: String,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::services::ai_provider::AiApiKeyState,
    > {
        *self.ai_configured.lock().unwrap() = true;
        self.ai_key(provider)
    }

    fn clear_ai_key(
        &self,
        provider: String,
    ) -> skillport_desktop::models::core_future::CoreFuture<
        skillport_core::services::ai_provider::AiApiKeyState,
    > {
        self.ai_clears.fetch_add(1, Ordering::SeqCst);
        *self.ai_configured.lock().unwrap() = false;
        self.ai_key(provider)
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

    fn delete_target(&self, id: String) -> skillport_desktop::models::core_future::CoreFuture<()> {
        self.deleted_targets.lock().unwrap().push(id);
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
fn targets_section_unwraps_expander_honors_legacy_collapsed_key_and_preserves_quick_migrate(
    cx: &mut TestAppContext,
) {
    let _lang = lang_read();
    use std::collections::HashMap;
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Dashboard,
            stored_settings: HashMap::from([(
                COLLAPSED.into(),
                r#"{"remote-targets":true,"github-pat":true}"#.into(),
            )]),
            ..ShellOptions::default()
        },
    );
    open(&harness, cx);
    click_on(cx, TAB_CONNECTIONS);
    assert!(!shown(cx, "settings-error"));
    assert!(shown(cx, "setting-remote-targets"));
    assert!(
        !shown(cx, "setting-remote-targets-toggle"),
        "Targets must not render an outer SettingExpander toggle"
    );
    // Even with legacy `"remote-targets":true`, all target cards & sync stay visible.
    assert!(shown(cx, "setting-target-ssh"));
    assert!(shown(cx, "setting-target-wsl"));
    assert!(shown(cx, "setting-target-local"));
    assert!(shown(cx, "setting-target-wsl-ubuntu"));
    assert!(shown(cx, "setting-target-sync"));
    // Still-collapsible GitHub PAT expander remains collapsed until toggled.
    assert!(!shown(cx, "setting-github-token"));

    // Jumping to `target-sync` or `target-ssh` never writes `remote-targets` into collapsed prefs.
    harness.store.take();
    click_on(cx, "settings-search");
    cx.simulate_input("target-sync");
    redraw(cx);
    let opened = cx.update(|window, cx| {
        harness.view.update(cx, |shell, cx| {
            shell.open_settings("target-sync", window, cx)
        })
    });
    assert!(opened);
    redraw(cx);
    assert_eq!(category(&harness, cx), Category::ConnectionsIntegrations);
    assert_eq!(highlighted(&harness, cx), Some("target-sync"));
    cx.run_until_parked();
    assert!(
        writes(&harness, COLLAPSED).is_empty(),
        "revealing non-collapsible target-sync must not write collapsed preferences"
    );

    // quick_migrate with a remote target jumps to target-sync and opens sync-dialog.
    harness
        .view
        .update(cx, |shell, cx| shell.navigate(Route::Dashboard, cx));
    wait(cx, "dashboard-migrate");
    click_on(cx, "dashboard-migrate");
    assert_eq!(category(&harness, cx), Category::ConnectionsIntegrations);
    assert_eq!(highlighted(&harness, cx), Some("target-sync"));
    assert!(shown(cx, "sync-dialog"));
    press(cx, "escape");
}

#[gpui::test]
fn quick_migrate_without_remote_targets_jumps_to_add_ssh(cx: &mut TestAppContext) {
    let _lang = lang_read();
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Dashboard,
            target_source: Some(Arc::new(LocalOnlyTargets)),
            ..ShellOptions::default()
        },
    );
    wait(cx, "dashboard-migrate");
    click_on(cx, "dashboard-migrate");
    assert_eq!(category(&harness, cx), Category::ConnectionsIntegrations);
    assert_eq!(highlighted(&harness, cx), Some("target-ssh"));
    assert!(shown(cx, "setting-target-ssh"));
    assert!(!shown(cx, "sync-dialog"));
}

#[gpui::test]
fn connections_and_integrations_flatten_status_badges_separate_danger_ghost_and_use_external_link(
    cx: &mut TestAppContext,
) {
    let _lang = lang_read();
    let target_source = Arc::new(PasswordTargetSource::new());
    let settings_source = Arc::new(ConfiguredSecretsSource::new(target_source.deleted.clone()));
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            target_source: Some(target_source.clone()),
            settings_source: Some(settings_source.clone()),
            ..ShellOptions::default()
        },
    );
    cx.simulate_accessibility_activation();
    open(&harness, cx);
    click_on(cx, TAB_CONNECTIONS);
    wait(cx, "setting-target-ssh-lab");
    wait(cx, "setting-github-token");
    wait(cx, "setting-ai-key");

    // 1. Active target renders as a read-only semantic Status badge (NOT a disabled button),
    //    clearly distinct from sibling Activate buttons.
    assert!(shown(cx, "target-active-badge-local"));
    assert!(
        !shown(cx, "use-local"),
        "active target must not render a disabled use-local button"
    );
    assert!(shown(cx, "use-wsl-ubuntu"));
    assert!(shown(cx, "use-ssh-lab"));

    let tree_json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("accessibility tree is active");
    let tree: serde_json::Value = serde_json::from_str(&tree_json).unwrap();
    let nodes: Vec<&serde_json::Value> = tree["nodes"].as_object().unwrap().values().collect();
    let active_nodes: Vec<_> = nodes
        .iter()
        .filter(|n| n["aria"]["label"].as_str() == Some("Active"))
        .collect();
    assert!(
        !active_nodes.is_empty(),
        "Active status badge must exist in a11y tree"
    );
    assert!(
        active_nodes
            .iter()
            .all(|n| n["aria"]["role"].as_str() == Some("Status")),
        "Active must be a read-only Status badge, not a Button: {active_nodes:?}"
    );
    assert!(
        nodes
            .iter()
            .any(|n| n["aria"]["label"].as_str() == Some("Activate")
                && n["aria"]["role"].as_str() == Some("Button")),
        "Inactive sibling targets must expose Activate as a Button"
    );

    // 2. Get key uses ExternalLink (Role::Link) and opens the provider URL on click.
    assert!(shown(cx, "ai-get-key"));
    assert!(
        nodes
            .iter()
            .any(|n| n["aria"]["label"].as_str() == Some("Get key")
                && n["aria"]["role"].as_str() == Some("Link")),
        "AI Get key must expose Role::Link via ExternalLink"
    );

    // 3. Credential storage status badges (`Saved` etc.) are standalone meta badges
    //    cleanly separated from destructive buttons (never jammed next to Delete / Clear).
    let ssh_badge = bounds(cx, "target-credential-badge-ssh-lab");
    let ssh_delete = bounds(cx, "delete-ssh-lab");
    assert!(
        ssh_badge.bottom() <= ssh_delete.origin.y + px(1.),
        "SSH credential badge must sit cleanly separated from Delete button: badge={ssh_badge:?}, delete={ssh_delete:?}"
    );
    let pat_badge = bounds(cx, "github-token-status-badge");
    let pat_clear = bounds(cx, "clear-github-token");
    assert!(
        pat_badge.bottom() <= pat_clear.origin.y + px(1.),
        "GitHub PAT status badge must sit cleanly separated from Clear token: badge={pat_badge:?}, clear={pat_clear:?}"
    );
    let ai_badge = bounds(cx, "ai-key-status-badge");
    let ai_clear = bounds(cx, "clear-ai-key");
    assert!(
        ai_badge.bottom() <= ai_clear.origin.y + px(1.),
        "AI API Key status badge must sit cleanly separated from Clear key: badge={ai_badge:?}, clear={ai_clear:?}"
    );

    // 4. Switching active target moves the read-only Active badge to the new active target.
    click_on(cx, "use-wsl-ubuntu");
    support::shell::settle(cx, |cx| {
        harness.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    assert!(shown(cx, "target-active-badge-wsl-ubuntu"));
    assert!(!shown(cx, "use-wsl-ubuntu"));
    assert!(shown(cx, "use-local"));

    // 5. Destructive actions (Delete, Clear token, Clear key) keep confirmation dialogs intact,
    //    and clicking AI Get key opens the external HTTPS URL once scrolled into view.
    let confirm_destructive = |cx: &mut VisualTestContext, trigger: &'static str| {
        click_on(cx, trigger);
        assert_eq!(support::ui::modal_ids(cx), ["settings-confirm"]);
        // Escape cancels without executing.
        press(cx, "escape");
        assert!(support::ui::modal_ids(cx).is_empty());
        // Open again and click the destructive confirm button at the bottom-right of the modal.
        click_on(cx, trigger);
        assert_eq!(support::ui::modal_ids(cx), ["settings-confirm"]);
        let modal = bounds(cx, "modal-surface");
        click(cx, modal.right() - px(48.), modal.bottom() - px(36.));
        assert!(support::ui::modal_ids(cx).is_empty());
    };

    confirm_destructive(cx, "delete-ssh-lab");
    support::shell::settle(cx, |_| {
        target_source
            .deleted
            .lock()
            .unwrap()
            .iter()
            .any(|id| id == "ssh-lab")
    });

    cx.update(|window, cx| {
        harness.view.update(cx, |shell, cx| {
            shell.open_settings("github-token", window, cx)
        })
    });
    redraw(cx);
    confirm_destructive(cx, "clear-github-token");
    support::shell::settle(cx, |_| {
        settings_source.pat_clears.load(Ordering::SeqCst) == 1
    });

    cx.update(|window, cx| {
        harness
            .view
            .update(cx, |shell, cx| shell.open_settings("ai-key", window, cx))
    });
    for _ in 0..3 {
        redraw(cx);
    }
    click_on(cx, "ai-get-key");
    assert!(
        cx.opened_url()
            .as_deref()
            .is_some_and(|u| u.starts_with("https://")),
        "Clicking AI Get key must open an external HTTPS URL"
    );
    confirm_destructive(cx, "clear-ai-key");
    support::shell::settle(cx, |_| {
        settings_source.ai_clears.load(Ordering::SeqCst) == 1
    });
}

#[test]
fn connections_and_integrations_use_danger_ghost_for_inline_destructive_actions() {
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let connections = std::fs::read_to_string(manifest.join("src/shell/settings/connections.rs"))
        .expect("read connections.rs");
    let integrations = std::fs::read_to_string(manifest.join("src/shell/settings/integrations.rs"))
        .expect("read integrations.rs");
    let delete_block = connections
        .split("let delete_button =")
        .nth(1)
        .expect("connections.rs defines delete_button")
        .split("let action_bar =")
        .next()
        .expect("delete_button precedes action_bar");
    assert!(
        delete_block.contains(".danger_ghost()") && !delete_block.contains(".ghost()"),
        "connections.rs target Delete must use Button::danger_ghost(), not .ghost()"
    );
    let clear_block = integrations
        .split("let clear_button =")
        .nth(1)
        .expect("integrations.rs defines clear_button")
        .split("let action_bar =")
        .next()
        .expect("clear_button precedes action_bar");
    assert!(
        clear_block.contains(".danger_ghost()") && !clear_block.contains(".ghost()"),
        "integrations.rs Clear token / Clear key must use Button::danger_ghost(), not .ghost()"
    );
    assert!(
        integrations.contains("ExternalLink::new(\"ai-get-key\""),
        "integrations.rs Get key must use ui::ExternalLink"
    );
}

// ── Section 1 (#193): General & Appearance + unwrapped About & Updates ──

fn hovered_cursor(cx: &mut VisualTestContext, at: gpui::Point<gpui::Pixels>) -> Option<String> {
    cx.simulate_mouse_move(at, None, gpui::Modifiers::default());
    redraw(cx);
    let id = cx.update(|window, _| window.window_handle().window_id().as_u64());
    cx.read(|cx| {
        cx.debug_state()["windows"]
            .as_array()?
            .iter()
            .find(|w| w["id"].as_u64() == Some(id))?["cursor_style"]
            .as_str()
            .map(ToOwned::to_owned)
    })
}

#[gpui::test]
fn about_section_is_unwrapped_never_persists_collapsed_state_and_tolerates_legacy_key(
    cx: &mut TestAppContext,
) {
    let _lang = lang_read();
    use std::collections::HashMap;
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            stored_settings: HashMap::from([(
                COLLAPSED.into(),
                r#"{"about":true,"appearance-material":true}"#.into(),
            )]),
            ..ShellOptions::default()
        },
    );
    open(&harness, cx);
    cx.simulate_accessibility_activation();
    redraw(cx);

    assert!(!shown(cx, "settings-error"));
    // Both About and flattened Window material ignore legacy collapsed flags.
    assert!(shown(cx, "setting-appearance-material"));
    assert!(!shown(cx, "setting-appearance-material-toggle"));
    assert!(shown(cx, "setting-about"));
    assert!(
        !shown(cx, "setting-about-toggle"),
        "About must not render an outer expander toggle"
    );
    for id in [
        "setting-about-version",
        "setting-about-data-dir",
        "setting-about-repository",
        "setting-about-updates",
        "setting-about-onboarding",
    ] {
        assert!(
            shown(cx, id),
            "{id} must stay visible even when legacy settings stored about=true"
        );
    }

    let tree_json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("a11y tree active");
    let tree: serde_json::Value = serde_json::from_str(&tree_json).unwrap();
    let about_heading = tree["nodes"].as_object().unwrap().values().find(|node| {
        node["aria"]["label"].as_str() == Some("SkillPort")
            && node["aria"]["role"].as_str() == Some("Heading")
    });
    assert!(
        about_heading.is_some(),
        "unwrapped About header must expose Role::Heading"
    );

    // Jumping to about and an about child row never writes `about` into collapsed prefs.
    let _ = harness.store.take();
    assert!(cx.update(|window, cx| {
        harness
            .view
            .update(cx, |shell, cx| shell.open_settings("about", window, cx))
    }));
    redraw(cx);
    assert!(cx.update(|window, cx| {
        harness.view.update(cx, |shell, cx| {
            shell.open_settings("about-updates", window, cx)
        })
    }));
    redraw(cx);
    cx.run_until_parked();
    assert!(
        writes(&harness, COLLAPSED).is_empty(),
        "navigating to non-collapsible about entries must not persist collapsed keys"
    );
}

#[gpui::test]
fn section_headers_and_about_anchor_center_and_clamp_with_highlight_lifecycle(
    cx: &mut TestAppContext,
) {
    let _lang = lang_read();
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open(&harness, cx);
    // Short viewport so Appearance + About require vertical scrolling and clamping.
    cx.simulate_resize(gpui::size(px(1200.), px(440.)));
    for _ in 0..4 {
        redraw(cx);
    }

    let assert_centered_or_clamped = |cx: &mut VisualTestContext,
                                      target_selector: &'static str,
                                      expect_scrolled: bool| {
        let detail = bounds(cx, "settings-detail");
        let column = bounds(cx, "settings-detail-column");
        let target = bounds(cx, target_selector);
        assert!(
            column.origin.y <= detail.origin.y + px(1.),
            "scroll must never overshoot top: column={column:?}, detail={detail:?}"
        );
        assert!(
            column.bottom() >= detail.bottom() - px(2.),
            "scroll must never overshoot bottom: column={column:?}, detail={detail:?}"
        );
        assert!(
            detail.contains(&target.center()),
            "{target_selector} must be inside viewport: target={target:?}, detail={detail:?}"
        );
        let at_top = (column.origin.y - detail.origin.y).abs() <= px(2.);
        let at_bottom = (column.bottom() - detail.bottom()).abs() <= px(3.);
        if expect_scrolled {
            assert!(
                    !at_top,
                    "{target_selector} should scroll down from top: column={column:?}, detail={detail:?}"
                );
        }
        if !at_top && !at_bottom {
            assert!(
                    (target.center().y - detail.center().y).abs() <= px(6.),
                    "{target_selector} should center in viewport when unclamped: target={target:?}, detail={detail:?}"
                );
        }
    };

    // 1. Jump to appearance-typography expander header (mid-page: centered).
    assert!(cx.update(|window, cx| {
        harness.view.update(cx, |shell, cx| {
            shell.open_settings("appearance-typography", window, cx)
        })
    }));
    for _ in 0..4 {
        redraw(cx);
    }
    assert_eq!(highlighted(&harness, cx), Some("appearance-typography"));
    assert_centered_or_clamped(cx, "setting-appearance-typography", true);
    let detail = bounds(cx, "settings-detail");
    let typo_header = bounds(cx, "setting-appearance-typography-toggle");
    assert!(
        detail.contains(&typo_header.center()),
        "typography header toggle must be visible after jump: header={typo_header:?}, detail={detail:?}"
    );

    // 2. Jump to unwrapped `about` section header (lower half: centered or bottom-clamped).
    assert!(cx.update(|window, cx| {
        harness
            .view
            .update(cx, |shell, cx| shell.open_settings("about", window, cx))
    }));
    for _ in 0..4 {
        redraw(cx);
    }
    assert_eq!(highlighted(&harness, cx), Some("about"));
    assert_centered_or_clamped(cx, "setting-about", true);

    // 3. Jump back to flattened appearance-material card (upper half: centered or top-clamped).
    assert!(cx.update(|window, cx| {
        harness.view.update(cx, |shell, cx| {
            shell.open_settings("appearance-material", window, cx)
        })
    }));
    for _ in 0..4 {
        redraw(cx);
    }
    assert_eq!(highlighted(&harness, cx), Some("appearance-material"));
    assert_centered_or_clamped(cx, "setting-appearance-material", false);

    // Highlight lasts the full 1.8 s window and then clears.
    cx.executor()
        .advance_clock(HIGHLIGHT - Duration::from_millis(100));
    cx.run_until_parked();
    assert_eq!(highlighted(&harness, cx), Some("appearance-material"));
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    assert_eq!(highlighted(&harness, cx), None);
}

#[gpui::test]
fn update_missing_key_hides_install_action(cx: &mut TestAppContext) {
    let _lang = lang_read();
    use skillport_desktop::updater::{Delivery, Release};

    let missing_key_release = Release {
        version: "2.11.0".into(),
        notes: Some("Security release".into()),
        pub_date: Some("2026-12-15T10:00:00Z".into()),
        delivery: Delivery::MissingKey,
    };
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            updates: vec![Ok(Some(missing_key_release))],
            ..Default::default()
        },
    );
    cx.update(|window, cx| window.simulate_next_frame(cx));
    wait(cx, "title-update");
    click_on(cx, "title-update");
    assert_eq!(category(&harness, cx), Category::GeneralAppearance);
    assert!(shown(cx, "update-offer"));
    assert!(shown(cx, "settings-update-missing-key"));
    assert!(
        !shown(cx, "settings-install-update"),
        "Delivery::MissingKey must never render the primary install button"
    );
    assert!(shown(cx, "settings-open-releases"));
}

#[gpui::test]
fn windows_update_downloading_progress_handles_unknown_and_known_totals(cx: &mut TestAppContext) {
    let _lang = lang_read();
    use skillport_desktop::models::app_update::{UpdateFuture, UpdateSource};
    use skillport_desktop::updater::{Delivery, Progress, Release, UpdateError};

    struct ScriptedInstall {
        release: Release,
        step_rx: async_channel::Receiver<Option<Progress>>,
    }
    impl UpdateSource for ScriptedInstall {
        fn check(&self) -> UpdateFuture<Option<Release>> {
            let release = self.release.clone();
            Box::pin(async move { Ok(Some(release)) })
        }
        fn install(
            &self,
            _: Release,
            progress: async_channel::Sender<Progress>,
        ) -> UpdateFuture<()> {
            let rx = self.step_rx.clone();
            Box::pin(async move {
                while let Ok(Some(value)) = rx.recv().await {
                    let _ = progress.send(value).await;
                }
                Err(UpdateError::Download)
            })
        }
    }

    let (step_tx, step_rx) = async_channel::unbounded();
    let windows_release = Release {
        version: "2.12.0".into(),
        notes: Some("Installer build".into()),
        pub_date: None,
        delivery: Delivery::Windows(
            serde_json::from_str(r#"{"url":"mock","signature":"mock"}"#).unwrap(),
        ),
    };
    let source = Arc::new(ScriptedInstall {
        release: windows_release,
        step_rx,
    });
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            update_source: Some(source),
            ..Default::default()
        },
    );
    assert!(cx.update(|window, cx| {
        harness.view.update(cx, |shell, cx| {
            shell.open_settings("about-updates", window, cx)
        })
    }));
    for _ in 0..4 {
        redraw(cx);
    }
    cx.simulate_accessibility_activation();
    redraw(cx);

    click_on(cx, "settings-check-update");
    wait(cx, "settings-install-update");
    click_on(cx, "settings-install-update");
    wait(cx, "update-progress");

    // Unknown total: shows downloading text status without a determinate progress bar,
    // and disables Check for updates while busy.
    step_tx
        .send_blocking(Some(Progress {
            downloaded: 512 * 1024,
            total: None,
        }))
        .unwrap();
    redraw(cx);
    assert!(shown(cx, "update-progress"));
    assert!(
        !shown(cx, "settings-update-progress"),
        "unknown total must not draw a determinate progress bar"
    );
    let tree_json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("a11y tree active");
    let tree: serde_json::Value = serde_json::from_str(&tree_json).unwrap();
    let check_btn = tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .find(|node| node["aria"]["label"].as_str() == Some("Check for updates"))
        .expect("Check for updates a11y node");
    let check_clickable = check_btn["aria"]["on_action"]
        .as_array()
        .is_some_and(|actions| actions.iter().any(|a| a.as_str() == Some("Click")));
    assert!(
        !check_clickable,
        "Check for updates must be disabled while downloading"
    );

    // Known total: shows both downloading status and determinate ProgressBar.
    step_tx
        .send_blocking(Some(Progress {
            downloaded: 1024 * 1024,
            total: Some(4 * 1024 * 1024),
        }))
        .unwrap();
    wait(cx, "settings-update-progress");
    assert!(shown(cx, "update-progress"));

    // Download failure: shows alert error and hides primary install button.
    step_tx.send_blocking(None).unwrap();
    wait(cx, "settings-update-error");
    assert!(!shown(cx, "settings-install-update"));
}

#[gpui::test]
fn general_appearance_external_links_and_font_reset_controls_follow_button_hierarchy(
    cx: &mut TestAppContext,
) {
    let _lang = lang_read();
    let (harness, cx) = mount_shell(cx, Platforms::default());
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
    cx.simulate_accessibility_activation();
    redraw(cx);

    let read_a11y = |cx: &mut VisualTestContext| {
        let json = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .expect("a11y tree active");
        serde_json::from_str::<serde_json::Value>(&json).unwrap()
    };
    let find_node = |tree: &serde_json::Value, label: &str| {
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|node| node["aria"]["label"].as_str() == Some(label))
            .cloned()
            .unwrap_or_else(|| panic!("missing a11y node for {label:?}"))
    };
    let has_click = |node: &serde_json::Value| {
        node["aria"]["on_action"]
            .as_array()
            .is_some_and(|actions| actions.iter().any(|a| a.as_str() == Some("Click")))
    };

    // Both About external links expose Role::Link and PointingHand cursor.
    let tree = read_a11y(cx);
    assert_eq!(find_node(&tree, "Open on GitHub")["aria"]["role"], "Link");
    assert_eq!(find_node(&tree, "Open releases")["aria"]["role"], "Link");

    // Font reset buttons start disabled (no Click action) with default Arrow cursor.
    let family_reset = find_node(&tree, "Use system font");
    let fallback_reset = find_node(&tree, "Clear fallback");
    assert_eq!(family_reset["aria"]["role"], "Button");
    assert_eq!(fallback_reset["aria"]["role"], "Button");
    assert!(
        !has_click(&family_reset),
        "Use system font must be disabled when system default is active"
    );
    assert!(
        !has_click(&fallback_reset),
        "Clear fallback must be disabled when no fallback font is set"
    );

    // Resize tall enough that both Appearance and About controls are visible in viewport.
    cx.simulate_resize(gpui::size(px(1920.), px(1200.)));
    for _ in 0..4 {
        redraw(cx);
    }

    for selector in ["settings-open-repository", "settings-open-releases"] {
        let center = bounds(cx, selector).center();
        assert_eq!(
            hovered_cursor(cx, center).as_deref(),
            Some("PointingHand"),
            "{selector} must show PointingHand cursor"
        );
    }
    for selector in ["settings-font-family-reset", "settings-font-fallback-reset"] {
        let center = bounds(cx, selector).center();
        let cursor = hovered_cursor(cx, center);
        assert!(
            matches!(cursor.as_deref(), None | Some("Arrow")),
            "{selector} must keep default Arrow cursor, got {cursor:?}"
        );
    }

    // Clicking Open on GitHub opens the repository URL.
    click_on(cx, "settings-open-repository");
    assert_eq!(
        cx.opened_url().as_deref(),
        Some(skillport_desktop::updater::REPO_URL)
    );

    // Selecting a primary and fallback font enables both reset buttons.
    click_on(cx, "settings-font-family");
    cx.simulate_input("Microsoft YaHei");
    redraw(cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();

    click_on(cx, "settings-font-fallback");
    cx.simulate_input("SimSun");
    redraw(cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    redraw(cx);

    let tree = read_a11y(cx);
    assert!(
        has_click(&find_node(&tree, "Use system font")),
        "Use system font must become interactive after selecting a font"
    );
    assert!(
        has_click(&find_node(&tree, "Clear fallback")),
        "Clear fallback must become interactive after selecting a fallback"
    );
    for selector in ["settings-font-family-reset", "settings-font-fallback-reset"] {
        let center = bounds(cx, selector).center();
        let cursor = hovered_cursor(cx, center);
        assert!(
            matches!(cursor.as_deref(), None | Some("Arrow")),
            "enabled {selector} must still keep default Arrow cursor, got {cursor:?}"
        );
    }
}

#[gpui::test]
fn skills_platforms_bilingual_visible_names_and_breadcrumbs(cx: &mut TestAppContext) {
    let _lang = lang_write();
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
    let _lang = lang_read();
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

#[gpui::test]
fn cross_window_sole_3px_accent_bar_on_settings_direct_and_via_ballast(cx: &mut TestAppContext) {
    let _lang = lang_read();
    use skillport_desktop::updater::{Delivery, Release};

    let release = Release {
        version: "2.15.0".into(),
        notes: None,
        pub_date: None,
        delivery: Delivery::DownloadPage,
    };
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            updates: vec![Ok(Some(release))],
            ..ShellOptions::default()
        },
    );
    let all_indicators: [(&str, &str); 16] = [
        ("nav-dashboard", "nav-dashboard-indicator"),
        ("nav-central", "nav-central-indicator"),
        ("nav-collections", "nav-collections-indicator"),
        ("nav-marketplace", "nav-marketplace-indicator"),
        ("nav-skills-cli", "nav-skills-cli-indicator"),
        ("nav-obsidian", "nav-obsidian-indicator"),
        ("nav-rules", "nav-rules-indicator"),
        ("nav-usage", "nav-usage-indicator"),
        ("nav-skill-audit", "nav-skill-audit-indicator"),
        ("nav-logs", "nav-logs-indicator"),
        ("nav-settings", "nav-settings-indicator"),
        (
            "platform-universal-agents",
            "platform-universal-agents-indicator",
        ),
        ("platform-claude-code", "platform-claude-code-indicator"),
        ("platform-kiro", "platform-kiro-indicator"),
        ("project-alpha", "project-alpha-indicator"),
        ("project-beta", "project-beta-indicator"),
    ];

    let assert_sole_settings_3px_bar = |cx: &mut VisualTestContext, phase: &str| {
        redraw(cx);
        assert_eq!(
            cx.update(|_, cx| harness.view.read(cx).route().clone()),
            Route::Settings,
            "expected Route::Settings during {phase}"
        );
        let mut active = Vec::new();
        for (entry, selector) in all_indicators {
            if let Some(rect) = cx.debug_bounds(selector) {
                assert_eq!(
                    rect.size.width,
                    token_size::SELECTION_BAR,
                    "{selector} width during {phase}"
                );
                active.push(entry);
            }
        }
        assert_eq!(
            active,
            ["nav-settings"],
            "global main sidebar must own the sole 3 px left accent bar during {phase}"
        );
        assert!(
            cx.debug_bounds("settings-rail").is_none(),
            "no nested settings rail during {phase}"
        );
        assert!(
            cx.debug_bounds("sidebar-ballast-selection").is_none(),
            "Ballast never renders a 3 px left bar during {phase}"
        );
        for tab_indicator in [
            "settings-tabs-0-indicator",
            "settings-tabs-1-indicator",
            "settings-tabs-2-indicator",
        ] {
            assert!(
                cx.debug_bounds(tab_indicator).is_none(),
                "Settings tabs must not draw a 3 px left bar ({tab_indicator}) during {phase}"
            );
        }
    };

    // 1. Direct navigation via sidebar Settings row + across all 3 tabs.
    click_on(cx, "nav-settings");
    assert_sole_settings_3px_bar(cx, "direct click Tab 1");
    click_on(cx, TAB_SKILLS);
    assert_sole_settings_3px_bar(cx, "direct click Tab 2");
    click_on(cx, TAB_CONNECTIONS);
    assert_sole_settings_3px_bar(cx, "direct click Tab 3");

    // 2. Navigate away to Dashboard, then click idle Sidebar Ballast -> Route::Settings.
    click_on(cx, "nav-dashboard");
    assert_eq!(
        cx.update(|_, cx| harness.view.read(cx).route().clone()),
        Route::Dashboard
    );
    click_on(cx, "sidebar-ballast");
    assert_sole_settings_3px_bar(cx, "Ballast idle click");

    // 3. Navigate to Central, trigger Available update, click Ballast -> Route::Settings.
    click_on(cx, "nav-central");
    harness.updates.update(cx, |m, cx| m.check(cx));
    support::shell::settle(cx, |cx| {
        matches!(
            harness.updates.read(cx).state(),
            skillport_desktop::models::app_update::State::Available(_)
        )
    });
    click_on(cx, "sidebar-ballast");
    assert_sole_settings_3px_bar(cx, "Ballast update-available click");

    // 4. Collapsed 52 px icon rail still preserves the sole 3 px left accent bar on nav-settings.
    press(cx, "ctrl-b");
    assert_sole_settings_3px_bar(cx, "52 px collapsed rail on Settings");
    press(cx, "ctrl-b");
}

#[gpui::test]
fn keyboard_a11y_ballast_expanders_dialogs_external_links_and_all_settings_switches(
    cx: &mut TestAppContext,
) {
    let _lang = lang_read();
    use skillport_core::db::ScanDirectory;
    use skillport_core::services::agents::AgentWithStatus;
    use skillport_core::services::ai_provider::AiApiKeyState;
    use skillport_core::services::github_import::GitHubPatState;
    use skillport_desktop::models::core_future::CoreFuture;
    use skillport_desktop::models::platforms::{PlatformSnapshot, PlatformSource};
    use std::collections::HashMap;
    use std::sync::Mutex;
    use support::ui::{accessible_tree, modal_ids};

    struct LanguageReset;
    impl Drop for LanguageReset {
        fn drop(&mut self) {
            skillport_desktop::i18n::set_language(Language::En);
        }
    }
    let _reset = LanguageReset;

    struct DualCategoryPlatforms {
        settings_map: Arc<Mutex<HashMap<String, String>>>,
    }
    impl PlatformSource for DualCategoryPlatforms {
        fn snapshot(&self) -> CoreFuture<PlatformSnapshot> {
            let visibility = self
                .settings_map
                .lock()
                .unwrap()
                .get("platform_category_visibility")
                .cloned();
            Box::pin(async move {
                let mut snap = Platforms::default().snapshot().await?;
                snap.visibility = visibility;
                snap.agents.push(AgentWithStatus {
                    id: "openclaw".into(),
                    display_name: "OpenClaw".into(),
                    category: "lobster".into(),
                    global_skills_dir: "C:/fixture/openclaw".into(),
                    project_skills_dir: None,
                    icon_name: None,
                    is_detected: true,
                    is_builtin: true,
                    is_enabled: true,
                });
                Ok(snap)
            })
        }

        fn scan(&self) -> CoreFuture<()> {
            Box::pin(async { Ok(()) })
        }
    }

    struct SwitchRecordingSource {
        scan_active: Mutex<bool>,
        scan_toggles: Mutex<Vec<(String, bool)>>,
        settings_map: Arc<Mutex<HashMap<String, String>>>,
    }

    impl SettingsDataSource for SwitchRecordingSource {
        fn settings(&self, keys: Vec<String>) -> CoreFuture<HashMap<String, Option<String>>> {
            let map = self.settings_map.lock().unwrap().clone();
            Box::pin(async move {
                Ok(keys
                    .into_iter()
                    .map(|k| {
                        let v = map.get(&k).cloned();
                        (k, v)
                    })
                    .collect())
            })
        }
        fn set_settings(&self, writes: HashMap<String, String>) -> CoreFuture<()> {
            let mut map = self.settings_map.lock().unwrap();
            for (k, v) in writes {
                map.insert(k, v);
            }
            Box::pin(async { Ok(()) })
        }
        fn scan_directories(&self) -> CoreFuture<Vec<ScanDirectory>> {
            let active = *self.scan_active.lock().unwrap();
            Box::pin(async move {
                Ok(vec![ScanDirectory {
                    id: 10,
                    path: "D:/workspace/skills".into(),
                    label: None,
                    is_active: active,
                    is_builtin: false,
                    added_at: "2026-01-02T00:00:00Z".into(),
                }])
            })
        }
        fn add_scan_directory(&self, _: String) -> CoreFuture<ScanDirectory> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn remove_scan_directory(&self, _: String) -> CoreFuture<()> {
            Box::pin(async { Ok(()) })
        }
        fn set_scan_directory_active(&self, path: String, active: bool) -> CoreFuture<()> {
            *self.scan_active.lock().unwrap() = active;
            self.scan_toggles.lock().unwrap().push((path, active));
            Box::pin(async { Ok(()) })
        }
        fn github_pat(&self) -> CoreFuture<GitHubPatState> {
            Box::pin(async {
                Ok(GitHubPatState {
                    configured: false,
                    storage_state: skillport_core::secrets::SecretStorageState::Missing,
                    error: None,
                })
            })
        }
        fn set_github_pat(&self, _: String) -> CoreFuture<GitHubPatState> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn clear_github_pat(&self) -> CoreFuture<GitHubPatState> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn test_github_pat(
            &self,
        ) -> CoreFuture<skillport_core::services::github_import::GitHubPatTestResult> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn ai_key(&self, provider: String) -> CoreFuture<AiApiKeyState> {
            Box::pin(async move {
                Ok(AiApiKeyState {
                    provider,
                    configured: false,
                    storage_state: skillport_core::secrets::SecretStorageState::Missing,
                    fingerprint: None,
                    error: None,
                })
            })
        }
        fn set_ai_key(&self, _: String, _: String) -> CoreFuture<AiApiKeyState> {
            Box::pin(async { Err(mock_err("unused")) })
        }
        fn clear_ai_key(&self, _: String) -> CoreFuture<AiApiKeyState> {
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
        fn remove_platform(&self, _: String) -> CoreFuture<()> {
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

    let shared_settings = Arc::new(Mutex::new(HashMap::from([
        ("ai_provider".to_string(), "deepseek".to_string()),
        ("ai_tag_stop_on_rate_limit".to_string(), "false".to_string()),
    ])));
    let source = Arc::new(SwitchRecordingSource {
        scan_active: Mutex::new(true),
        scan_toggles: Mutex::new(Vec::new()),
        settings_map: shared_settings.clone(),
    });
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            settings_source: Some(source.clone()),
            platform_source: Some(Arc::new(DualCategoryPlatforms {
                settings_map: shared_settings,
            })),
            ..ShellOptions::default()
        },
    );
    cx.update(|_, cx| skillport_desktop::i18n::switch_language(Language::En, cx));
    cx.simulate_resize(gpui::size(px(1440.), px(1200.)));
    cx.simulate_accessibility_activation();
    redraw(cx);

    let read_tree = |cx: &mut VisualTestContext| {
        redraw(cx);
        let json = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .expect("a11y tree active");
        accessible_tree(&json)
    };
    let focused_label = |cx: &mut VisualTestContext| -> Option<String> {
        let tree = read_tree(cx);
        let id = tree["gpui_focus"].as_str()?;
        tree["nodes"][id]["aria"]["label"]
            .as_str()
            .map(ToOwned::to_owned)
    };
    let tab_to = |cx: &mut VisualTestContext, needle: &str| {
        let mut seen = Vec::new();
        for _ in 0..80 {
            press(cx, "tab");
            let label = focused_label(cx).unwrap_or_default();
            if label.contains(needle) {
                assert!(
                    cx.update(|window, _| window.last_input_was_keyboard()),
                    "keyboard focus ring must engage immediately with zero animation delay on {needle}"
                );
                return;
            }
            seen.push(label);
        }
        panic!("Tab did not reach {needle:?}; saw {seen:?}");
    };
    let find_node = |tree: &serde_json::Value, label: &str| {
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|n| n["aria"]["label"].as_str() == Some(label))
            .cloned()
            .unwrap_or_else(|| panic!("missing a11y node {label:?}"))
    };
    let has_click = |node: &serde_json::Value| {
        node["aria"]["on_action"]
            .as_array()
            .is_some_and(|a| a.iter().any(|v| v.as_str() == Some("Click")))
    };

    // 1. Sidebar Ballast keyboard activation (Enter / Space) from Dashboard -> Settings.
    click_on(cx, "nav-dashboard");
    assert_eq!(
        cx.update(|_, cx| harness.view.read(cx).route().clone()),
        Route::Dashboard
    );
    tab_to(cx, "Local");
    press(cx, "enter");
    redraw(cx);
    assert_eq!(
        cx.update(|_, cx| harness.view.read(cx).route().clone()),
        Route::Settings,
        "Enter on focused Sidebar Ballast must navigate to Route::Settings"
    );

    click_on(cx, "nav-dashboard");
    tab_to(cx, "Local");
    press(cx, "space");
    redraw(cx);
    assert_eq!(
        cx.update(|_, cx| harness.view.read(cx).route().clone()),
        Route::Settings,
        "Space on focused Sidebar Ballast must navigate to Route::Settings"
    );

    // 2. Tabs keyboard navigation (Right / Left / End / Home) + Expander Space/Enter toggle.
    click_on(cx, TAB_GENERAL);
    press(cx, "right");
    assert_eq!(category(&harness, cx), Category::SkillsPlatforms);
    press(cx, "end");
    assert_eq!(category(&harness, cx), Category::ConnectionsIntegrations);
    press(cx, "home");
    assert_eq!(category(&harness, cx), Category::GeneralAppearance);

    tab_to(cx, "Material: Mica");
    tab_to(cx, "Fonts");
    let before = find_node(&read_tree(cx), "Fonts, expanded");
    assert_eq!(before["aria"]["expanded"], serde_json::json!(true));
    press(cx, "space");
    let after_collapse = find_node(&read_tree(cx), "Fonts, collapsed");
    assert_eq!(after_collapse["aria"]["expanded"], serde_json::json!(false));
    press(cx, "enter");
    let after_expand = find_node(&read_tree(cx), "Fonts, expanded");
    assert_eq!(after_expand["aria"]["expanded"], serde_json::json!(true));

    // 3. ExternalLink keyboard activation on Tab 1 (Open releases).
    tab_to(cx, "Open releases");
    let releases_node = find_node(&read_tree(cx), "Open releases");
    assert_eq!(releases_node["aria"]["role"], "Link");
    press(cx, "enter");
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://github.com/bahayonghang/skillsport/releases")
    );

    // 4. Tab 2: Dialog Esc restore + Scan directory Switch + Platform category mutual-exclusion Switch.
    click_on(cx, TAB_SKILLS);
    wait(cx, "setting-directory-10");
    wait(cx, "visibility-openclaw");

    // Open Add Scan Directory dialog via keyboard, press Esc -> dialog closes and restores focus.
    click_on(cx, "settings-add-directory");
    assert_eq!(modal_ids(cx), ["settings-add-directory"]);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // Switch family 2: Scan directory Switch (Space -> false, Enter -> true).
    let scan_node = find_node(&read_tree(cx), "D:/workspace/skills");
    assert_eq!(scan_node["aria"]["role"], "Switch");
    assert_eq!(scan_node["aria"]["toggled"], "True");
    tab_to(cx, "D:/workspace/skills");
    press(cx, "space");
    support::shell::settle(cx, |_| !*source.scan_active.lock().unwrap());
    assert_eq!(
        find_node(&read_tree(cx), "D:/workspace/skills")["aria"]["toggled"],
        "False"
    );
    press(cx, "enter");
    support::shell::settle(cx, |_| *source.scan_active.lock().unwrap());
    assert_eq!(
        find_node(&read_tree(cx), "D:/workspace/skills")["aria"]["toggled"],
        "True"
    );
    assert_eq!(
        *source.scan_toggles.lock().unwrap(),
        vec![
            ("D:/workspace/skills".to_string(), false),
            ("D:/workspace/skills".to_string(), true),
        ]
    );

    // Switch family 1: Platform category visibility mutual-exclusion constraint.
    let coding_label = "Toggle visibility for the Coding group";
    let lobster_label = "Toggle visibility for the Lobster group";
    let tree = read_tree(cx);
    let coding_before = find_node(&tree, coding_label);
    let lobster_before = find_node(&tree, lobster_label);
    assert_eq!(coding_before["aria"]["role"], "Switch");
    assert_eq!(lobster_before["aria"]["role"], "Switch");
    assert_eq!(coding_before["aria"]["toggled"], "True");
    assert_eq!(lobster_before["aria"]["toggled"], "True");
    assert!(has_click(&coding_before));
    assert!(has_click(&lobster_before));

    // Toggle Lobster OFF with Space -> Coding becomes disabled (mutual exclusion: last visible category).
    tab_to(cx, lobster_label);
    press(cx, "space");
    support::shell::settle(cx, |cx| !harness.platforms.read(cx).visibility().lobster);
    let tree = read_tree(cx);
    let lobster_off = find_node(&tree, lobster_label);
    let coding_locked = find_node(&tree, coding_label);
    assert_eq!(lobster_off["aria"]["toggled"], "False");
    assert_eq!(coding_locked["aria"]["toggled"], "True");
    assert!(
        !has_click(&coding_locked),
        "last visible platform category switch must be disabled (mutual exclusion): {coding_locked:?}"
    );
    // Re-enable Lobster with Enter -> Coding becomes interactive again.
    tab_to(cx, lobster_label);
    press(cx, "enter");
    support::shell::settle(cx, |cx| harness.platforms.read(cx).visibility().lobster);
    let tree = read_tree(cx);
    assert_eq!(find_node(&tree, lobster_label)["aria"]["toggled"], "True");
    assert!(has_click(&find_node(&tree, coding_label)));

    // 5. Tab 3: ExternalLink (Get key) + Switch family 3 (AI tag rate-limit stop_on_rate_limit).
    click_on(cx, TAB_CONNECTIONS);
    wait(cx, "ai-get-key");
    wait(cx, "setting-ai-pace");

    let get_key = find_node(&read_tree(cx), "Get key");
    assert_eq!(get_key["aria"]["role"], "Link");
    tab_to(cx, "Get key");
    press(cx, "enter");
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://platform.deepseek.com/api_keys")
    );

    let ai_stop_label = "AI Tag stop on 429";
    let ai_before = find_node(&read_tree(cx), ai_stop_label);
    assert_eq!(ai_before["aria"]["role"], "Switch");
    assert_eq!(ai_before["aria"]["toggled"], "False");
    tab_to(cx, ai_stop_label);
    press(cx, "space");
    support::shell::settle(cx, |_| {
        source
            .settings_map
            .lock()
            .unwrap()
            .get("ai_tag_stop_on_rate_limit")
            .map(String::as_str)
            == Some("true")
    });
    assert_eq!(
        find_node(&read_tree(cx), ai_stop_label)["aria"]["toggled"],
        "True"
    );
    press(cx, "enter");
    support::shell::settle(cx, |_| {
        source
            .settings_map
            .lock()
            .unwrap()
            .get("ai_tag_stop_on_rate_limit")
            .map(String::as_str)
            == Some("false")
    });
    assert_eq!(
        find_node(&read_tree(cx), ai_stop_label)["aria"]["toggled"],
        "False"
    );
}
