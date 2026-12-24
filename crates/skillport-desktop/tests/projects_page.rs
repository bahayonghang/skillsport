//! Projects, opened from the actual shell and routed through the shared model.
#[path = "projects_page/available.rs"]
mod available;
#[path = "projects_page/detail.rs"]
mod detail;
#[path = "projects_page/dialog.rs"]
mod dialog;
#[path = "projects_page/fixture.rs"]
mod fixture;
#[path = "projects_page/list.rs"]
mod list;
mod support;
#[path = "projects_page/switches.rs"]
mod switches;
use gpui::{TestAppContext, VisualTestContext};
use skillport_desktop::shell::route::Route;
use support::{
    shell::{mount_shell, settle, Platforms},
    ui::{click, redraw},
};

fn wait(cx: &mut VisualTestContext, tag: &'static str) {
    for _ in 0..200 {
        redraw(cx);
        if cx.debug_bounds(tag).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("not drawn: {tag}");
}
fn tap(cx: &mut VisualTestContext, tag: &'static str) {
    wait(cx, tag);
    let p = cx.debug_bounds(tag).unwrap().center();
    click(cx, p.x, p.y);
}

/// The platform filter starts folded in a window of this width.
fn open_filter(cx: &mut VisualTestContext) {
    wait(cx, "project-facets-toggle");
    if cx.debug_bounds("project-facets").is_none() {
        tap(cx, "project-facets-toggle");
    }
    wait(cx, "project-cli-universal-agents");
}

/// “More” of the open project: Rename, then Remove.
fn more(cx: &mut VisualTestContext, keys: &str) {
    tap(cx, "project-more");
    support::ui::press(cx, keys);
}

#[gpui::test]
fn projects_list_opens_detail_keeps_empty_targets_and_rescans(cx: &mut TestAppContext) {
    let (h, cx) = mount_shell(cx, Platforms::default());
    tap(cx, "nav-projects");
    wait(cx, "projects-pin-alpha");
    let right =
        |cx: &mut VisualTestContext, tag: &'static str| cx.debug_bounds(tag).unwrap().right();
    assert_eq!(
        right(cx, "projects-pin-alpha"),
        right(cx, "projects-pin-beta")
    );
    tap(cx, "projects-pin-alpha");
    settle(cx, |cx| {
        h.projects
            .read(cx)
            .projects()
            .iter()
            .any(|p| p.id == "alpha" && p.pinned)
    });
    tap(cx, "projects-open-alpha");
    assert_eq!(
        h.view.read_with(cx, |s, _| s.route().clone()),
        Route::Project("alpha".into())
    );
    open_filter(cx);
    tap(cx, "project-cli-kiro");
    wait(cx, "project-empty");
    tap(cx, "project-rescan");
    settle(cx, |cx| {
        h.projects
            .read(cx)
            .projects()
            .iter()
            .any(|p| p.id == "alpha" && p.skill_count == 4)
    });
    tap(cx, "project-back");
    wait(cx, "projects-open-beta");
}

#[gpui::test]
fn folder_picker_cancel_add_rename_and_remove_with_files_kept(cx: &mut TestAppContext) {
    use support::ui::press;
    let (h, cx) = mount_shell(cx, Platforms::default());
    tap(cx, "nav-projects");
    tap(cx, "projects-add");
    cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        None
    });
    redraw(cx);
    assert_eq!(h.projects.read_with(cx, |m, _| m.projects().len()), 3);
    tap(cx, "projects-add");
    cx.simulate_path_prompt_response(|_| Some(vec!["C:/workspace/garden".into()]));
    wait(cx, "project-rescan");
    assert_eq!(
        h.view.read_with(cx, |s, _| s.route().clone()),
        Route::Project("garden".into())
    );
    h.projects.update(cx, |m, cx| {
        m.on_scanned(
            &skillport_core::services::projects::ProjectScannedPayload {
                project_id: "garden".into(),
                skill_count: 0,
            },
            cx,
        )
    });
    assert!(cx.debug_bounds("project-rename").is_none());
    more(cx, "home enter");
    tap(cx, "project-new-name");
    press(cx, "secondary-a");
    cx.simulate_input("  Spring  ");
    tap(cx, "project-confirm");
    settle(cx, |cx| {
        h.projects
            .read(cx)
            .projects()
            .iter()
            .any(|p| p.id == "garden" && p.name == "Spring")
    });
    more(cx, "end enter");
    tap(cx, "project-confirm");
    wait(cx, "projects-open-alpha");
    assert_eq!(h.projects.read_with(cx, |m, _| m.projects().len()), 3);
    assert_eq!(
        h.view.read_with(cx, |s, _| s.route().clone()),
        Route::Projects
    );
}

#[gpui::test]
fn project_install_copies_to_universal_and_uninstalls_only_that_skill(cx: &mut TestAppContext) {
    use skillport_core::{
        events::NoopEventSink, runtime, services::projects::add_project_impl, test_support,
    };
    use skillport_desktop::{core_state::CoreState, models::projects::CoreProjectsSource};
    use std::sync::Arc;
    use support::shell::{mount_shell_with, ShellOptions};
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("workspace");
    let file = workspace.join(".agents/skills/alpha-skill/SKILL.md");
    std::fs::create_dir(&workspace).unwrap();
    let central = dir.path().join("central/alpha-skill");
    let (state, id) = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = test_support::app_state(test_support::mem_pool().await);
            test_support::seed_central_skill(
                &state.db,
                &central,
                "alpha-skill",
                "Reviews pull requests",
            )
            .await;
            let id = add_project_impl(&state.db, &workspace.to_string_lossy())
                .await
                .unwrap()
                .id;
            (state, id)
        }))
        .unwrap();
    let core = CoreState::pending();
    assert!(core.install(state));
    let source = Arc::new(CoreProjectsSource::new(core, Arc::new(NoopEventSink)));
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            project_source: Some(source),
            ..Default::default()
        },
    );
    h.view.update(cx, |s, cx| {
        s.navigate(Route::Project(id.clone().into()), cx)
    });
    open_filter(cx);
    tap(cx, "project-install");
    tap(cx, "project-install-confirm");
    tap(cx, "project-install-search");
    cx.simulate_input("pull");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(75));
    tap(cx, "project-pick-alpha-skill");
    tap(cx, "project-target-kiro");
    tap(cx, "project-copy");
    tap(cx, "project-install-confirm");
    fixture::grouped(cx, "alpha-skill", "installed");
    assert!(file.is_file());
    assert!(!dir
        .path()
        .join("workspace/.kiro/skills/alpha-skill")
        .exists());
    assert!(!file.parent().unwrap().is_symlink());
    let pos = cx.debug_bounds("skill-card-alpha-skill").unwrap().center();
    click(cx, pos.x, pos.y);
    assert_eq!(support::ui::modal_ids(cx), ["skill-detail"]);
    support::ui::press(cx, "escape");
    assert!(support::ui::modal_ids(cx).is_empty(), "exactly one detail");
    support::ui::press(cx, "enter");
    assert_eq!(
        support::ui::modal_ids(cx),
        ["skill-detail"],
        "the card has the keyboard again"
    );
    support::ui::press(cx, "escape");
    cx.simulate_mouse_move(pos, None, gpui::Modifiers::default());
    tap(cx, "skill-card-action-alpha-skill-1");
    assert_eq!(support::ui::modal_ids(cx), ["project-removal"]);
    tap(cx, "project-confirm");
    settle(cx, |cx| {
        h.projects
            .read(cx)
            .layout(&id)
            .is_some_and(|layout| layout.installed.is_empty())
    });
    assert!(!file.exists());
}

#[gpui::test]
fn opening_detail_while_the_sidebar_is_still_loading_reads_the_arriving_project(
    cx: &mut TestAppContext,
) {
    use std::sync::{Arc, Mutex};
    use support::shell::{mount_shell_with, ShellOptions};
    let gate = Arc::new(Mutex::new(false));
    let (_, cx) = mount_shell_with(
        cx,
        ShellOptions {
            projects_open: Some(gate.clone()),
            start: Route::Project("alpha".into()),
            ..Default::default()
        },
    );
    *gate.lock().unwrap() = true;
    open_filter(cx);
}

#[gpui::test]
fn failed_scan_reports_failure_and_leaves_retry_available(cx: &mut TestAppContext) {
    let (h, cx) = mount_shell(cx, Platforms::default());
    wait(cx, "project-gamma");
    if let (Some(ctx_bounds), Some(row_bounds)) = (
        cx.debug_bounds("sidebar-context"),
        cx.debug_bounds("project-gamma"),
    ) {
        if row_bounds.bottom() > ctx_bounds.bottom() {
            cx.simulate_event(gpui::ScrollEvent {
                position: ctx_bounds.center(),
                delta: gpui::ScrollDelta::Pixels(gpui::point(
                    gpui::Pixels::ZERO,
                    ctx_bounds.bottom() - row_bounds.bottom() - gpui::px(16.),
                )),
                ..Default::default()
            });
            redraw(cx);
        }
    }
    tap(cx, "project-gamma");
    tap(cx, "project-rescan");
    settle(cx, |cx| h.projects.read(cx).last_error().is_some());
    assert!(!support::ui::toast_messages(cx).is_empty());
    assert!(!h.projects.read_with(cx, |m, _| m.is_scanning("gamma")));
    wait(cx, "project-rescan");
}
