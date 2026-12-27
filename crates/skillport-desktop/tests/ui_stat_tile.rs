//! Contract tests for `ui::StatTile`: tones, value states (Ready / Loading /
//! Unavailable), accessible labels, static vs interactive click & keyboard
//! activation, and Tab-order exclusion of static tiles.

mod support;

use std::sync::Mutex;

use gpui::{
    Context, FocusHandle, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    Window,
};
use skillport_desktop::i18n::{set_language, Language};
use skillport_desktop::theme::tokens::Tokens;
use skillport_desktop::ui::{Glyph, StatTile, StatTileTone, StatTileValue};
use support::ui::{bounds, click, focus, is_focused, mount, press, Log};

static LANG_LOCK: Mutex<()> = Mutex::new(());

struct RestoreLanguage;

impl Drop for RestoreLanguage {
    fn drop(&mut self) {
        set_language(Language::En);
    }
}

#[test]
fn tones_resolve_distinct_surfaces_and_stay_opaque_on_opaque_chain() {
    for tokens in [
        Tokens::light(),
        Tokens::dark(),
        Tokens::light().opaque(),
        Tokens::dark().opaque(),
    ] {
        let (accent_bg, accent_fg) = StatTileTone::Accent.colors(&tokens);
        let (secondary_bg, secondary_fg) = StatTileTone::Secondary.colors(&tokens);
        let (neutral_bg, neutral_fg) = StatTileTone::Neutral.colors(&tokens);

        assert_eq!(accent_bg, tokens.tile_surface(tokens.accent_wash));
        assert_eq!(accent_fg, tokens.accent_text);
        assert_eq!(secondary_bg, tokens.tile_surface(tokens.secondary_wash));
        assert_eq!(secondary_fg, tokens.secondary_text);
        assert_eq!(neutral_bg, tokens.tile_surface(tokens.tile_bg));
        assert_eq!(neutral_fg, tokens.muted);

        if tokens.card_bg.is_opaque() {
            assert!(accent_bg.is_opaque());
            assert!(secondary_bg.is_opaque());
            assert!(neutral_bg.is_opaque());
        }
    }
}

#[test]
fn unavailable_display_uses_ascii_double_dash_and_localized_aria_label() {
    let _lang = LANG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _restore = RestoreLanguage;
    let text = StatTileValue::UNAVAILABLE_TEXT;
    assert_eq!(text, "--");
    assert_ne!(text, "0");
    assert!(!text.contains('\u{2014}'));

    set_language(Language::En);
    assert_eq!(
        StatTile::accessible_label("Central", &StatTileValue::Ready("42".into())).as_ref(),
        "Central: 42"
    );
    assert_eq!(
        StatTile::accessible_label("Updates", &StatTileValue::Unavailable).as_ref(),
        "Updates: Unavailable"
    );
    assert_eq!(
        StatTile::accessible_label("Updates", &StatTileValue::Loading).as_ref(),
        "Updates: Loading..."
    );

    set_language(Language::Zh);
    assert_eq!(
        StatTile::accessible_label("中央库", &StatTileValue::Ready("12".into())).as_ref(),
        "中央库：12"
    );
    assert_eq!(
        StatTile::accessible_label("更新", &StatTileValue::Unavailable).as_ref(),
        "更新：暂不可用"
    );
    set_language(Language::En);
}

struct QueueLabels;

impl Render for QueueLabels {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let tile = |id: &'static str, label: &'static str| {
            gpui::div().flex().w(gpui::px(120.)).child(
                StatTile::new(id, label, StatTileValue::Ready("42".into()))
                    .icon(Glyph::Layers)
                    .grid_cell()
                    .debug_selector(id),
            )
        };
        gpui::div()
            .flex()
            .flex_col()
            .child(tile("short", "Sources"))
            .child(tile("long", "AI tag suggestions awaiting review"))
    }
}

#[gpui::test]
fn grid_labels_wrap_instead_of_hiding_the_end_of_the_queue_name(cx: &mut TestAppContext) {
    let (_view, cx) = mount(cx, |_, _| QueueLabels);
    let short = bounds(cx, "short");
    let long = bounds(cx, "long");
    assert_eq!(short.size.width, long.size.width);
    assert!(long.size.height > short.size.height, "{short:?} {long:?}");
}

struct StatBoard {
    first: FocusHandle,
    second: FocusHandle,
    log: Log,
}

impl Render for StatBoard {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let log_a = self.log.clone();
        let log_b = self.log.clone();
        gpui::div()
            .size_full()
            .flex()
            .flex_row()
            .child(
                StatTile::new("tile-ready", "Installed", StatTileValue::Ready("18".into()))
                    .tone(StatTileTone::Accent)
                    .icon(Glyph::Layers)
                    .hint("Linked across active coding agents")
                    .tooltip("Open Central Skills")
                    .debug_selector("stat-ready")
                    .track_focus(&self.first)
                    .on_click(move |_, _, _| log_a.push("ready")),
            )
            .child(
                StatTile::new("tile-static", "Pending", StatTileValue::Loading)
                    .tone(StatTileTone::Secondary)
                    .hint("Background scan running")
                    .debug_selector("stat-loading"),
            )
            .child(
                StatTile::new("tile-unavail", "Updates", StatTileValue::Unavailable)
                    .tone(StatTileTone::Neutral)
                    .icon(Glyph::GitBranch)
                    .hint("No update check yet")
                    .debug_selector("stat-unavailable")
                    .track_focus(&self.second)
                    .on_click(move |_, _, _| log_b.push("unavailable")),
            )
    }
}

#[gpui::test]
fn interactive_stat_tiles_activate_by_click_and_keyboard_while_static_tiles_stay_non_focusable(
    cx: &mut TestAppContext,
) {
    let _lang = LANG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let log = Log::default();
    let recorder = log.clone();
    let (view, cx) = mount(cx, move |_, cx| StatBoard {
        first: cx.focus_handle(),
        second: cx.focus_handle(),
        log: recorder,
    });
    let first = cx.update(|_, cx| view.read(cx).first.clone());
    let second = cx.update(|_, cx| view.read(cx).second.clone());

    let ready_bounds = bounds(cx, "stat-ready");
    let loading_bounds = bounds(cx, "stat-loading");
    let unavailable_bounds = bounds(cx, "stat-unavailable");
    assert!(f32::from(ready_bounds.size.width) > 0.0);
    assert!(f32::from(loading_bounds.size.height) > 0.0);
    assert!(f32::from(unavailable_bounds.size.width) > 0.0);

    // Click interactive tile and static tile.
    let center = ready_bounds.center();
    click(cx, center.x, center.y);
    let static_center = loading_bounds.center();
    click(cx, static_center.x, static_center.y);
    assert_eq!(log.entries(), ["ready"]);

    // Keyboard activation via Enter and Space; Tab skips static tile.
    focus(cx, &first);
    press(cx, "enter space");
    assert_eq!(log.entries(), ["ready", "ready", "ready"]);

    press(cx, "tab");
    assert!(
        is_focused(cx, &second),
        "Tab moves directly to the next interactive StatTile"
    );
    press(cx, "enter");
    assert_eq!(log.entries(), ["ready", "ready", "ready", "unavailable"]);
}
