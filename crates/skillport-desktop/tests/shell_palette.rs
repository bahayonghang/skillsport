//! The command palette and the shortcuts sheet in the real shell (W1-08):
//! `Ctrl+K` / the title-bar trigger, background search over skills,
//! platforms, projects, pages and commands, keyboard selection and running,
//! the Central load status, and `?` / `Ctrl+/` for the sheet.

mod support;

use std::{cell::RefCell, rc::Rc};

use gpui::{Entity, SharedString, TestAppContext, VisualTestContext};
use skillport_desktop::shell::palette::{
    self, CentralCommand, CentralPaletteInput, CommandPalette, GroupByMode, PaletteInput,
    DIALOG_KEY,
};
use skillport_desktop::shell::route::Route;
use skillport_desktop::shell::search::SearchGroup;
use skillport_desktop::shell::shortcuts_sheet::SHEET_KEY;
use support::shell::{mount_shell, mount_shell_with, settle, Harness, Platforms, ShellOptions};
use support::ui::{click, modal_ids, press, redraw};

/// The shell with Central loaded and its skills indexed.
fn ready(cx: &mut TestAppContext) -> (Harness, &mut VisualTestContext) {
    let (harness, cx) = mount_shell(cx, Platforms::default());
    let central = harness.central.clone();
    settle(cx, |cx| central.read(cx).skills().is_some());
    redraw(cx);
    (harness, cx)
}

fn open(cx: &mut VisualTestContext, key: &str) -> bool {
    redraw(cx);
    modal_ids(cx).contains(&SharedString::from(key.to_string()))
}

fn palette(harness: &Harness, cx: &mut VisualTestContext) -> Entity<CommandPalette> {
    redraw(cx);
    let view = harness.view.clone();
    cx.update(|window, cx| view.read(cx).palette(window, cx))
        .expect("the palette is open")
}

fn route(harness: &Harness, cx: &mut VisualTestContext) -> Route {
    let view = harness.view.clone();
    cx.update(|_, cx| view.read(cx).route().clone())
}

/// `(group, key)` of every hit, in display order.
fn hits(
    palette: &Entity<CommandPalette>,
    cx: &mut VisualTestContext,
) -> Vec<(SearchGroup, String)> {
    redraw(cx);
    cx.update(|_, cx| {
        palette
            .read(cx)
            .hits()
            .map(|hit| (hit.group, hit.key.to_string()))
            .collect()
    })
}

fn highlighted(
    palette: &Entity<CommandPalette>,
    cx: &mut VisualTestContext,
) -> (SearchGroup, String) {
    redraw(cx);
    cx.update(|_, cx| {
        let hit = palette
            .read(cx)
            .highlighted()
            .expect("a highlighted hit")
            .clone();
        (hit.group, hit.key.to_string())
    })
}

/// Type into the focused field, then let the background search finish.
fn type_text(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    redraw(cx);
}

fn click_on(cx: &mut VisualTestContext, selector: &'static str) {
    redraw(cx);
    let center = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
        .center();
    click(cx, center.x, center.y);
}

fn shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    redraw(cx);
    cx.debug_bounds(selector).is_some()
}

// ── Opening and closing ───────────────────────────────────────────

#[gpui::test]
fn ctrl_k_opens_the_palette_with_the_search_field_focused(cx: &mut TestAppContext) {
    let (harness, cx) = ready(cx);
    press(cx, "ctrl-k");
    assert!(open(cx, DIALOG_KEY));
    // Typing goes straight into the field.
    type_text(cx, "gamma");
    let palette = palette(&harness, cx);
    assert_eq!(
        cx.update(|_, cx| palette.read(cx).query().to_string()),
        "gamma"
    );
    assert_eq!(
        hits(&palette, cx),
        [(SearchGroup::Projects, "gamma".to_string())]
    );
}

#[gpui::test]
fn ctrl_k_and_escape_close_it_and_shell_keys_work_again(cx: &mut TestAppContext) {
    let (_, cx) = ready(cx);
    press(cx, "ctrl-k");
    assert!(open(cx, DIALOG_KEY));
    press(cx, "ctrl-k");
    assert!(!open(cx, DIALOG_KEY), "Ctrl+K inside the palette closes it");

    press(cx, "ctrl-k");
    assert!(open(cx, DIALOG_KEY));
    press(cx, "escape");
    assert!(!open(cx, DIALOG_KEY), "Escape closes it");
    // Focus went back into the shell: its keys reach it again.
    press(cx, "ctrl-k");
    assert!(open(cx, DIALOG_KEY));
}

#[gpui::test]
fn the_title_bar_trigger_opens_the_palette(cx: &mut TestAppContext) {
    let (_, cx) = ready(cx);
    click_on(cx, "title-search");
    assert!(open(cx, DIALOG_KEY));
}

// ── Search ───────────────────────────────────────────────────────

#[gpui::test]
fn nothing_typed_lists_commands_pages_skills_platforms_and_projects(cx: &mut TestAppContext) {
    let (harness, cx) = ready(cx);
    press(cx, "ctrl-k");
    let palette = palette(&harness, cx);
    let all = hits(&palette, cx);
    let groups: Vec<SearchGroup> =
        all.iter()
            .map(|(group, _)| *group)
            .fold(Vec::new(), |mut groups, group| {
                if groups.last() != Some(&group) {
                    groups.push(group);
                }
                groups
            });
    assert_eq!(
        groups,
        [
            SearchGroup::Actions,
            SearchGroup::Pages,
            SearchGroup::Skills,
            SearchGroup::Platforms,
            SearchGroup::Projects,
        ]
    );
    assert!(all.contains(&(SearchGroup::Skills, "alpha-skill".to_string())));
    assert!(all.contains(&(SearchGroup::Actions, "refresh-central".to_string())));
    assert!(shown(cx, "palette-row-0"));
}

#[gpui::test]
fn a_palette_opened_before_platforms_and_projects_load_tracks_both(cx: &mut TestAppContext) {
    let platforms = Platforms::default();
    let gate = platforms.open.clone();
    *gate.lock().unwrap() = false;
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            platforms,
            projects_open: Some(gate.clone()),
            ..ShellOptions::default()
        },
    );
    press(cx, "ctrl-k");
    let palette = palette(&harness, cx);
    let has_group =
        |cx: &mut VisualTestContext, group| hits(&palette, cx).iter().any(|(g, _)| *g == group);
    assert!(!has_group(cx, SearchGroup::Platforms));
    assert!(!has_group(cx, SearchGroup::Projects));
    *gate.lock().unwrap() = true;
    settle(cx, |cx| {
        harness.platforms.read(cx).central_count().is_some()
            && !harness.projects.read(cx).projects().is_empty()
    });
    assert!(has_group(cx, SearchGroup::Platforms));
    assert!(has_group(cx, SearchGroup::Projects));
    *gate.lock().unwrap() = false;
    harness
        .target
        .update(cx, |model, cx| model.switch("wsl-ubuntu", cx));
    settle(cx, |cx| {
        harness.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    assert!(!has_group(cx, SearchGroup::Platforms));
    assert!(!has_group(cx, SearchGroup::Projects));
    type_text(cx, "gamma");
    *gate.lock().unwrap() = true;
    settle(cx, |cx| {
        harness.platforms.read(cx).central_count().is_some()
    });
    // Discover indexes the local disk only. A remote refresh must not
    // reintroduce a local path, even with a matching query already open.
    assert!(harness
        .projects
        .read_with(cx, |model, _| model.projects().is_empty()));
    assert!(!has_group(cx, SearchGroup::Projects));
    harness
        .target
        .update(cx, |model, cx| model.switch("local", cx));
    settle(cx, |cx| !harness.projects.read(cx).projects().is_empty());
    press(cx, "enter");
    assert_eq!(route(&harness, cx), Route::Project("gamma".into()));
}

#[gpui::test]
fn typing_filters_every_group_and_ranks_label_matches_first(cx: &mut TestAppContext) {
    let (harness, cx) = ready(cx);
    press(cx, "ctrl-k");
    type_text(cx, "alpha");
    let palette = palette(&harness, cx);
    assert!(!cx.update(|_, cx| palette.read(cx).is_searching()));
    assert_eq!(
        hits(&palette, cx),
        [
            (SearchGroup::Skills, "alpha-skill".to_string()),
            (SearchGroup::Projects, "alpha".to_string()),
        ]
    );
    // Descriptions are searched too.
    press(cx, "secondary-a backspace");
    type_text(cx, "pull requests");
    assert_eq!(
        hits(&palette, cx),
        [(SearchGroup::Skills, "alpha-skill".to_string())]
    );

    press(cx, "secondary-a backspace");
    type_text(cx, "zzz-nothing");
    assert!(hits(&palette, cx).is_empty());
    assert!(shown(cx, "palette-empty"));
}

// ── Keyboard selection and running ───────────────────────────────

#[gpui::test]
fn pending_input_cannot_run_the_previous_highlight_or_row(cx: &mut TestAppContext) {
    use skillport_desktop::ui::InputEvent;

    let (harness, cx) = ready(cx);
    press(cx, "ctrl-k");
    let palette = palette(&harness, cx);
    // Dispatch a change without pumping the background executor between
    // typing and selecting. The initial highlight is the rescan action.
    cx.update(|window, cx| {
        let field = palette.read(cx).input().clone();
        field.update(cx, |field, cx| {
            field.set_value("settings", window, cx);
            cx.emit(InputEvent::Change);
        });
    });
    cx.update(|window, cx| {
        palette.update(cx, |palette, cx| {
            assert!(palette.is_searching());
            palette.run_highlighted(window, cx);
            palette.run_index(0, window, cx);
            assert!(palette.highlighted().is_none());
        });
    });
    assert!(open(cx, DIALOG_KEY));
    press(cx, "enter");
    assert_eq!(route(&harness, cx), Route::Settings);
}

#[gpui::test]
fn arrows_move_the_highlight_and_wrap(cx: &mut TestAppContext) {
    let (harness, cx) = ready(cx);
    press(cx, "ctrl-k");
    type_text(cx, "alpha");
    let palette = palette(&harness, cx);
    assert_eq!(highlighted(&palette, cx).1, "alpha-skill");
    press(cx, "down");
    assert_eq!(highlighted(&palette, cx).1, "alpha");
    press(cx, "down");
    assert_eq!(
        highlighted(&palette, cx).1,
        "alpha-skill",
        "wraps to the top"
    );
    press(cx, "up");
    assert_eq!(highlighted(&palette, cx).1, "alpha", "wraps to the bottom");
    assert_eq!(
        cx.update(|_, cx| palette.read(cx).query().to_string()),
        "alpha"
    );
}

#[gpui::test]
fn enter_on_a_project_platform_or_page_navigates_and_closes(cx: &mut TestAppContext) {
    let (harness, cx) = ready(cx);
    press(cx, "ctrl-k");
    type_text(cx, "gamma");
    press(cx, "enter");
    assert!(!open(cx, DIALOG_KEY));
    assert_eq!(route(&harness, cx), Route::Project("gamma".into()));

    press(cx, "ctrl-k");
    type_text(cx, "kiro");
    let palette = palette(&harness, cx);
    assert_eq!(
        highlighted(&palette, cx),
        (SearchGroup::Platforms, "kiro".to_string())
    );
    press(cx, "enter");
    assert_eq!(route(&harness, cx), Route::Platform("kiro".into()));

    press(cx, "ctrl-k");
    type_text(cx, "settings");
    let palette = self::palette(&harness, cx);
    assert_eq!(highlighted(&palette, cx).0, SearchGroup::Pages);
    press(cx, "enter");
    assert_eq!(route(&harness, cx), Route::Settings);
}

#[gpui::test]
fn enter_on_a_skill_visits_its_detail_then_returns(cx: &mut TestAppContext) {
    let (harness, cx) = ready(cx);
    harness
        .view
        .update(cx, |shell, cx| shell.navigate(Route::Settings, cx));
    press(cx, "ctrl-k");
    type_text(cx, "alpha-skill");
    press(cx, "enter");
    assert_eq!(
        route(&harness, cx),
        Route::Skill(skillport_desktop::models::detail::SkillKey::central(
            "alpha-skill"
        ))
    );
    press(cx, "alt-left");
    assert_eq!(route(&harness, cx), Route::Settings);
}

#[gpui::test]
fn enter_on_a_command_runs_it_after_the_palette_closes(cx: &mut TestAppContext) {
    let (harness, cx) = ready(cx);
    harness.store.take();
    press(cx, "ctrl-k");
    type_text(cx, "collapse sidebar");
    let palette = palette(&harness, cx);
    assert_eq!(
        highlighted(&palette, cx),
        (SearchGroup::Actions, "toggle-sidebar".to_string())
    );
    press(cx, "enter");
    assert!(!open(cx, DIALOG_KEY));
    assert_eq!(
        harness.store.take(),
        [("sidebar_collapsed_v2".to_string(), "true".to_string())]
    );
}

#[gpui::test]
fn clicking_a_row_runs_it(cx: &mut TestAppContext) {
    let (harness, cx) = ready(cx);
    press(cx, "ctrl-k");
    type_text(cx, "beta");
    click_on(cx, "palette-row-0");
    assert!(!open(cx, DIALOG_KEY));
    assert_eq!(route(&harness, cx), Route::Project("beta".into()));
}

#[gpui::test]
fn the_central_refresh_command_reloads_central(cx: &mut TestAppContext) {
    let (harness, cx) = ready(cx);
    let before = harness
        .central_loads
        .load(std::sync::atomic::Ordering::SeqCst);
    let scans_before = harness
        .platform_source
        .scans
        .load(std::sync::atomic::Ordering::SeqCst);
    press(cx, "ctrl-k");
    type_text(cx, "refresh central");
    press(cx, "enter");
    settle(cx, |_| {
        harness
            .central_loads
            .load(std::sync::atomic::Ordering::SeqCst)
            == before + 1
            && harness
                .platform_source
                .scans
                .load(std::sync::atomic::Ordering::SeqCst)
                == scans_before + 1
    });
}

#[gpui::test]
fn enter_dispatches_each_supported_central_command_to_the_page(cx: &mut TestAppContext) {
    let (harness, cx) = ready(cx);
    let received = Rc::new(RefCell::new(Vec::new()));
    for (query, expected) in [
        ("refresh central", CentralCommand::Refresh),
        (
            "save current view",
            CentralCommand::SaveCurrentView {
                default_name: "View name".into(),
            },
        ),
        ("create tag group", CentralCommand::CreateTagGroup),
        ("group by: none", CentralCommand::GroupBy(GroupByMode::None)),
        (
            "group by: repository",
            CentralCommand::GroupBy(GroupByMode::Repository),
        ),
        (
            "group by: owner",
            CentralCommand::GroupBy(GroupByMode::Owner),
        ),
        ("group by: tag", CentralCommand::GroupBy(GroupByMode::Tag)),
        (
            "group by: status",
            CentralCommand::GroupBy(GroupByMode::Status),
        ),
        // Search by an extra keyword. The only clear command opens a preview.
        ("wipe", CentralCommand::PreviewClearCentral),
    ] {
        let group = if expected == CentralCommand::GroupBy(GroupByMode::None) {
            GroupByMode::Tag
        } else {
            GroupByMode::None
        };
        let page = received.clone();
        let actions = CentralPaletteInput {
            can_save_current: true,
            create_tag_group: true,
            group: Some(group),
            clear_central: true,
        }
        .bind(move |command, _, _| page.borrow_mut().push(command));
        let input = PaletteInput {
            central: harness.central.clone(),
            skill_index: Default::default(),
            actions,
            platforms: harness.platforms.clone(),
            projects: harness.projects.clone(),
            navigate: Rc::new(|_, _, _| panic!("expected a Central command")),
        };
        cx.update(|window, cx| palette::open(input, window, cx));
        redraw(cx);
        type_text(cx, query);
        assert!(received.borrow().is_empty());
        press(cx, "enter");
        assert!(!open(cx, DIALOG_KEY));
        assert_eq!(received.take(), [expected], "{query}");
    }
}

// ── Central status ───────────────────────────────────────────────

#[gpui::test]
fn a_failed_target_load_drops_previous_skills_from_the_open_palette(cx: &mut TestAppContext) {
    let (harness, cx) = ready(cx);
    press(cx, "ctrl-k");
    let palette = palette(&harness, cx);
    type_text(cx, "alpha-skill");
    assert_eq!(highlighted(&palette, cx).0, SearchGroup::Skills);

    *harness.central_error.lock().unwrap() = Some("load failed");
    harness
        .target
        .update(cx, |model, cx| model.switch("wsl-ubuntu", cx));
    settle(cx, |cx| {
        harness.target.read(cx).state().active().id == "wsl-ubuntu"
            && harness.platforms.read(cx).central_count().is_some()
            && !harness.platforms.read(cx).is_refreshing()
            && matches!(
                harness.central.read(cx).state(),
                skillport_desktop::models::central::CentralListState::Failed(_)
            )
            && !palette.read(cx).is_searching()
    });
    assert!(hits(&palette, cx).is_empty());
    assert!(shown(cx, "palette-skills-error"));
    press(cx, "escape");
    press(cx, "ctrl-k");
    assert!(shown(cx, "palette-skills-error"));
}

#[gpui::test]
fn a_failed_central_load_shows_an_error_with_retry(cx: &mut TestAppContext) {
    let (harness, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_error: Some("database is locked"),
            ..ShellOptions::default()
        },
    );
    let central = harness.central.clone();
    settle(cx, |cx| {
        matches!(
            central.read(cx).state(),
            skillport_desktop::models::central::CentralListState::Failed(_)
        )
    });
    press(cx, "ctrl-k");
    assert!(shown(cx, "palette-skills-error"));
    // Pages and commands still search while skills are unavailable.
    let active = palette(&harness, cx);
    assert_eq!(
        cx.update(|_, cx| active.read(cx).skills_status(cx)),
        palette::SkillsStatus::Failed("The operation failed. See runtime logs for details.".into())
    );
    type_text(cx, "settings");
    let palette = palette(&harness, cx);
    assert_eq!(highlighted(&palette, cx).0, SearchGroup::Pages);

    *harness.central_error.lock().unwrap() = None;
    click_on(cx, "palette-retry");
    settle(cx, |cx| central.read(cx).skills().is_some());
    assert!(!shown(cx, "palette-skills-error"));
    assert_eq!(cx.update(|_, cx| palette.read(cx).skill_count()), 1);
}

// ── Shortcuts sheet ──────────────────────────────────────────────

#[gpui::test]
fn question_mark_and_ctrl_slash_toggle_the_shortcuts_sheet(cx: &mut TestAppContext) {
    let (_, cx) = ready(cx);
    press(cx, "?");
    assert!(open(cx, SHEET_KEY));
    assert!(shown(cx, "shortcut-command-palette"));
    press(cx, "?");
    assert!(!open(cx, SHEET_KEY));

    press(cx, "ctrl-/");
    assert!(open(cx, SHEET_KEY));
    press(cx, "ctrl-/");
    assert!(!open(cx, SHEET_KEY));

    press(cx, "ctrl-/");
    press(cx, "escape");
    assert!(!open(cx, SHEET_KEY));
}

#[gpui::test]
fn question_mark_types_in_the_palette_field(cx: &mut TestAppContext) {
    let (harness, cx) = ready(cx);
    press(cx, "ctrl-k");
    cx.simulate_keystrokes("?");
    redraw(cx);
    assert!(!open(cx, SHEET_KEY));
    let palette = palette(&harness, cx);
    assert_eq!(cx.update(|_, cx| palette.read(cx).query().to_string()), "?");
}

#[gpui::test]
fn the_palette_lists_the_shortcuts_command(cx: &mut TestAppContext) {
    let (_, cx) = ready(cx);
    press(cx, "ctrl-k");
    type_text(cx, "keyboard shortcuts");
    press(cx, "enter");
    assert!(!open(cx, DIALOG_KEY));
    assert!(open(cx, SHEET_KEY));
}
