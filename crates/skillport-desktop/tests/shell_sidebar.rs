//! The shell's sidebar in every state: expanded, rail (Ctrl+B and the title
//! bar toggle), narrow window, drag and keyboard resize, collapsible
//! sections, hide-empty platforms, project sort, first-load skeleton,
//! selection and `Alt+Left` / `Alt+Right` history, target switches.

mod support;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{
    point, px, size, Bounds, Modifiers, MouseButton, Pixels, ScrollDelta, ScrollEvent,
    TestAppContext, VisualTestContext,
};
use skillport_core::services::agents::AgentWithStatus;
use skillport_core::services::projects::{ProjectDto, SkillLocationId};
use skillport_desktop::models::core_future::CoreFuture;
use skillport_desktop::models::platforms::{PlatformSnapshot, PlatformSource};
use skillport_desktop::models::projects::{Change, Changed, Details, Preview, ProjectsSource};
use skillport_desktop::shell::route::Route;
use skillport_desktop::theme::tokens::{size as token_size, spacing};
use support::shell::{
    mount_shell, mount_shell_with, settle, Harness, Platforms, ShellOptions, WIDE,
};
use support::ui::{click, press, redraw};

fn box_of(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    redraw(cx);
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
}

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

const LONG_PLATFORMS: [(&str, &str, usize); 12] = [
    ("claude-code", "Claude Code", 5),
    ("kiro", "Kiro", 3),
    ("windsurf", "Windsurf", 4),
    ("zed", "Zed", 2),
    ("aider", "Aider", 6),
    ("qwen", "Qwen", 1),
    ("grok", "Grok", 2),
    ("junie", "Junie", 1),
    ("kilocode", "KiloCode", 3),
    ("trae", "Trae", 4),
    ("qoder", "Qoder", 2),
    ("augment", "Augment", 1),
];

fn make_agent(id: &str, name: &str) -> AgentWithStatus {
    AgentWithStatus {
        id: id.into(),
        display_name: name.into(),
        category: "coding".into(),
        global_skills_dir: format!("C:/fixture/{id}"),
        project_skills_dir: None,
        icon_name: None,
        is_detected: true,
        is_builtin: true,
        is_enabled: true,
    }
}

struct LongPlatforms(Arc<Mutex<bool>>);

impl Default for LongPlatforms {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(true)))
    }
}

impl PlatformSource for LongPlatforms {
    fn snapshot(&self) -> CoreFuture<PlatformSnapshot> {
        let gate = self.0.clone();
        Box::pin(async move {
            while !*gate.lock().unwrap() {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            let mut agents = vec![make_agent("central", "Central")];
            let mut counts = HashMap::from([("central".to_string(), 24)]);
            for (id, name, count) in LONG_PLATFORMS {
                agents.push(make_agent(id, name));
                counts.insert(id.to_string(), count);
            }
            Ok(PlatformSnapshot {
                agents,
                counts,
                collection_count: 3,
                ..PlatformSnapshot::default()
            })
        })
    }
    fn scan(&self) -> CoreFuture<()> {
        let gate = self.0.clone();
        Box::pin(async move {
            while !*gate.lock().unwrap() {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            Ok(())
        })
    }
}

struct LongProjects;

impl ProjectsSource for LongProjects {
    fn details(&self, _: String) -> CoreFuture<Details> {
        Box::pin(async {
            Ok(Details {
                summaries: Default::default(),
                layout: support::shell::project_layout(),
                last_scanned_at: None,
            })
        })
    }
    fn preview(&self, _: String, _: SkillLocationId) -> CoreFuture<Preview> {
        Box::pin(async { unreachable!("nothing is installed here") })
    }
    fn change(&self, _: Change) -> CoreFuture<Changed> {
        Box::pin(async { unreachable!("read-only fixture") })
    }
    fn list(&self) -> CoreFuture<Vec<ProjectDto>> {
        Box::pin(async {
            Ok((1..=12)
                .map(|i| ProjectDto {
                    id: format!("proj-{i:02}"),
                    path: format!("C:/work/proj-{i:02}"),
                    name: format!("Project {i:02}"),
                    pinned: i == 1,
                    added_at: "2026-01-01".into(),
                    last_scanned_at: None,
                    skill_count: i,
                })
                .collect())
        })
    }
    fn set_pinned(&self, _: String, _: bool) -> CoreFuture<()> {
        Box::pin(async { Ok(()) })
    }
    fn rescan(&self, _: String) -> CoreFuture<u32> {
        Box::pin(async { Ok(4) })
    }
}

fn long_shell_options(source: Arc<LongPlatforms>) -> ShellOptions {
    ShellOptions {
        platform_source: Some(source),
        project_source: Some(Arc::new(LongProjects)),
        ..ShellOptions::default()
    }
}

fn scroll_at(cx: &mut VisualTestContext, selector: &'static str, dy: Pixels) {
    let position = box_of(cx, selector).center();
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), dy)),
        ..Default::default()
    });
    redraw(cx);
    redraw(cx);
}

#[gpui::test]
fn gestalt_spacing_and_four_zone_footer_anchor(cx: &mut TestAppContext) {
    let (_harness, cx) = mount_shell(cx, Platforms::default());
    let intra_gap = box_of(cx, "nav-central").origin.y - box_of(cx, "nav-dashboard").bottom();
    let inter_gap =
        box_of(cx, "sidebar-group-sources").origin.y - box_of(cx, "sidebar-group-library").bottom();
    let zone2_to_zone3 = box_of(cx, "sidebar-platforms").origin.y - box_of(cx, "nav-logs").bottom();
    let context_gap =
        box_of(cx, "sidebar-projects").origin.y - box_of(cx, "sidebar-platforms").bottom();
    let sidebar = box_of(cx, "sidebar");
    let context = box_of(cx, "sidebar-context");
    let footer = box_of(cx, "sidebar-footer");
    let settings = box_of(cx, "nav-settings");

    assert_eq!(intra_gap, spacing::XS);
    assert_eq!(inter_gap, spacing::GROUP_GAP);
    assert!(inter_gap > intra_gap);
    assert_eq!(zone2_to_zone3, spacing::GROUP_GAP);
    assert_eq!(context_gap, spacing::GROUP_GAP);
    assert_eq!(footer.origin.y, context.bottom());
    assert_eq!(
        footer.size.height,
        token_size::HAIRLINE + spacing::SM * 2. + token_size::NAV_ROW,
        "1 px divider + vertical padding + 32 px Settings row"
    );
    assert_eq!(footer.bottom(), sidebar.bottom());
    assert!(settings.bottom() <= sidebar.bottom());
}

#[gpui::test]
fn zone3_scrolls_independently_on_720px_viewport_while_primary_nav_and_settings_stay_fixed(
    cx: &mut TestAppContext,
) {
    let (_harness, cx) =
        mount_shell_with(cx, long_shell_options(Arc::new(LongPlatforms::default())));
    cx.simulate_resize(size(px(1200.), px(720.)));
    redraw(cx);
    assert!(shown(cx, "sidebar-primary") && shown(cx, "sidebar-context"));
    assert!(!shown(cx, "sidebar-scroll"));

    let fixed_before = [
        top(cx, "nav-dashboard"),
        top(cx, "nav-central"),
        top(cx, "nav-logs"),
        top(cx, "sidebar-footer"),
        top(cx, "nav-settings"),
    ];
    let platforms_before = top(cx, "platforms-toggle");
    let claude_before = top(cx, "platform-claude-code");
    assert!(box_of(cx, "nav-settings").bottom() <= box_of(cx, "sidebar").bottom());

    scroll_at(cx, "sidebar-context", px(-240.));

    assert_eq!(
        [
            top(cx, "nav-dashboard"),
            top(cx, "nav-central"),
            top(cx, "nav-logs"),
            top(cx, "sidebar-footer"),
            top(cx, "nav-settings"),
        ],
        fixed_before
    );
    assert!(top(cx, "platforms-toggle") < platforms_before);
    assert!(top(cx, "platform-claude-code") < claude_before);
}

#[gpui::test]
fn ultra_short_viewport_falls_back_to_combined_scroll_without_clipping_settings(
    cx: &mut TestAppContext,
) {
    let (_harness, cx) =
        mount_shell_with(cx, long_shell_options(Arc::new(LongPlatforms::default())));
    for height in [520., 480.] {
        cx.simulate_resize(size(px(1200.), px(height)));
        redraw(cx);
        assert!(shown(cx, "sidebar-scroll"), "combined scroll at {height}px");
        assert!(!shown(cx, "sidebar-primary") && !shown(cx, "sidebar-context"));
        assert!(box_of(cx, "nav-settings").bottom() <= box_of(cx, "sidebar").bottom());
    }

    let dashboard_before = top(cx, "nav-dashboard");
    let settings_before = top(cx, "nav-settings");
    scroll_at(cx, "sidebar-scroll", px(-200.));
    assert!(top(cx, "nav-dashboard") < dashboard_before);
    assert_eq!(top(cx, "nav-settings"), settings_before);
}

#[gpui::test]
fn platforms_and_projects_chevrons_align_across_widths_and_background_refresh(
    cx: &mut TestAppContext,
) {
    let source = Arc::new(LongPlatforms::default());
    let (harness, cx) = mount_shell_with(cx, long_shell_options(source.clone()));
    cx.simulate_resize(size(px(1200.), px(900.)));
    redraw(cx);

    let assert_aligned = |cx: &mut VisualTestContext, label: &str| {
        let p_chevron = box_of(cx, "platforms-toggle-chevron");
        let j_chevron = box_of(cx, "projects-toggle-chevron");
        assert_eq!(p_chevron.origin.x, j_chevron.origin.x, "chevron X {label}");
        assert_eq!(p_chevron.size.width, j_chevron.size.width);
        assert_eq!(
            box_of(cx, "platforms-toggle").origin.x,
            box_of(cx, "nav-projects").origin.x,
            "title axis {label}"
        );
        let p_menu = box_of(cx, "platforms-options");
        let j_menu = box_of(cx, "projects-sort");
        assert_eq!(p_menu.origin.x, j_menu.origin.x);
        assert_eq!(p_menu.size.width, j_menu.size.width);
    };

    assert_aligned(cx, "default 232px");
    click_on(cx, "platforms-toggle");
    assert_aligned(cx, "platforms collapsed");
    click_on(cx, "platforms-toggle");

    click_on(cx, "sidebar-resize");
    press(cx, "right right right right right right");
    assert_eq!(width(cx, "sidebar"), px(280.));
    assert_aligned(cx, "resized 280px");

    *source.0.lock().unwrap() = false;
    harness.platforms.update(cx, |model, cx| model.rescan(cx));
    redraw(cx);
    assert!(shown(cx, "platforms-toggle-busy") && shown(cx, "platform-claude-code"));
    assert_aligned(cx, "during refresh");

    *source.0.lock().unwrap() = true;
    settle(cx, |cx| !harness.platforms.read(cx).is_refreshing());
    assert!(!shown(cx, "platforms-toggle-busy"));
    assert_aligned(cx, "after refresh");
}

#[gpui::test]
fn strict_759_760_761_collapse_boundary_without_polluting_persisted_preference(
    cx: &mut TestAppContext,
) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    for (w, expected) in [(761., 232.), (760., 232.), (759., 52.)] {
        cx.simulate_resize(size(px(w), px(720.)));
        redraw(cx);
        assert_eq!(width(cx, "sidebar"), px(expected), "width at {w}px");
    }
    press(cx, "ctrl-b");
    assert_eq!(width(cx, "sidebar"), px(232.));
    assert!(writes(&harness).is_empty());

    cx.simulate_resize(size(px(760.), px(720.)));
    redraw(cx);
    assert_eq!(width(cx, "sidebar"), px(232.));
    cx.simulate_resize(size(px(759.), px(720.)));
    redraw(cx);
    assert_eq!(width(cx, "sidebar"), px(52.));
    assert!(writes(&harness).is_empty());
}

#[gpui::test]
fn transient_narrow_expand_preserves_persisted_collapsed_preference(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            stored_settings: HashMap::from([("sidebar_collapsed_v2".into(), "true".into())]),
            ..ShellOptions::default()
        },
    );
    for w in [761., 760., 759.] {
        cx.simulate_resize(size(px(w), px(720.)));
        redraw(cx);
        assert_eq!(width(cx, "sidebar"), px(52.), "persisted rail at {w}px");
    }
    press(cx, "ctrl-b");
    assert_eq!(width(cx, "sidebar"), px(232.));
    assert!(writes(&harness).is_empty());

    cx.simulate_resize(size(px(760.), px(720.)));
    redraw(cx);
    assert_eq!(width(cx, "sidebar"), px(52.));
    assert!(writes(&harness).is_empty());
}

#[gpui::test]
fn selection_indicator_rail_slots_and_keyboard_activation(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    assert_eq!(
        box_of(cx, "nav-central-indicator").size.width,
        token_size::SELECTION_BAR
    );
    assert!(!shown(cx, "nav-dashboard-indicator"));

    click_on(cx, "nav-marketplace");
    assert_eq!(route(&harness, cx), Route::Marketplace);
    assert_eq!(
        box_of(cx, "nav-marketplace-indicator").size.width,
        token_size::SELECTION_BAR
    );
    assert!(!shown(cx, "nav-central-indicator"));

    press(cx, "ctrl-b");
    assert_eq!(width(cx, "sidebar"), token_size::SIDEBAR_RAIL_W);
    let expected_x =
        box_of(cx, "sidebar").origin.x + (token_size::SIDEBAR_RAIL_W - token_size::CONTROL_H) / 2.;
    for entry in FIXED {
        let row = box_of(cx, entry);
        assert_eq!(row.size.width, token_size::CONTROL_H, "{entry} rail width");
        assert_eq!(row.size.height, token_size::NAV_ROW, "{entry} rail height");
        assert_eq!(row.origin.x, expected_x, "{entry} centered in 52px rail");
    }
    assert_eq!(
        box_of(cx, "nav-marketplace-indicator").size.width,
        token_size::SELECTION_BAR
    );

    let target = box_of(cx, "nav-rules").center();
    cx.simulate_mouse_down(target, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(target, MouseButton::Left, Modifiers::default());
    redraw(cx);
    press(cx, "tab enter");
    assert_eq!(route(&harness, cx), Route::Usage);
    assert_eq!(
        box_of(cx, "nav-usage-indicator").size.width,
        token_size::SELECTION_BAR
    );
}
