//! The List view, the platform filter, the search and the page header.

use gpui::{TestAppContext, VisualTestContext};
use skillport_core::test_support::write_skill_md;
use skillport_desktop::shell::route::Route;
use skillport_desktop::ui::skill_card::Presentation::{Grid, List};

use crate::fixture::{bounds, gone, is_link, named, ready, shown, tap, until, wait, Fixture};
use crate::support::ui::{modal_ids, press, redraw};

/// The row end shows its actions while the mouse is on the row. The mouse
/// follows the row: Central's answer can still move it.
#[track_caller]
pub fn act(cx: &mut VisualTestContext, card: &str, action: usize) {
    let action = format!("skill-card-action-{card}-{action}");
    ready(cx);
    until(cx, &action, |cx| {
        if shown(cx, format!("skill-card-{card}")) {
            let point = bounds(cx, format!("skill-card-{card}")).center();
            cx.simulate_mouse_move(point, None, gpui::Modifiers::default());
        }
        shown(cx, action.clone())
    });
    tap(cx, action);
}

#[gpui::test]
fn removing_from_the_project_takes_every_location_despite_the_filter(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    fx.install(cx, "alpha", "kiro", "copy");
    fx.install(cx, "beta", "claude-code", "symlink");
    let before = fx.recorded(cx);
    let (_, cx) = fx.open(cx, List);
    wait(cx, "skill-card-dots-alpha");
    assert!(!shown(cx, "skill-card-platform-alpha-kiro"), "dots only");

    tap(cx, "project-facets-toggle");
    tap(cx, "project-cli-kiro");
    gone(cx, "skill-card-beta");
    act(cx, "alpha", 1);
    assert_eq!(modal_ids(cx), ["project-removal"]);
    // Both places are listed, although only Kiro is on screen.
    for directory in [".claude", ".kiro"] {
        let path = format!("{directory}{0}skills{0}alpha", std::path::MAIN_SEPARATOR);
        assert!(!named(cx, &path).is_empty(), "{path}");
    }
    assert!(!named(cx, "Only the link is removed").is_empty());
    assert!(!named(cx, "This copy and any changes in it are deleted").is_empty());
    tap(cx, "project-cancel");
    assert_eq!(fx.gate.writes(), 0);
    assert_eq!(fx.recorded(cx), before);

    act(cx, "alpha", 1);
    tap(cx, "project-confirm");
    until(cx, "both are gone", |cx| {
        fx.recorded(cx) == [".claude/skills/beta"]
    });
    ready(cx);
    assert!(!is_link(&fx.path(".claude/skills/alpha")));
    assert!(!fx.path(".kiro/skills/alpha").exists());
    assert_eq!(fx.gate.writes(), 1);

    // A single link still asks when the whole skill goes.
    tap(cx, "project-cli-all");
    wait(cx, "skill-card-beta");
    act(cx, "beta", 1);
    assert_eq!(modal_ids(cx), ["project-removal"]);
    press(cx, "escape");
    // Install to platforms opens the same dialog as the Grid card.
    act(cx, "beta", 0);
    assert_eq!(modal_ids(cx), ["project-locations"]);
    tap(cx, "project-location-kiro");
    until(cx, "installed from the list", |_| {
        is_link(&fx.path(".kiro/skills/beta"))
    });
}

#[gpui::test]
fn the_filter_keeps_empty_platforms_and_gathers_hidden_ones(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    fx.install(cx, "beta", "kiro", "symlink");
    write_skill_md(&fx.path(".codex/skills/old"), "old", None);
    fx.rescan(cx);
    fx.enable(cx, "kiro", false);
    let (h, cx) = fx.open(cx, List);
    let old = fx.own_key(cx, ".codex/skills/old");
    tap(cx, "project-facets-toggle");
    for id in ["all", "universal-agents", "claude-code", "grok", "other"] {
        wait(cx, format!("project-cli-{id}"));
    }
    assert!(!shown(cx, "project-cli-kiro"), "hidden");
    tap(cx, "project-cli-other");
    gone(cx, "skill-card-alpha");
    wait(cx, "skill-card-beta");
    // An old Codex directory belongs to the platform row Codex is in.
    tap(cx, "project-cli-universal-agents");
    gone(cx, "skill-card-beta");
    wait(cx, format!("skill-card-{old}"));
    tap(cx, "project-cli-grok");
    wait(cx, "project-empty");

    // The row the filter points at can go away; the page then shows all.
    tap(cx, "project-cli-other");
    wait(cx, "skill-card-beta");
    fx.enable(cx, "kiro", true);
    h.platforms.update(cx, |platforms, cx| platforms.reload(cx));
    wait(cx, "project-cli-kiro");
    gone(cx, "project-cli-other");
    for key in ["alpha", "beta", &old] {
        wait(cx, format!("skill-card-{key}"));
    }
}

#[gpui::test]
fn the_filter_stays_with_its_project(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    let other = fx.other_project(cx);
    write_skill_md(&fx.outside("other/.claude/skills/gem"), "gem", None);
    let (h, cx) = fx.open(cx, List);
    wait(cx, "skill-card-alpha");
    tap(cx, "project-facets-toggle");
    tap(cx, "project-cli-kiro");
    gone(cx, "skill-card-alpha");
    wait(cx, "project-empty");

    h.view.update(cx, |view, cx| {
        view.navigate(Route::Project(other.into()), cx)
    });
    ready(cx);
    tap(cx, "project-rescan");
    // Under the filter of the first project nothing would be listed here.
    until(cx, "the skill of the other project", |cx| {
        !named(cx, "View details for gem").is_empty()
    });
    assert!(shown(cx, "project-cli-kiro") && !shown(cx, "project-empty"));
}

#[gpui::test]
fn search_reads_names_and_descriptions(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    fx.install(cx, "beta", "claude-code", "symlink");
    let (_, cx) = fx.open(cx, List);
    wait(cx, "skill-card-beta");
    let search = |cx: &mut VisualTestContext, text: &str| {
        tap(cx, "project-search");
        press(cx, "secondary-a");
        cx.simulate_input(text);
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(75));
        redraw(cx);
    };
    search(cx, "ALPH");
    gone(cx, "skill-card-beta");
    assert!(shown(cx, "skill-card-alpha"));
    search(cx, "about bet");
    gone(cx, "skill-card-alpha");
    wait(cx, "skill-card-beta");
    search(cx, "nothing like it");
    wait(cx, "project-no-match");
    tap(cx, "project-clear-search");
    wait(cx, "skill-card-alpha");
    assert!(shown(cx, "skill-card-beta"));
}

#[gpui::test]
fn the_header_folds_into_more_when_it_is_narrow(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    let (h, cx) = fx.open(cx, Grid);
    wait(cx, "skill-card-alpha");
    for tag in [
        "project-back",
        "project-rescan",
        "project-install",
        "project-more",
    ] {
        assert!(shown(cx, tag), "{tag}");
    }
    assert!(!shown(cx, "project-rename") && !shown(cx, "project-remove"));

    cx.simulate_resize(gpui::size(gpui::px(760.), gpui::px(700.)));
    gone(cx, "project-back");
    for tag in ["project-facets-toggle", "project-install", "project-more"] {
        let bounds = cx.debug_bounds(tag).unwrap_or_else(|| panic!("{tag}"));
        assert!(bounds.right() <= gpui::px(760.), "{tag}: {bounds:?}");
    }
    assert_eq!(named(cx, "1 skill · 1 location").len(), 1);
    // The commands that left the header are in the menu.
    tap(cx, "project-more");
    press(cx, "home enter");
    until(cx, "back to the list", |cx| {
        h.view.read_with(cx, |shell, _| shell.route().clone()) == Route::Projects
    });
}
