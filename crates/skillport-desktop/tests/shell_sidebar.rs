//! The shell's sidebar in every state: expanded, rail (Ctrl+B and the title
//! bar toggle), narrow window, drag and keyboard resize, collapsible
//! sections, hide-empty platforms, project sort, first-load skeleton,
//! selection and `Alt+Left` / `Alt+Right` history, target switches.

mod support;

use gpui::{point, px, size, Modifiers, MouseButton, Pixels, TestAppContext, VisualTestContext};
use skillport_desktop::shell::route::Route;
use support::shell::{mount_shell, settle, Harness, Platforms, WIDE};
use support::ui::{click, press, redraw};

fn width(cx: &mut VisualTestContext, selector: &'static str) -> Pixels {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
        .size
        .width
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

fn top(cx: &mut VisualTestContext, selector: &'static str) -> Pixels {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
        .origin
        .y
}

fn writes(harness: &Harness) -> Vec<(String, String)> {
    harness.store.take()
}

fn pair(key: &str, value: &str) -> (String, String) {
    (key.to_string(), value.to_string())
}

fn route(harness: &Harness, cx: &mut VisualTestContext) -> Route {
    harness.view.read_with(cx, |shell, _| shell.route().clone())
}

const FIXED: [&str; 10] = [
    "nav-dashboard",
    "nav-central",
    "nav-collections",
    "nav-marketplace",
    "nav-skills-cli",
    "nav-obsidian",
    "nav-rules",
    "nav-usage",
    "nav-logs",
    "nav-settings",
];

#[gpui::test]
fn expanded_sidebar_shows_every_entry_platform_and_project(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    assert_eq!(width(cx, "sidebar"), px(232.));
    for entry in FIXED {
        assert!(shown(cx, entry), "{entry}");
    }
    // Universal folds Codex + Cursor and comes first; Central is not listed.
    assert!(top(cx, "platform-universal-agents") < top(cx, "platform-claude-code"));
    assert!(
        shown(cx, "platform-kiro"),
        "empty platforms show by default"
    );
    assert!(!shown(cx, "platform-codex") && !shown(cx, "platform-central"));
    // Pinned first, then by name.
    assert!(top(cx, "project-beta") < top(cx, "project-alpha"));
    assert!(top(cx, "project-alpha") < top(cx, "project-gamma"));
    // Settings sits at the bottom, below the scrolling sections.
    assert!(top(cx, "nav-settings") > top(cx, "project-gamma"));
    assert!(shown(cx, "sidebar-resize"));
    assert!(writes(&harness).is_empty(), "showing stores nothing");
}

#[gpui::test]
fn ctrl_b_collapses_to_the_rail_and_back_and_persists(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    press(cx, "ctrl-b");
    assert_eq!(width(cx, "sidebar"), px(52.));
    for entry in FIXED {
        assert_eq!(width(cx, entry), px(32.), "{entry} keeps an icon button");
    }
    assert!(shown(cx, "platform-claude-code") && shown(cx, "project-beta"));
    assert!(
        !shown(cx, "platforms-toggle"),
        "section titles hide in the rail"
    );
    assert!(!shown(cx, "sidebar-resize"), "the rail does not resize");
    assert_eq!(writes(&harness), [pair("sidebar_collapsed_v2", "true")]);

    press(cx, "ctrl-b");
    assert_eq!(width(cx, "sidebar"), px(232.));
    assert_eq!(writes(&harness), [pair("sidebar_collapsed_v2", "false")]);
}

#[gpui::test]
fn the_title_bar_button_toggles_the_sidebar(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    click_on(cx, "title-sidebar-toggle");
    assert_eq!(width(cx, "sidebar"), px(52.));
    click_on(cx, "title-sidebar-toggle");
    assert_eq!(width(cx, "sidebar"), px(232.));
    assert_eq!(
        writes(&harness),
        [
            pair("sidebar_collapsed_v2", "true"),
            pair("sidebar_collapsed_v2", "false")
        ]
    );
}

#[gpui::test]
fn a_narrow_window_forces_the_rail_and_ctrl_b_expands_it_for_now(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    cx.simulate_resize(size(px(700.), px(600.)));
    redraw(cx);
    assert_eq!(width(cx, "sidebar"), px(52.));

    press(cx, "ctrl-b");
    assert_eq!(width(cx, "sidebar"), px(232.), "transient expand");
    assert!(writes(&harness).is_empty(), "nothing is stored");

    cx.simulate_resize(size(px(WIDE.0), px(WIDE.1)));
    redraw(cx);
    assert_eq!(
        width(cx, "sidebar"),
        px(232.),
        "the preference was never changed"
    );
    cx.simulate_resize(size(px(700.), px(600.)));
    redraw(cx);
    assert_eq!(
        width(cx, "sidebar"),
        px(52.),
        "the override ended when widened"
    );
}

#[gpui::test]
fn dragging_the_edge_resizes_within_200_320_and_stores_on_drop(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    redraw(cx);
    let handle = cx.debug_bounds("sidebar-resize").unwrap().center();
    cx.simulate_mouse_down(handle, MouseButton::Left, Modifiers::default());
    for x in [260., 290., 300.] {
        cx.simulate_mouse_move(
            point(px(x), handle.y),
            MouseButton::Left,
            Modifiers::default(),
        );
        redraw(cx);
    }
    assert_eq!(width(cx, "sidebar"), px(300.));
    assert!(writes(&harness).is_empty(), "nothing is stored mid-drag");
    cx.simulate_mouse_up(
        point(px(300.), handle.y),
        MouseButton::Left,
        Modifiers::default(),
    );
    redraw(cx);
    assert_eq!(writes(&harness), [pair("sidebar_width_v2", "300")]);

    let handle = cx.debug_bounds("sidebar-resize").unwrap().center();
    cx.simulate_mouse_down(handle, MouseButton::Left, Modifiers::default());
    for x in [500., 900.] {
        cx.simulate_mouse_move(
            point(px(x), handle.y),
            MouseButton::Left,
            Modifiers::default(),
        );
        redraw(cx);
    }
    cx.simulate_mouse_up(
        point(px(900.), handle.y),
        MouseButton::Left,
        Modifiers::default(),
    );
    redraw(cx);
    assert_eq!(width(cx, "sidebar"), px(320.), "clamped to the maximum");
    assert_eq!(writes(&harness), [pair("sidebar_width_v2", "320")]);
}

#[gpui::test]
fn arrow_keys_on_the_focused_handle_resize_in_8_px_steps(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    click_on(cx, "sidebar-resize");
    press(cx, "right");
    assert_eq!(width(cx, "sidebar"), px(240.));
    press(cx, "left left");
    assert_eq!(width(cx, "sidebar"), px(224.));
    assert_eq!(
        writes(&harness),
        [
            pair("sidebar_width_v2", "240"),
            pair("sidebar_width_v2", "232"),
            pair("sidebar_width_v2", "224")
        ]
    );
}

#[gpui::test]
fn sections_collapse_and_remember_it(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    click_on(cx, "platforms-toggle");
    assert!(!shown(cx, "platform-claude-code"));
    assert!(shown(cx, "project-beta"), "only that section closes");
    click_on(cx, "projects-toggle");
    assert!(!shown(cx, "project-beta"));
    click_on(cx, "platforms-toggle");
    assert!(shown(cx, "platform-claude-code"));
    assert_eq!(
        writes(&harness),
        [
            pair("sidebar_platforms_open_v2", "false"),
            pair("sidebar_projects_open_v2", "false"),
            pair("sidebar_platforms_open_v2", "true")
        ]
    );
}

#[gpui::test]
fn the_platform_menu_hides_platforms_without_skills(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    click_on(cx, "platforms-options");
    press(cx, "enter");
    assert!(!shown(cx, "platform-kiro"));
    assert!(shown(cx, "platform-claude-code") && shown(cx, "platform-universal-agents"));
    assert_eq!(
        writes(&harness),
        [pair("sidebar_hide_empty_platforms_v2", "true")]
    );
}

#[gpui::test]
fn the_projects_title_navigates_independently_of_the_chevron(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    click_on(cx, "projects-toggle");
    click_on(cx, "nav-projects");
    assert_eq!(route(&harness, cx), Route::Projects);
    assert!(!shown(cx, "project-beta"));
    click_on(cx, "projects-toggle");
    assert!(shown(cx, "project-beta"));
    press(cx, "alt-left");
    assert_eq!(route(&harness, cx), Route::Central);
}

#[gpui::test]
fn the_project_menu_changes_the_sort_and_pinned_stay_first(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    click_on(cx, "projects-sort");
    // The menu opens on the current sort (Name); one down is Skill count.
    press(cx, "down enter");
    assert!(
        top(cx, "project-beta") < top(cx, "project-gamma"),
        "pinned first"
    );
    assert!(
        top(cx, "project-gamma") < top(cx, "project-alpha"),
        "9 before 2"
    );
    assert_eq!(
        writes(&harness),
        [pair("sidebar_project_sort_v2", "skillCount")]
    );
}

#[gpui::test]
fn the_first_platform_load_shows_a_skeleton(cx: &mut TestAppContext) {
    let platforms = Platforms::default();
    *platforms.open.lock().unwrap() = false;
    let (harness, cx) = mount_shell(cx, platforms);
    assert!(shown(cx, "platforms-loading"));
    assert!(!shown(cx, "platform-claude-code"));
    *harness.platform_source.open.lock().unwrap() = true;
    settle(cx, |cx| {
        harness.platforms.read(cx).central_count().is_some()
    });
    assert!(!shown(cx, "platforms-loading"));
    assert!(shown(cx, "platform-claude-code"));
}

#[gpui::test]
fn a_rescanning_project_keeps_its_row(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    harness
        .projects
        .update(cx, |model, cx| model.rescan("alpha", cx));
    assert!(shown(cx, "project-alpha"));
    settle(cx, |cx| !harness.projects.read(cx).is_scanning("alpha"));
    let count = harness.projects.read_with(cx, |model, _| {
        model
            .projects()
            .iter()
            .find(|p| p.id == "alpha")
            .map(|p| p.skill_count)
    });
    assert_eq!(count, Some(4));
}

#[gpui::test]
fn selection_follows_clicks_and_alt_arrows_walk_the_history(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    assert_eq!(route(&harness, cx), Route::Central);
    click_on(cx, "nav-marketplace");
    assert_eq!(route(&harness, cx), Route::Marketplace);
    click_on(cx, "platform-claude-code");
    assert_eq!(route(&harness, cx), Route::Platform("claude-code".into()));
    click_on(cx, "project-beta");
    assert_eq!(route(&harness, cx), Route::Project("beta".into()));

    press(cx, "alt-left");
    assert_eq!(route(&harness, cx), Route::Platform("claude-code".into()));
    press(cx, "alt-left alt-left");
    assert_eq!(route(&harness, cx), Route::Central);
    press(cx, "alt-left");
    assert_eq!(route(&harness, cx), Route::Central, "nothing further back");
    press(cx, "alt-right");
    assert_eq!(route(&harness, cx), Route::Marketplace);
    click_on(cx, "nav-settings");
    press(cx, "alt-right");
    assert_eq!(
        route(&harness, cx),
        Route::Settings,
        "a new route clears forward"
    );
}

#[gpui::test]
fn rail_rows_still_navigate(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    press(cx, "ctrl-b");
    click_on(cx, "nav-usage");
    assert_eq!(route(&harness, cx), Route::Usage);
    click_on(cx, "platform-universal-agents");
    assert_eq!(
        route(&harness, cx),
        Route::Platform("universal-agents".into())
    );
}

#[gpui::test]
fn a_failed_ssh_switch_names_the_target_after_the_spinner_stops(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    harness
        .target
        .update(cx, |model, cx| model.switch("ssh-lab", cx));
    settle(cx, |cx| {
        harness.target.read(cx).state().switching().is_none()
    });
    assert_eq!(
        support::ui::toast_messages(cx),
        ["Could not switch to Test Lab"]
    );
}

#[gpui::test]
fn a_target_switch_reloads_and_leaves_platform_routes(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    click_on(cx, "platform-claude-code");
    let before = harness
        .platform_source
        .snapshots
        .load(std::sync::atomic::Ordering::SeqCst);
    harness
        .target
        .update(cx, |model, cx| model.switch("wsl-ubuntu", cx));
    settle(cx, |cx| {
        harness.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    settle(cx, |cx| !harness.platforms.read(cx).is_refreshing());
    assert_eq!(route(&harness, cx), Route::Central);
    let after = harness
        .platform_source
        .snapshots
        .load(std::sync::atomic::Ordering::SeqCst);
    assert!(after > before, "platforms reloaded for the new target");
}
