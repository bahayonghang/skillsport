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
    assert_eq!(category(&harness, cx), Category::About);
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
    assert_eq!(category(&harness, cx), Category::About);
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
    click_on(cx, "settings-nav-skill-sources");
    assert!(shown(cx, "setting-scan-directories"));
    assert!(shown(cx, "setting-central-update-check-mode"));
}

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
    click_on(cx, "settings-nav-connections");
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
    click_on(cx, "settings-nav-platforms");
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
    assert_eq!(category(&harness, cx), Category::Integrations);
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
