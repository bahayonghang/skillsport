//! Adaptive wide-screen Settings layout and 3-tab skeleton (`#192`).

mod support;

use std::sync::RwLock;
use std::time::Duration;

use gpui::{px, size, Bounds, Pixels, TestAppContext, VisualTestContext};
use skillport_desktop::i18n::Language;
use skillport_desktop::shell::route::Route;
use skillport_desktop::shell::settings::HIGHLIGHT;
use skillport_desktop::theme::tokens::size as token_size;
use skillport_desktop::theme::typography::{FontPreference, FontScale};
use skillport_desktop::updater::{Delivery, Release};
use skillport_desktop::views::settings::Category;
use support::shell::{mount_shell, mount_shell_with, Harness, Platforms, ShellOptions};
use support::ui::{bounds, click, press, redraw};

static GLOBAL_UI_LOCK: RwLock<()> = RwLock::new(());

fn apply_font_scale(harness: &Harness, cx: &mut VisualTestContext, percent: u16) {
    let scale = FontScale::from_percent(percent).unwrap();
    harness
        .settings
        .update(cx, |s, cx| s.set_font_scale(scale, cx));
    cx.update(|_, cx| {
        skillport_desktop::theme::set_font_preference(
            FontPreference {
                scale,
                ..FontPreference::default()
            },
            cx,
        );
    });
    cx.run_until_parked();
    for _ in 0..3 {
        redraw(cx);
    }
}

struct ResetFontScale;
impl Drop for ResetFontScale {
    fn drop(&mut self) {
        skillport_desktop::i18n::set_language(Language::En);
    }
}

const TAB_GENERAL: &str = "settings-tabs-0";
const TAB_SKILLS: &str = "settings-tabs-1";
const TAB_CONNECTIONS: &str = "settings-tabs-2";

fn open_settings(harness: &Harness, cx: &mut VisualTestContext) {
    harness
        .view
        .update(cx, |shell, cx| shell.navigate(Route::Settings, cx));
    redraw(cx);
}

fn resize_and_settle(cx: &mut VisualTestContext, width: f32, height: f32) {
    cx.simulate_resize(size(px(width), px(height)));
    // Allow page width probe -> cx.notify() -> SettingCard width probes -> re-layout.
    for _ in 0..4 {
        redraw(cx);
    }
}

fn assert_within_x(inner: Bounds<Pixels>, outer: Bounds<Pixels>, label: &str) {
    assert!(
        inner.origin.x >= outer.origin.x - px(1.) && inner.right() <= outer.right() + px(1.),
        "{label} overflows horizontally: inner={inner:?}, outer={outer:?}"
    );
}

fn click_on(cx: &mut VisualTestContext, selector: &'static str) {
    let center = bounds(cx, selector).center();
    click(cx, center.x, center.y);
    for _ in 0..3 {
        redraw(cx);
    }
}

fn install_settings(harness: &Harness) {
    let core = harness.settings_core.clone();
    skillport_core::runtime::spawn(async move {
        let db = skillport_core::test_support::mem_pool_single_conn().await;
        core.install(skillport_core::test_support::app_state(db));
    })
    .detach();
}

fn wait_for(cx: &mut VisualTestContext, selector: &'static str) {
    for _ in 0..400 {
        redraw(cx);
        if cx.debug_bounds(selector).is_some() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
        cx.run_until_parked();
    }
    panic!("missing {selector}");
}

fn assert_centered_1120_frame(
    cx: &mut VisualTestContext,
    card_selector: &'static str,
    label: &str,
) {
    let page = bounds(cx, "settings-page");
    let header = bounds(cx, "settings-header");
    let tabs_bar = bounds(cx, "settings-tabs-bar");
    let detail = bounds(cx, "settings-detail");
    let column = bounds(cx, "settings-detail-column");
    let search = bounds(cx, "settings-search");
    let card = bounds(cx, card_selector);

    assert!(
        (detail.origin.x - page.origin.x).abs() <= px(1.)
            && (detail.size.width - page.size.width).abs() <= px(1.),
        "{label}: settings-detail scroll viewport must span full canvas width: detail={detail:?}, page={page:?}"
    );
    for (name, frame) in [
        ("settings-header", header),
        ("settings-tabs-bar", tabs_bar),
        ("settings-detail-column", column),
    ] {
        assert!(
            (frame.size.width - px(1120.)).abs() <= px(1.),
            "{label}: {name} outer frame must cap at 1120 px, got {:?}",
            frame.size.width
        );
        let expected_left = page.origin.x + (page.size.width - frame.size.width) / 2.;
        assert!(
            (frame.origin.x - expected_left).abs() <= px(2.),
            "{label}: {name} must be centered horizontally: frame={frame:?}, page={page:?}"
        );
    }
    assert!(
        (card.size.width - px(1072.)).abs() <= px(1.),
        "{label}: full-width card {card_selector} must be 1072 px wide: card={card:?}"
    );
    assert!(
        (search.right() - card.right()).abs() <= px(2.),
        "{label}: Search settings right edge must align with {card_selector} right edge (<= 2 px): search={search:?}, card={card:?}"
    );
}

#[gpui::test]
fn centered_1120px_outer_frame_and_header_tabs_adapt_across_viewports(cx: &mut TestAppContext) {
    let _guard = GLOBAL_UI_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open_settings(&harness, cx);

    // 760 px narrow viewport: no inner settings-rail, fills full width with zero side gutter.
    resize_and_settle(cx, 760., 800.);
    assert!(cx.debug_bounds("settings-rail").is_none());
    let detail = bounds(cx, "settings-detail");
    let column = bounds(cx, "settings-detail-column");
    assert!(
        (column.origin.x - detail.origin.x).abs() <= px(1.),
        "narrow detail column must fill full width: col={column:?}, detail={detail:?}"
    );
    assert!(
        (column.size.width - detail.size.width).abs() <= px(2.),
        "narrow viewport should have zero wasted side gutter: col={column:?}, detail={detail:?}"
    );
    assert_within_x(column, detail, "narrow detail column");
    assert_within_x(bounds(cx, "setting-theme"), detail, "narrow theme card");

    // Very narrow viewport (380 px; 52 px sidebar -> 328 px settings page):
    // header search stacks below title and tabs wrap cleanly with zero horizontal overflow.
    resize_and_settle(cx, 380., 800.);
    let page = bounds(cx, "settings-page");
    let title = bounds(cx, "page-header-title");
    let search = bounds(cx, "settings-search");
    let tabs_bar = bounds(cx, "settings-tabs-bar");
    assert!(
        search.origin.y >= title.bottom() - px(1.),
        "narrow header must stack search below title: title={title:?}, search={search:?}"
    );
    assert_within_x(search, page, "stacked narrow search");
    assert_within_x(tabs_bar, page, "wrapped narrow tabs bar");
    assert!(
        tabs_bar.size.height > px(44.),
        "narrow tabs bar should wrap and grow beyond 44 px: tabs_bar={tabs_bar:?}"
    );

    // 1024 px viewport: fills available width (< 1120 px) with zero wasted side gutter.
    resize_and_settle(cx, 1024., 800.);
    let detail = bounds(cx, "settings-detail");
    let column = bounds(cx, "settings-detail-column");
    assert!(
        (column.origin.x - detail.origin.x).abs() <= px(1.)
            && (column.size.width - detail.size.width).abs() <= px(2.),
        "1024 viewport should fill available width without side gutter: col={column:?}, detail={detail:?}"
    );

    // 1280 px viewport: single-row header, fills available width (< 1120 px with sidebar).
    resize_and_settle(cx, 1280., 800.);
    assert!(cx.debug_bounds("settings-rail").is_none());
    let search = bounds(cx, "settings-search");
    let title = bounds(cx, "page-header-title");
    assert!(
        search.origin.x >= title.right()
            && search.size.width >= px(260.)
            && search.size.width <= px(320.),
        "1280 header search stays single-row 260-320 px: title={title:?}, search={search:?}"
    );
    let detail = bounds(cx, "settings-detail");
    let column = bounds(cx, "settings-detail-column");
    assert!(
        (column.origin.x - detail.origin.x).abs() <= px(1.),
        "1280 detail column must fill full width: col={column:?}, detail={detail:?}"
    );
    assert!(
        (column.size.width - detail.size.width).abs() <= px(2.),
        "1280 viewport should fill available detail width without dead space: col={column:?}, detail={detail:?}"
    );

    // 1440 / 1536 / 1920 / 2560 px viewports: unified 1120 px centered outer frame
    // (1072 px full-width card inner width, <= 2 px search/card right alignment,
    // full-width settings-detail scroll viewport).
    for (w, h, label) in [
        (1440., 900., "1440x900"),
        (1536., 864., "1536x864"),
        (1920., 1080., "1920x1080"),
        (2560., 1440., "2560x1440"),
    ] {
        resize_and_settle(cx, w, h);
        assert!(cx.debug_bounds("settings-rail").is_none());
        assert_centered_1120_frame(cx, "setting-appearance-typography", label);
    }
}

#[gpui::test]
fn appearance_uses_two_column_grid_and_side_by_side_specimen_when_wide_and_folds_when_narrow(
    cx: &mut TestAppContext,
) {
    let _guard = GLOBAL_UI_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open_settings(&harness, cx);

    // Wide (1920x1080 -> detail 1280 px >= 1080 px): 2-column peer cards + side-by-side specimen.
    resize_and_settle(cx, 1920., 1080.);
    let detail = bounds(cx, "settings-detail");
    let theme = bounds(cx, "setting-theme");
    let language = bounds(cx, "setting-language");
    let scale = bounds(cx, "setting-font-scale");
    let material = bounds(cx, "setting-appearance-material");
    let family = bounds(cx, "setting-font-family");
    let fallback = bounds(cx, "setting-font-fallback");
    let specimen = bounds(cx, "setting-font-specimen");

    assert!(theme.size.height >= px(64.));
    assert!(language.size.height >= px(64.));
    assert!(
        (theme.origin.y - language.origin.y).abs() <= px(2.),
        "Theme and Language should sit on the same row when wide: theme={theme:?}, lang={language:?}"
    );
    assert!(
        theme.right() <= language.origin.x + px(1.),
        "Theme should sit left of Language: theme={theme:?}, lang={language:?}"
    );
    assert!(
        (theme.size.height - language.size.height).abs() <= px(2.),
        "Theme and Language peer cards should match height: theme={theme:?}, lang={language:?}"
    );
    assert!(
        (scale.origin.y - material.origin.y).abs() <= px(2.),
        "Text Size and Window Material should sit on the same row when wide: scale={scale:?}, material={material:?}"
    );
    assert!(
        scale.right() <= material.origin.x + px(1.),
        "Text Size should sit left of Window Material: scale={scale:?}, material={material:?}"
    );
    assert!(
        (scale.size.height - material.size.height).abs() <= px(2.),
        "Text Size and flattened Window Material must match height when wide: scale={scale:?}, material={material:?}"
    );
    assert!(
        cx.debug_bounds("setting-appearance-material-toggle")
            .is_none(),
        "Window Material must be flattened without a collapsible toggle"
    );
    assert!(
        specimen.origin.x >= family.right() - px(2.),
        "Specimen pane should sit beside font pickers when wide: family={family:?}, specimen={specimen:?}"
    );
    assert!(
        specimen.size.width >= px(280.) && specimen.size.width <= px(300.),
        "Wide live Specimen pane should be 280-300 px wide: specimen={specimen:?}"
    );
    assert!(
        specimen.origin.y < fallback.bottom(),
        "Specimen pane should align vertically beside font pickers: fallback={fallback:?}, specimen={specimen:?}"
    );
    assert_within_x(
        bounds(cx, "settings-font-specimen-ui"),
        specimen,
        "wide specimen ui",
    );
    assert_within_x(
        bounds(cx, "settings-font-specimen-code"),
        specimen,
        "wide specimen code",
    );
    for id in [
        "setting-theme",
        "setting-language",
        "setting-font-scale",
        "setting-appearance-material",
        "setting-font-family",
        "setting-font-fallback",
        "setting-font-specimen",
    ] {
        assert_within_x(bounds(cx, id), detail, id);
    }

    // Standard (1280x800 -> detail 816 px < 1080 px): folds smoothly back to single column.
    resize_and_settle(cx, 1280., 800.);
    let theme = bounds(cx, "setting-theme");
    let language = bounds(cx, "setting-language");
    let family = bounds(cx, "setting-font-family");
    let fallback = bounds(cx, "setting-font-fallback");
    let specimen = bounds(cx, "setting-font-specimen");
    assert!(
        language.origin.y >= theme.bottom() - px(1.),
        "Language should fold under Theme below 1080 px: theme={theme:?}, lang={language:?}"
    );
    assert!(
        specimen.origin.y >= fallback.bottom() - px(1.),
        "Specimen should fold under Fallback below 1080 px: fallback={fallback:?}, specimen={specimen:?}"
    );
    assert!(
        (family.origin.x - specimen.origin.x).abs() <= px(2.),
        "Stacked font rows should align horizontally: family={family:?}, specimen={specimen:?}"
    );

    // Narrow (760x800): single column, zero horizontal overflow.
    resize_and_settle(cx, 760., 800.);
    let detail = bounds(cx, "settings-detail");
    for id in [
        "setting-theme",
        "setting-language",
        "setting-font-scale",
        "setting-appearance-material",
        "setting-font-family",
        "setting-font-fallback",
        "setting-font-specimen",
    ] {
        assert_within_x(bounds(cx, id), detail, id);
    }
}

#[gpui::test]
fn three_merged_tabs_rebalance_on_wide_and_fold_cleanly_on_narrow(cx: &mut TestAppContext) {
    let _guard = GLOBAL_UI_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let release = Release {
        version: "2.10.0".into(),
        notes: Some("Layout polish release notes".into()),
        pub_date: Some("2026-12-01T10:00:00Z".into()),
        delivery: Delivery::DownloadPage,
    };
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            updates: vec![Ok(Some(release))],
            ..ShellOptions::default()
        },
    );
    install_settings(&harness);
    cx.update(|window, cx| window.simulate_next_frame(cx));
    wait_for(cx, "title-update");
    open_settings(&harness, cx);

    // Tab 1: General & Appearance (includes unwrapped About & Updates)
    resize_and_settle(cx, 1920., 1080.);
    wait_for(cx, "update-offer");
    assert!(
        cx.debug_bounds("setting-about-toggle").is_none(),
        "About must not be wrapped in a collapsible SettingExpander shell (#193)"
    );
    let detail = bounds(cx, "settings-detail");
    let about_header = bounds(cx, "setting-about");
    let version = bounds(cx, "setting-about-version");
    let onboarding = bounds(cx, "setting-about-onboarding");
    let data_dir = bounds(cx, "setting-about-data-dir");
    let repo = bounds(cx, "setting-about-repository");
    let updates = bounds(cx, "setting-about-updates");
    let offer = bounds(cx, "update-offer");
    assert!(
        version.origin.y >= about_header.bottom() - px(1.),
        "About section header should sit above Version card: header={about_header:?}, version={version:?}"
    );
    assert!(
        (version.origin.y - onboarding.origin.y).abs() <= px(2.)
            && onboarding.origin.x - version.right() >= px(8.)
            && (version.size.height - onboarding.size.height).abs() <= px(2.),
        "Version & Onboarding should pair as balanced 2-col cards when wide: version={version:?}, onboarding={onboarding:?}"
    );
    assert!(
        (data_dir.origin.y - repo.origin.y).abs() <= px(2.)
            && repo.origin.x - data_dir.right() >= px(8.)
            && (data_dir.size.height - repo.size.height).abs() <= px(2.),
        "Data folder & Repository should pair as balanced 2-col cards when wide: data_dir={data_dir:?}, repo={repo:?}"
    );
    assert!(
        updates.origin.y >= repo.bottom() - px(1.),
        "Updates card should sit below Data folder & Repository: repo={repo:?}, updates={updates:?}"
    );
    assert!(
        offer.size.height < px(30.),
        "update-offer must stay single-line (< 30 px): {offer:?}"
    );
    assert_within_x(updates, detail, "wide updates");

    resize_and_settle(cx, 760., 800.);
    let detail = bounds(cx, "settings-detail");
    let version = bounds(cx, "setting-about-version");
    let data_dir = bounds(cx, "setting-about-data-dir");
    let repo = bounds(cx, "setting-about-repository");
    assert!(
        data_dir.origin.y >= version.bottom() - px(1.)
            && repo.origin.y >= data_dir.bottom() - px(1.),
        "About should fold cleanly to 1 column when narrow"
    );
    assert_within_x(data_dir, detail, "narrow data_dir");
    assert_within_x(repo, detail, "narrow repo");

    // Tab 2: Skills & Platforms (Sources + Platforms)
    resize_and_settle(cx, 1920., 1080.);
    click_on(cx, TAB_SKILLS);
    wait_for(cx, "setting-scan-add");
    wait_for(cx, "visibility-cursor");
    let detail = bounds(cx, "settings-detail");
    let mode = bounds(cx, "setting-central-update-check-mode");
    let scan = bounds(cx, "setting-scan-directories");
    let wide_column = bounds(cx, "settings-detail-column");
    assert!(
        scan.origin.y >= mode.bottom() - px(1.),
        "Scan Directories must sit below Central update check mode when wide: mode={mode:?}, scan={scan:?}"
    );
    assert!(
        (mode.size.width - px(1072.)).abs() <= px(2.)
            && (scan.size.width - px(1072.)).abs() <= px(2.)
            && (scan.size.width - (wide_column.size.width - px(48.))).abs() <= px(2.),
        "Central update check mode and Scan Directories must span full 1072 px inner width: mode={mode:?}, scan={scan:?}, col={wide_column:?}"
    );
    assert_within_x(mode, detail, "wide update mode");
    assert_within_x(scan, detail, "wide scan-directories");
    assert_within_x(bounds(cx, "setting-scan-add"), detail, "wide scan-add");

    let codex = bounds(cx, "visibility-codex");
    let cursor = bounds(cx, "visibility-cursor");
    let claude = bounds(cx, "visibility-claude-code");
    let kiro = bounds(cx, "visibility-kiro");
    assert!(
        (codex.origin.y - cursor.origin.y).abs() <= px(2.)
            && codex.right() <= cursor.origin.x + px(1.),
        "Universal switches should sit side-by-side in 3-col grid when wide: codex={codex:?}, cursor={cursor:?}"
    );
    assert!(
        (claude.origin.y - kiro.origin.y).abs() <= px(2.)
            && claude.right() <= kiro.origin.x + px(1.),
        "Coding switches should sit side-by-side in 3-col grid when wide: claude={claude:?}, kiro={kiro:?}"
    );
    assert!(
        codex.size.width < detail.size.width * 0.4,
        "Wide 3-column cells should each be ~1/3 width, got {:?}",
        codex.size.width
    );
    assert_within_x(cursor, detail, "wide cursor switch");
    assert_within_x(kiro, detail, "wide kiro switch");

    resize_and_settle(cx, 1280., 800.);
    let codex = bounds(cx, "visibility-codex");
    let cursor = bounds(cx, "visibility-cursor");
    assert!(
        (codex.origin.y - cursor.origin.y).abs() <= px(2.)
            && codex.right() <= cursor.origin.x + px(1.),
        "Platform switches should stay 2-column at 1280 px (1048 px detail): codex={codex:?}, cursor={cursor:?}"
    );

    resize_and_settle(cx, 760., 800.);
    let detail = bounds(cx, "settings-detail");
    let mode = bounds(cx, "setting-central-update-check-mode");
    let scan = bounds(cx, "setting-scan-directories");
    assert!(
        scan.origin.y >= mode.bottom() - px(1.),
        "Scan Directories should fold under Update check mode when narrow: mode={mode:?}, scan={scan:?}"
    );
    assert_within_x(mode, detail, "narrow update mode");
    assert_within_x(scan, detail, "narrow scan-directories");
    assert_within_x(bounds(cx, "setting-scan-add"), detail, "narrow scan-add");
    let codex = bounds(cx, "visibility-codex");
    let cursor = bounds(cx, "visibility-cursor");
    let claude = bounds(cx, "visibility-claude-code");
    let kiro = bounds(cx, "visibility-kiro");
    assert!(
        cursor.origin.y >= codex.bottom() - px(1.) && kiro.origin.y >= claude.bottom() - px(1.),
        "Platform switches should fold to 1 column when narrow (528 px detail <= 760 px): codex={codex:?}, cursor={cursor:?}, claude={claude:?}, kiro={kiro:?}"
    );
    assert_within_x(claude, detail, "narrow claude switch");
    assert_within_x(codex, detail, "narrow codex switch");
    assert_within_x(cursor, detail, "narrow cursor switch");
    assert_within_x(kiro, detail, "narrow kiro switch");

    // Tab 3: Connections & Integrations (Targets + GitHub PAT + AI Provider)
    resize_and_settle(cx, 1920., 1080.);
    click_on(cx, TAB_CONNECTIONS);
    wait_for(cx, "setting-target-ssh");
    wait_for(cx, "setting-ai-select");
    let detail = bounds(cx, "settings-detail");
    assert!(
        cx.debug_bounds("setting-remote-targets-toggle").is_none(),
        "Targets must no longer render an outer collapsible expander toggle"
    );
    let targets_header = bounds(cx, "setting-remote-targets");
    let ssh = bounds(cx, "setting-target-ssh");
    let wsl = bounds(cx, "setting-target-wsl");
    let local = bounds(cx, "setting-target-local");
    let ubuntu = bounds(cx, "setting-target-wsl-ubuntu");
    assert_within_x(targets_header, detail, "wide targets header");
    assert!(
        ssh.origin.y >= targets_header.bottom() - px(1.),
        "Add SSH/WSL cards sit cleanly under the Targets section header: header={targets_header:?}, ssh={ssh:?}"
    );
    assert!(
        (ssh.origin.y - wsl.origin.y).abs() <= px(2.) && ssh.right() <= wsl.origin.x + px(1.),
        "Add SSH and Add WSL should pair side-by-side when wide: ssh={ssh:?}, wsl={wsl:?}"
    );
    assert!(
        (local.origin.y - ubuntu.origin.y).abs() <= px(2.)
            && local.right() <= ubuntu.origin.x + px(1.),
        "Target cards should pair side-by-side when wide: local={local:?}, ubuntu={ubuntu:?}"
    );
    assert!(
        (local.size.height - ubuntu.size.height).abs() <= px(2.),
        "Paired target cards should match height when wide: local={local:?}, ubuntu={ubuntu:?}"
    );
    assert_within_x(bounds(cx, "setting-target-sync"), detail, "wide sync card");

    let ai_select = bounds(cx, "setting-ai-select");
    let ai_region = bounds(cx, "setting-ai-region");
    let ai_model = bounds(cx, "setting-ai-model");
    let ai_protocol = bounds(cx, "setting-ai-protocol");
    assert!(
        (ai_select.origin.y - ai_region.origin.y).abs() <= px(2.)
            && ai_select.right() <= ai_region.origin.x + px(1.),
        "AI provider & region should pair when wide: select={ai_select:?}, region={ai_region:?}"
    );
    assert!(
        (ai_model.origin.y - ai_protocol.origin.y).abs() <= px(2.)
            && ai_model.right() <= ai_protocol.origin.x + px(1.),
        "AI model & protocol should pair when wide: model={ai_model:?}, protocol={ai_protocol:?}"
    );
    assert_within_x(bounds(cx, "setting-ai-pace"), detail, "wide ai-pace");

    resize_and_settle(cx, 760., 800.);
    let detail = bounds(cx, "settings-detail");
    let ssh = bounds(cx, "setting-target-ssh");
    let wsl = bounds(cx, "setting-target-wsl");
    let local = bounds(cx, "setting-target-local");
    let ubuntu = bounds(cx, "setting-target-wsl-ubuntu");
    let ai_select = bounds(cx, "setting-ai-select");
    let ai_region = bounds(cx, "setting-ai-region");
    assert!(
        wsl.origin.y >= ssh.bottom() - px(1.),
        "Connections Add cards should fold to 1-col when narrow: ssh={ssh:?}, wsl={wsl:?}"
    );
    assert!(
        ubuntu.origin.y >= local.bottom() - px(1.),
        "Target cards should fold to 1-col when narrow: local={local:?}, ubuntu={ubuntu:?}"
    );
    assert!(
        ai_region.origin.y >= ai_select.bottom() - px(1.),
        "Integrations should fold to 1 column when narrow: select={ai_select:?}, region={ai_region:?}"
    );
    assert_within_x(ssh, detail, "narrow ssh");
    assert_within_x(wsl, detail, "narrow wsl");
    assert_within_x(local, detail, "narrow local");
    assert_within_x(ubuntu, detail, "narrow ubuntu");
    assert_within_x(ai_select, detail, "narrow ai-select");
    assert_within_x(ai_region, detail, "narrow ai-region");
}

#[gpui::test]
fn font_scale_80_to_150_keeps_cards_and_controls_inside_bounds(cx: &mut TestAppContext) {
    let _guard = GLOBAL_UI_LOCK.write().unwrap_or_else(|e| e.into_inner());
    let _reset = ResetFontScale;
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open_settings(&harness, cx);

    for percent in [80u16, 150u16] {
        let scale = FontScale::from_percent(percent).unwrap();
        harness
            .settings
            .update(cx, |s, cx| s.set_font_scale(scale, cx));
        cx.run_until_parked();

        for (w, h) in [(760., 800.), (1280., 800.), (1920., 1080.)] {
            resize_and_settle(cx, w, h);
            let detail = bounds(cx, "settings-detail");
            assert!(
                bounds(cx, "setting-theme").size.height >= px(64.),
                "theme card min height at {percent}% {w}x{h}"
            );
            for (card_id, control_id) in [
                ("setting-theme", "setting-theme-control"),
                ("setting-language", "setting-language-control"),
                ("setting-font-scale", "setting-font-scale-control"),
                ("setting-font-family", "setting-font-family-control"),
                ("setting-font-fallback", "setting-font-fallback-control"),
            ] {
                let card = bounds(cx, card_id);
                let control = bounds(cx, control_id);
                assert_within_x(card, detail, card_id);
                assert_within_x(control, card, control_id);
            }
        }
    }
}

#[gpui::test]
fn search_jump_opens_collapsed_expanders_and_centers_targets_in_wide_layout(
    cx: &mut TestAppContext,
) {
    let _guard = GLOBAL_UI_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open_settings(&harness, cx);
    // Wide (1920 px -> 2-column & side-by-side specimen) but short (520 px) so scrolling is needed.
    resize_and_settle(cx, 1920., 520.);

    // Collapse Typography expander, then switch to Connections & Integrations.
    click_on(cx, "setting-appearance-typography-toggle");
    click_on(cx, TAB_CONNECTIONS);
    cx.run_until_parked();

    // Jump into collapsed Typography expander (side-by-side layout).
    click_on(cx, "settings-search");
    cx.simulate_input("fallback");
    redraw(cx);
    click_on(cx, "settings-result-font-fallback");
    for _ in 0..3 {
        redraw(cx);
    }
    let page_category =
        cx.update(|_, cx| harness.view.read(cx).settings_page().read(cx).category());
    let page_highlight =
        cx.update(|_, cx| harness.view.read(cx).settings_page().read(cx).highlighted());
    assert_eq!(page_category, Category::GeneralAppearance);
    assert_eq!(page_highlight, Some("font-fallback"));
    let detail = bounds(cx, "settings-detail");
    let fallback = bounds(cx, "setting-font-fallback");
    let specimen = bounds(cx, "setting-font-specimen");
    assert!(
        specimen.origin.x >= fallback.right() - px(2.),
        "Jump target should stay in wide side-by-side layout: fallback={fallback:?}, specimen={specimen:?}"
    );
    assert!(
        detail.contains(&fallback.center()),
        "Wide search jump must scroll fallback into viewport: fallback={fallback:?}, detail={detail:?}"
    );

    // Jump to flattened Window Material single card via legacy search query.
    click_on(cx, "settings-search");
    cx.simulate_input("mica alt");
    redraw(cx);
    press(cx, "enter");
    for _ in 0..3 {
        redraw(cx);
    }
    let page_highlight =
        cx.update(|_, cx| harness.view.read(cx).settings_page().read(cx).highlighted());
    assert_eq!(page_highlight, Some("appearance-material"));
    let detail = bounds(cx, "settings-detail");
    let material = bounds(cx, "setting-appearance-material");
    assert!(
        detail.contains(&material.center()),
        "Wide search jump must center/clamp flattened material card: material={material:?}, detail={detail:?}"
    );

    // Highlight lasts the full 1.8 s window and then clears.
    cx.executor()
        .advance_clock(HIGHLIGHT - Duration::from_millis(100));
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| harness.view.read(cx).settings_page().read(cx).highlighted()),
        Some("appearance-material")
    );
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    let page_highlight =
        cx.update(|_, cx| harness.view.read(cx).settings_page().read(cx).highlighted());
    assert_eq!(page_highlight, None);
}

#[gpui::test]
fn skills_platforms_wide_upper_pair_and_exact_switch_grid_breakpoints(cx: &mut TestAppContext) {
    let _guard = GLOBAL_UI_LOCK.read().unwrap_or_else(|e| e.into_inner());
    use skillport_core::services::agents::AgentWithStatus;
    use skillport_desktop::models::core_future::CoreFuture;
    use skillport_desktop::models::platforms::{PlatformSnapshot, PlatformSource};
    use std::collections::HashMap;
    use std::sync::Arc;

    struct MultiPlatformSource;
    impl PlatformSource for MultiPlatformSource {
        fn snapshot(&self) -> CoreFuture<PlatformSnapshot> {
            let make = |id: &str, name: &str| AgentWithStatus {
                id: id.into(),
                display_name: name.into(),
                category: "coding".into(),
                global_skills_dir: format!("C:/fixture/{id}"),
                project_skills_dir: None,
                icon_name: None,
                is_detected: true,
                is_builtin: true,
                is_enabled: true,
            };
            Box::pin(async move {
                Ok(PlatformSnapshot {
                    agents: vec![
                        make("central", "Central"),
                        make("codex", "Codex"),
                        make("cursor", "Cursor"),
                        make("claude-code", "Claude Code"),
                        make("kiro", "Kiro"),
                        make("windsurf", "Windsurf"),
                        make("trae", "Trae"),
                    ],
                    counts: HashMap::new(),
                    collection_count: 0,
                    visibility: None,
                    ..PlatformSnapshot::default()
                })
            })
        }

        fn scan(&self) -> CoreFuture<()> {
            Box::pin(async { Ok(()) })
        }
    }

    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            platform_source: Some(Arc::new(MultiPlatformSource)),
            ..ShellOptions::default()
        },
    );
    install_settings(&harness);
    open_settings(&harness, cx);
    click_on(cx, TAB_SKILLS);
    // Resize taller before waiting so the full-width Scan Directories section
    // never pushes the platform visibility switches off-screen before mount.
    resize_and_settle(cx, 1280., 1100.);
    wait_for(cx, "visibility-trae");

    // Measure the exact sidebar + divider offset at a wide viewport so each
    // resize sets settings-page width to the exact breakpoint width.
    let sidebar_offset = f32::from(bounds(cx, "settings-page").origin.x);
    let cases = [
        (759., 1usize),
        (760., 1usize),
        (761., 2usize),
        (1079., 2usize),
        (1080., 3usize),
        (1120., 3usize),
    ];

    for (detail_w, expected_cols) in cases {
        resize_and_settle(cx, detail_w + sidebar_offset, 1100.);
        let page = bounds(cx, "settings-page");
        assert!(
            (page.size.width - px(detail_w)).abs() <= px(0.5),
            "expected settings-page width {detail_w} px, got {:?}",
            page.size.width
        );

        let detail = bounds(cx, "settings-detail");
        let mode = bounds(cx, "setting-central-update-check-mode");
        let scan = bounds(cx, "setting-scan-directories");
        let expected_inner_w = px(detail_w - 48.);
        assert!(
            scan.origin.y >= mode.bottom() - px(1.),
            "at {detail_w} px scan directories must sit below update mode: mode={mode:?}, scan={scan:?}"
        );
        assert!(
            (mode.size.width - expected_inner_w).abs() <= px(2.)
                && (scan.size.width - expected_inner_w).abs() <= px(2.),
            "at {detail_w} px update mode and scan directories must span full inner width {expected_inner_w:?}: mode={mode:?}, scan={scan:?}"
        );
        assert_within_x(mode, detail, "update mode");
        assert_within_x(scan, detail, "scan directories");

        let switches = [
            bounds(cx, "visibility-claude-code"),
            bounds(cx, "visibility-kiro"),
            bounds(cx, "visibility-trae"),
            bounds(cx, "visibility-windsurf"),
        ];
        for (idx, sw) in switches.iter().enumerate() {
            assert_within_x(*sw, detail, &format!("switch[{idx}] at {detail_w} px"));
        }

        match expected_cols {
            1 => {
                for pair in switches.windows(2) {
                    assert!(
                        pair[1].origin.y >= pair[0].bottom() - px(1.),
                        "at {detail_w} px expected 1-column stack: {switches:?}"
                    );
                }
            }
            2 => {
                assert!(
                    (switches[0].origin.y - switches[1].origin.y).abs() <= px(2.)
                        && switches[0].right() <= switches[1].origin.x + px(1.),
                    "at {detail_w} px row 1 must have 2 columns: {switches:?}"
                );
                assert!(
                    switches[2].origin.y >= switches[0].bottom() - px(1.),
                    "at {detail_w} px item 3 must wrap to row 2 (not 3-col): {switches:?}"
                );
                assert!(
                    (switches[2].origin.y - switches[3].origin.y).abs() <= px(2.)
                        && switches[2].right() <= switches[3].origin.x + px(1.),
                    "at {detail_w} px row 2 must have 2 columns: {switches:?}"
                );
            }
            3 => {
                assert!(
                    (switches[0].origin.y - switches[1].origin.y).abs() <= px(2.)
                        && (switches[1].origin.y - switches[2].origin.y).abs() <= px(2.)
                        && switches[0].right() <= switches[1].origin.x + px(1.)
                        && switches[1].right() <= switches[2].origin.x + px(1.),
                    "at {detail_w} px row 1 must have 3 columns: {switches:?}"
                );
                assert!(
                    switches[3].origin.y >= switches[0].bottom() - px(1.),
                    "at {detail_w} px item 4 must wrap to row 2: {switches:?}"
                );
            }
            _ => unreachable!(),
        }
    }
}

fn assert_single_line(cx: &mut VisualTestContext, selector: &'static str, context: &str) {
    let rect = bounds(cx, selector);
    assert!(
        rect.size.height <= px(34.),
        "49a single-line button/tab guard failed for {selector} ({context}): {rect:?}"
    );
}

#[gpui::test]
fn full_viewport_responsive_matrix_zero_overflow_and_single_line_controls(cx: &mut TestAppContext) {
    let _guard = GLOBAL_UI_LOCK.write().unwrap_or_else(|e| e.into_inner());
    let _reset = ResetFontScale;

    let release = Release {
        version: "2.12.0".into(),
        notes: Some("Full viewport responsive matrix verification".into()),
        pub_date: Some("2026-12-28T10:00:00Z".into()),
        delivery: Delivery::DownloadPage,
    };
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            updates: vec![Ok(Some(release))],
            ..ShellOptions::default()
        },
    );
    cx.update(|_, cx| skillport_desktop::i18n::switch_language(Language::En, cx));
    install_settings(&harness);
    cx.update(|window, cx| window.simulate_next_frame(cx));
    wait_for(cx, "title-update");
    open_settings(&harness, cx);

    let viewports = [
        (760., 480.),
        (1024., 640.),
        (1280., 800.),
        (1440., 900.),
        (1920., 1080.),
    ];

    for percent in [80u16, 100u16, 150u16] {
        apply_font_scale(&harness, cx, percent);

        for (w, h) in viewports {
            let label = format!("{w}x{h}@{percent}%");
            resize_and_settle(cx, w, h);

            let window_bounds = Bounds {
                origin: gpui::point(px(0.), px(0.)),
                size: size(px(w), px(h)),
            };
            let sidebar = bounds(cx, "sidebar");
            let page = bounds(cx, "settings-page");
            assert_within_x(sidebar, window_bounds, &format!("sidebar {label}"));
            assert_within_x(page, window_bounds, &format!("settings-page {label}"));

            // Sidebar Zone 4 Ballast and Settings never clip at any viewport / scale.
            let ballast = bounds(cx, "sidebar-ballast");
            let nav_settings = bounds(cx, "nav-settings");
            assert!(
                ballast.bottom() < nav_settings.origin.y + px(1.),
                "ballast overlaps nav-settings at {label}: ballast={ballast:?}, settings={nav_settings:?}"
            );
            assert!(
                nav_settings.bottom() <= sidebar.bottom() + px(1.),
                "nav-settings clipped at {label}: settings={nav_settings:?}, sidebar={sidebar:?}"
            );
            for nav in ["nav-dashboard", "nav-central", "nav-settings"] {
                assert_single_line(cx, nav, &label);
                assert_within_x(bounds(cx, nav), sidebar, &format!("{nav} {label}"));
            }

            // Header, search, and all 3 tabs stay inside settings-page and single-line.
            assert_within_x(
                bounds(cx, "settings-header"),
                page,
                &format!("header {label}"),
            );
            assert_within_x(
                bounds(cx, "settings-search"),
                page,
                &format!("search {label}"),
            );
            assert_within_x(
                bounds(cx, "settings-tabs-bar"),
                page,
                &format!("tabs-bar {label}"),
            );
            for tab in [TAB_GENERAL, TAB_SKILLS, TAB_CONNECTIONS] {
                assert_single_line(cx, tab, &label);
                assert_within_x(bounds(cx, tab), page, &format!("{tab} {label}"));
            }

            // Tab 1: General & Appearance
            click_on(cx, TAB_GENERAL);
            let detail = bounds(cx, "settings-detail");
            let column = bounds(cx, "settings-detail-column");
            assert_within_x(column, detail, &format!("tab1 column {label}"));
            if w >= 1440. {
                assert_centered_1120_frame(cx, "setting-appearance-typography", &label);
            } else {
                assert!(
                    (column.origin.x - detail.origin.x).abs() <= px(1.)
                        && (column.size.width - detail.size.width).abs() <= px(2.),
                    "{label} must fill available width without side gutter: col={column:?}, detail={detail:?}"
                );
            }
            for id in [
                "setting-theme",
                "setting-theme-control",
                "setting-language",
                "setting-language-control",
                "setting-font-scale",
                "setting-font-scale-control",
                "setting-appearance-material",
                "setting-font-family",
                "setting-font-family-control",
                "setting-font-fallback",
                "setting-font-fallback-control",
                "setting-font-specimen",
                "setting-about-version",
                "setting-about-data-dir",
                "setting-about-repository",
                "setting-about-updates",
                "setting-about-onboarding",
            ] {
                assert_within_x(bounds(cx, id), detail, &format!("tab1 {id} {label}"));
            }
            for btn in [
                "settings-font-family-reset",
                "settings-font-fallback-reset",
                "settings-open-data-dir",
                "settings-open-repository",
                "settings-open-releases",
                "settings-check-update",
                "settings-show-onboarding",
            ] {
                assert_single_line(cx, btn, &label);
                assert_within_x(bounds(cx, btn), detail, &format!("tab1 {btn} {label}"));
            }

            // Tab 2: Skills & Platforms
            click_on(cx, TAB_SKILLS);
            wait_for(cx, "setting-scan-add");
            wait_for(cx, "visibility-cursor");
            let detail = bounds(cx, "settings-detail");
            for id in [
                "setting-central-update-check-mode",
                "setting-central-update-check-mode-control",
                "setting-scan-directories",
                "setting-scan-add",
                "setting-scan-add-control",
                "setting-platforms",
                "setting-custom-platforms",
                "setting-platform-visibility",
                "visibility-claude-code",
                "visibility-codex",
                "visibility-cursor",
                "visibility-kiro",
            ] {
                assert_within_x(bounds(cx, id), detail, &format!("tab2 {id} {label}"));
            }
            for btn in ["settings-add-directory", "custom-platform-add"] {
                assert_single_line(cx, btn, &label);
                assert_within_x(bounds(cx, btn), detail, &format!("tab2 {btn} {label}"));
            }

            // Tab 3: Connections & Integrations
            click_on(cx, TAB_CONNECTIONS);
            wait_for(cx, "setting-target-ssh");
            wait_for(cx, "setting-ai-select");
            let detail = bounds(cx, "settings-detail");
            for id in [
                "setting-remote-targets",
                "setting-target-ssh",
                "setting-target-wsl",
                "setting-target-local",
                "setting-target-wsl-ubuntu",
                "setting-target-sync",
                "setting-github-pat",
                "setting-ai-provider",
                "setting-ai-select",
                "setting-ai-pace",
            ] {
                assert_within_x(bounds(cx, id), detail, &format!("tab3 {id} {label}"));
            }
            for btn in [
                "add-ssh",
                "add-wsl",
                "use-wsl-ubuntu",
                "edit-wsl-ubuntu",
                "test-wsl-ubuntu",
                "delete-wsl-ubuntu",
                "edit-github-token",
                "edit-ai-key",
            ] {
                assert_single_line(cx, btn, &label);
                assert_within_x(bounds(cx, btn), detail, &format!("tab3 {btn} {label}"));
            }

            // Return to Tab 1 before next iteration.
            click_on(cx, TAB_GENERAL);
        }
    }

    apply_font_scale(&harness, cx, 100);
}

#[gpui::test]
fn narrow_760px_max_320px_sidebar_150_percent_english_stacks_and_wraps_cleanly(
    cx: &mut TestAppContext,
) {
    let _guard = GLOBAL_UI_LOCK.write().unwrap_or_else(|e| e.into_inner());
    let _reset = ResetFontScale;

    let (harness, cx) = mount_shell(cx, Platforms::default());
    cx.update(|_, cx| skillport_desktop::i18n::switch_language(Language::En, cx));
    install_settings(&harness);
    // Worst-case narrow expanded sidebar: 320 px max width at 760 px window + 150% English text.
    harness
        .settings
        .update(cx, |s, cx| s.set_sidebar_width(320, cx));
    apply_font_scale(&harness, cx, 150);
    open_settings(&harness, cx);
    resize_and_settle(cx, 760., 480.);

    let sidebar = bounds(cx, "sidebar");
    assert_eq!(
        sidebar.size.width,
        token_size::SIDEBAR_MAX_W,
        "sidebar remains expanded at max 320 px when window is 760 px"
    );
    assert!(
        bounds(cx, "nav-settings").bottom() <= sidebar.bottom() + px(1.),
        "nav-settings stays unclipped in 760x480 @ 150%"
    );
    assert!(
        bounds(cx, "sidebar-ballast").bottom() < bounds(cx, "nav-settings").origin.y + px(1.),
        "sidebar-ballast stays cleanly above nav-settings in 760x480 @ 150%"
    );

    let page = bounds(cx, "settings-page");
    let title = bounds(cx, "page-header-title");
    let search = bounds(cx, "settings-search");
    let tabs_bar = bounds(cx, "settings-tabs-bar");
    assert!(
        search.origin.y >= title.bottom() - px(1.),
        "760 px + 320 px sidebar + 150% EN must stack search below Settings title: title={title:?}, search={search:?}"
    );
    assert_within_x(search, page, "worst-case stacked search");
    assert_within_x(tabs_bar, page, "worst-case wrapped tabs bar");
    assert!(
        tabs_bar.size.height > px(44.),
        "760 px + 320 px sidebar + 150% EN must wrap Segmented::tabs onto multiple rows: tabs_bar={tabs_bar:?}"
    );
    for tab in [TAB_GENERAL, TAB_SKILLS, TAB_CONNECTIONS] {
        assert_single_line(cx, tab, "760x480 sidebar=320 @ 150% EN");
        assert_within_x(bounds(cx, tab), page, tab);
    }

    // Check all 3 tabs for zero horizontal overflow of cards and controls.
    let detail = bounds(cx, "settings-detail");
    for id in [
        "setting-theme",
        "setting-theme-control",
        "setting-language",
        "setting-language-control",
        "setting-font-scale",
        "setting-font-scale-control",
        "setting-font-family",
        "setting-font-family-control",
        "setting-font-fallback",
        "setting-font-fallback-control",
        "setting-about-data-dir",
        "setting-about-repository",
        "setting-about-updates",
        "setting-about-updates-control",
    ] {
        assert_within_x(bounds(cx, id), detail, &format!("worst-case tab1 {id}"));
    }
    for btn in [
        "settings-font-family-reset",
        "settings-font-fallback-reset",
        "settings-open-data-dir",
        "settings-open-repository",
        "settings-open-releases",
        "settings-check-update",
        "settings-show-onboarding",
    ] {
        assert_single_line(cx, btn, "worst-case tab1 760x480 sidebar=320 @ 150% EN");
        assert_within_x(bounds(cx, btn), detail, &format!("worst-case tab1 {btn}"));
    }

    click_on(cx, TAB_SKILLS);
    wait_for(cx, "setting-scan-add");
    wait_for(cx, "visibility-cursor");
    let detail = bounds(cx, "settings-detail");
    for id in [
        "setting-central-update-check-mode",
        "setting-central-update-check-mode-control",
        "setting-scan-add",
        "setting-scan-add-control",
        "setting-custom-platforms",
        "setting-platform-visibility",
        "visibility-claude-code",
        "visibility-codex",
        "visibility-cursor",
    ] {
        assert_within_x(bounds(cx, id), detail, &format!("worst-case tab2 {id}"));
    }

    click_on(cx, TAB_CONNECTIONS);
    wait_for(cx, "setting-target-ssh");
    wait_for(cx, "setting-ai-select");
    let detail = bounds(cx, "settings-detail");
    for id in [
        "setting-target-ssh",
        "setting-target-wsl",
        "setting-target-local",
        "setting-target-wsl-ubuntu",
        "setting-target-sync",
        "setting-github-pat",
        "setting-ai-provider",
        "setting-ai-select",
        "setting-ai-pace",
    ] {
        assert_within_x(bounds(cx, id), detail, &format!("worst-case tab3 {id}"));
    }

    apply_font_scale(&harness, cx, 100);
}

#[gpui::test]
fn narrow_760_sidebar_320_scale_150_wraps_material_and_zero_overflow(cx: &mut TestAppContext) {
    let _guard = GLOBAL_UI_LOCK.write().unwrap_or_else(|e| e.into_inner());
    let _reset = ResetFontScale;
    let (harness, cx) = mount_shell(cx, Platforms::default());
    open_settings(&harness, cx);
    harness
        .settings
        .update(cx, |s, cx| s.set_sidebar_width(320, cx));
    apply_font_scale(&harness, cx, 150);
    resize_and_settle(cx, 760., 900.);

    let detail = bounds(cx, "settings-detail");
    let card = bounds(cx, "setting-appearance-material");
    let control = bounds(cx, "setting-appearance-material-control");
    assert!(
        cx.debug_bounds("setting-appearance-material-toggle")
            .is_none(),
        "flattened material card must not have a toggle"
    );
    assert_within_x(card, detail, "760/320/150% material card");
    assert_within_x(control, card, "760/320/150% material control");
    assert!(
        control.origin.y >= card.origin.y + px(40.),
        "control must wrap below labels at 760px + 320px sidebar + 150% EN: card={card:?}, control={control:?}"
    );
    assert_single_line(cx, "settings-open-data-dir", "760/320/150%");
    assert_single_line(cx, "settings-show-onboarding", "760/320/150%");
}

#[gpui::test]
fn all_14_settings_sections_render_unique_kubai_icons_and_row_cards_stay_iconless(
    cx: &mut TestAppContext,
) {
    use std::collections::HashSet;

    use gpui::AssetSource as _;
    use skillport_desktop::ui::{
        settings_icon, AppAssets, Glyph, KubaiIcon, KubaiVariant, SETTINGS_ICONS, SHELL_GLYPHS,
    };

    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };

    let _guard = GLOBAL_UI_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let (harness, cx) = mount_shell(cx, Platforms::default());
    install_settings(&harness);
    open_settings(&harness, cx);
    resize_and_settle(cx, 1920., 1400.);

    let legacy_tab_paths: HashSet<String> = [Glyph::Palette, Glyph::PanelsTopLeft, Glyph::Cable]
        .into_iter()
        .map(|g| g.path().to_string())
        .collect();
    let mut rendered_paths = HashSet::new();

    let tab_entries: &[(&str, &[&str])] = &[
        (
            TAB_GENERAL,
            &[
                "theme",
                "language",
                "font-scale",
                "appearance-material",
                "appearance-typography",
                "about",
            ],
        ),
        (
            TAB_SKILLS,
            &[
                "central-update-check-mode",
                "scan-directories",
                "platforms",
                "custom-platforms",
                "platform-visibility",
            ],
        ),
        (
            TAB_CONNECTIONS,
            &["remote-targets", "github-pat", "ai-provider"],
        ),
    ];

    let row_cards_by_tab: &[(&str, &[&str])] = &[
        (
            TAB_GENERAL,
            &[
                "about-version",
                "about-data-dir",
                "about-repository",
                "about-updates",
                "about-onboarding",
            ],
        ),
        (
            TAB_CONNECTIONS,
            &["target-local", "target-wsl-ubuntu", "target-sync"],
        ),
    ];

    for &(tab, ids) in tab_entries {
        click_on(cx, tab);
        if tab == TAB_SKILLS {
            wait_for(cx, "setting-scan-add");
            wait_for(cx, "visibility-cursor");
        } else if tab == TAB_CONNECTIONS {
            wait_for(cx, "setting-target-ssh");
            wait_for(cx, "setting-ai-select");
        }
        for &id in ids {
            let icon =
                settings_icon(id).unwrap_or_else(|| panic!("missing SETTINGS_ICONS for {id}"));
            let path = icon.path(KubaiVariant::Outline);
            assert!(
                matches!(AppAssets.load(path), Ok(Some(_))),
                "AppAssets must serve {path} for setting-{id}"
            );
            assert!(
                !legacy_tab_paths.contains(path),
                "setting-{id} fell back to legacy tab glyph {path}"
            );
            assert!(
                rendered_paths.insert(path),
                "duplicate rendered Kubai icon path {path} on setting-{id}"
            );
            let selector = leak(format!("setting-{id}-icon:{path}"));
            let icon_bounds = cx
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("missing rendered icon selector {selector}"));
            assert!(
                icon_bounds.size.width >= px(16.) && icon_bounds.size.height >= px(16.),
                "setting-{id} icon bounds too small: {icon_bounds:?}"
            );
            let host_bounds = bounds(cx, leak(format!("setting-{id}")));
            assert_within_x(icon_bounds, host_bounds, selector);
        }
        if let Some((_, row_ids)) = row_cards_by_tab.iter().find(|&&(t, _)| t == tab) {
            for &row_id in *row_ids {
                for &kubai in KubaiIcon::ALL {
                    let selector = leak(format!(
                        "setting-{row_id}-icon:{}",
                        kubai.path(KubaiVariant::Outline)
                    ));
                    assert!(
                        cx.debug_bounds(selector).is_none(),
                        "SettingRowCard {row_id} must stay iconless, found {selector}"
                    );
                }
                for &glyph in SHELL_GLYPHS {
                    let selector = leak(format!("setting-{row_id}-icon:{}", glyph.path()));
                    assert!(
                        cx.debug_bounds(selector).is_none(),
                        "SettingRowCard {row_id} must stay iconless, found {selector}"
                    );
                }
            }
        }
    }

    assert_eq!(SETTINGS_ICONS.len(), 14);
    assert_eq!(rendered_paths.len(), 14);
    assert_eq!(
        settings_icon("platforms"),
        Some(KubaiIcon::LayoutGrid),
        "Platforms section header must use KubaiIcon::LayoutGrid"
    );
}
