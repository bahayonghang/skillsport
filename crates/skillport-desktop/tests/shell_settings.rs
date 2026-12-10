//! The Settings page in the shell (W2-17): the category rail, persisted
//! whole-row expanders, search that jumps into an expander and highlights,
//! and appearance choices that apply at once.

mod support;

use std::time::Duration;

use gpui::{px, TestAppContext, VisualTestContext};
use skillport_desktop::i18n::Language;
use skillport_desktop::models::appearance::ThemePreference;
use skillport_desktop::platform::material::{Backdrop, BackdropPreference, HostOs};
use skillport_desktop::platform::SystemSettings;
use skillport_desktop::shell::route::Route;
use skillport_desktop::shell::settings::HIGHLIGHT;
use skillport_desktop::theme::tokens::Mode;
use skillport_desktop::theme::Appearance;
use skillport_desktop::views::settings::Category;
use support::shell::{mount_shell, mount_shell_with, Harness, Platforms, ShellOptions};
use support::ui::{bounds, click, press, redraw};

const COLLAPSED: &str = "settings_sections_collapsed_v2";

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
fn the_rail_switches_categories(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open(&harness, cx);
    assert_eq!(category(&harness, cx), Category::Appearance);
    assert_eq!(bounds(cx, "settings-rail").size.width, px(232.));
    assert!(shown(cx, "setting-theme"));
    assert!(bounds(cx, "setting-theme").size.height >= px(64.));

    click_on(cx, "settings-nav-about");
    assert_eq!(category(&harness, cx), Category::About);
    assert!(shown(cx, "setting-about") && !shown(cx, "setting-theme"));

    click_on(cx, "settings-nav-appearance");
    assert_eq!(category(&harness, cx), Category::Appearance);
    assert!(shown(cx, "setting-theme") && !shown(cx, "setting-about"));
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

    // Leaving and coming back keeps it closed.
    click_on(cx, "settings-nav-about");
    click_on(cx, "settings-nav-appearance");
    assert!(!shown(cx, "setting-backdrop"));

    click_on(cx, "setting-appearance-material-toggle");
    assert!(shown(cx, "setting-backdrop"));
    cx.run_until_parked();
    let saved = writes(&harness, COLLAPSED);
    assert_eq!(saved.len(), 1);
    assert!(!saved[0].contains("appearance-material"), "{saved:?}");
}

// ── Search ──────────────────────────────────────────────────────────

#[gpui::test]
fn search_jumps_into_a_collapsed_expander_and_highlights_the_row(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open(&harness, cx);
    click_on(cx, "setting-appearance-material-toggle");
    click_on(cx, "settings-nav-about");
    cx.run_until_parked();
    harness.store.take();

    click_on(cx, "settings-search");
    cx.simulate_input("mica alt");
    assert!(shown(cx, "settings-result-backdrop"));
    assert!(!shown(cx, "setting-about"), "results replace the category");

    press(cx, "enter");
    assert_eq!(category(&harness, cx), Category::Appearance);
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
    assert_eq!(category(&harness, cx), Category::About);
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
