//! Collections interactions use only a disposable test database and platform roots.
mod support;
use gpui::{TestAppContext, VisualTestContext};
use skillport_core::{db, operations::collections as ops, paths, runtime, test_support};
use skillport_desktop::{
    core_state::CoreState, models::detail::DetailServices, shell::route::Route,
};
use support::shell::{mount_shell_with, ShellOptions};
use support::ui::{bounds, click, modal_ids, press, redraw};

fn wait(cx: &mut VisualTestContext, id: &'static str) {
    for _ in 0..300 {
        redraw(cx);
        if cx.debug_bounds(id).is_some() {
            return;
        }
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(30));
        std::thread::sleep(std::time::Duration::from_millis(6));
    }
    panic!("missing {id}, modals {:?}", modal_ids(cx))
}
fn tap(cx: &mut VisualTestContext, id: &'static str) {
    wait(cx, id);
    let p = cx.debug_bounds(id).unwrap().center();
    click(cx, p.x, p.y)
}
fn hover(cx: &mut VisualTestContext, id: &'static str) {
    wait(cx, id);
    let p = cx.debug_bounds(id).unwrap().center();
    cx.simulate_mouse_move(p, None, gpui::Modifiers::default());
    redraw(cx);
}

#[gpui::test]
fn collection_workflow(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    paths::set_app_data_dir_override(dir.path()).unwrap();
    let core = CoreState::pending();
    let state = cx
        .foreground_executor()
        .block_test(runtime::spawn(async {
            let state = test_support::app_state(test_support::mem_pool().await);
            for agent in db::get_all_agents(&state.db).await.unwrap() {
                let root = if agent.id == "central" {
                    paths::central_skills_dir()
                } else {
                    paths::app_data_dir().join("platforms").join(&agent.id)
                };
                test_support::set_agent_dir(&state.db, &agent.id, &root).await;
                if agent.id == "kiro" {
                    std::fs::create_dir_all(root.parent().unwrap()).unwrap();
                    std::fs::write(root, "blocked fixture").unwrap();
                }
            }
            for id in ["alpha", "beta"] {
                test_support::seed_central_skill(
                    &state.db,
                    &paths::central_skills_dir().join(id),
                    id,
                    "fixture",
                )
                .await;
                let col = ops::create_collection(&state, id.into(), None)
                    .await
                    .unwrap();
                ops::add_skill_to_collection(&state, col.id, id.into())
                    .await
                    .unwrap();
            }
            state
        }))
        .unwrap();
    assert!(core.install(state));
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core.clone()),
            ..Default::default()
        },
    );
    cx.update(|_, cx| {
        DetailServices::install(
            core.clone(),
            h.platforms.clone(),
            h.central.clone(),
            h.target.clone(),
            cx,
        )
    });
    tap(cx, "nav-collections");
    wait(cx, "collection-row-0");
    wait(cx, "collection-row-1");
    wait(cx, "collection-members");
    let first = if cx.debug_bounds("skill-card-alpha").is_some() {
        "skill-card-alpha"
    } else {
        "skill-card-beta"
    };
    wait(cx, first);
    tap(cx, "collection-row-1");
    let second = if first == "skill-card-alpha" {
        "skill-card-beta"
    } else {
        "skill-card-alpha"
    };
    tap(
        cx,
        if second == "skill-card-alpha" {
            "skill-card-name-alpha"
        } else {
            "skill-card-name-beta"
        },
    );
    wait(cx, "detail-collections");
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    let detail_surface = cx.debug_bounds("modal-surface").unwrap();
    let detail_header = cx.debug_bounds("detail-modal-header").unwrap();
    assert!(
        (detail_header.origin.y - detail_surface.origin.y).abs() <= gpui::px(2.),
        "collections detail modal must have a single merged header"
    );
    assert!(
        (detail_surface.origin.x - (gpui::px(1200.) - detail_surface.right())).abs()
            <= gpui::px(2.),
        "collections detail modal must be centered: {detail_surface:?}"
    );
    assert_eq!(
        cx.read(|cx| h.view.read(cx).route().clone()),
        Route::Collections
    );
    wait(cx, "detail-modal-install");
    tap(cx, "detail-modal-install");
    wait(cx, "central-confirm");
    assert_eq!(modal_ids(cx), ["skill-detail", "central-manage"]);
    press(cx, "escape");
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    press(cx, "enter");
    wait(cx, "central-confirm");
    assert_eq!(modal_ids(cx), ["skill-detail", "central-manage"]);
    press(cx, "escape");
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    press(cx, "escape");
    wait(cx, second);
    tap(cx, "nav-central");
    tap(cx, "nav-collections");
    wait(cx, second);
    tap(cx, "collection-create");
    tap(cx, "collection-submit");
    wait(cx, "collection-name-required");
    tap(cx, "collection-name");
    cx.simulate_input("New set");
    tap(cx, "collection-submit");
    wait(cx, "collection-empty-add");
    tap(cx, "collection-edit");
    tap(cx, "collection-submit");
    wait(cx, "collection-empty-add");
    tap(cx, "collection-delete");
    press(cx, "escape");
    wait(cx, "collection-empty-add");
    tap(cx, "collection-delete");
    tap(cx, "collection-submit");
    wait(cx, first);
    tap(cx, "collection-add");
    wait(cx, "choice-0");
    assert!(cx.debug_bounds("choice-1").is_none());
    tap(cx, "choice-0");
    tap(cx, "picker-submit");
    wait(cx, second);
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(1060.)));
    tap(cx, "skill-card-name-alpha");
    tap(cx, "detail-add-collection");
    wait(cx, "already-member");
    tap(cx, "picker-create");
    tap(cx, "collection-name");
    cx.simulate_input(&"Another set with a name longer than its row ".repeat(3));
    tap(cx, "collection-submit");
    wait(cx, "choice-2");
    let surface = bounds(cx, "modal-surface");
    let long = bounds(cx, "choice-2");
    assert!(
        surface.left() < long.left() && long.right() < surface.right(),
        "a long name is cut to its row: {long:?} in {surface:?}"
    );
    tap(cx, "choice-2");
    tap(cx, "picker-submit");
    wait(cx, "detail-add-collection");
    press(cx, "escape");
    tap(cx, "collection-row-2");
    wait(cx, "skill-card-alpha");
    tap(cx, "collection-create");
    tap(cx, "collection-name");
    cx.simulate_input("Blank");
    tap(cx, "collection-submit");
    wait(cx, "collection-empty-add");
    tap(cx, "collection-empty-add");
    tap(cx, "choice-0");
    tap(cx, "picker-submit");
    wait(cx, "collection-members");
    tap(cx, "skill-card-action-alpha-0");
    wait(cx, "install-target-claude-code");
    press(cx, "escape");
    tap(cx, "skill-card-alpha");
    wait(cx, "detail-collections");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    press(cx, "enter");
    wait(cx, "detail-collections");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    hover(cx, "skill-card-alpha");
    tap(cx, "skill-card-action-alpha-1");
    press(cx, "escape");
    wait(cx, "skill-card-alpha");
    hover(cx, "skill-card-alpha");
    tap(cx, "skill-card-action-alpha-1");
    tap(cx, "collection-submit");
    wait(cx, "collection-empty-add");
    tap(cx, "collection-row-0");
    wait(cx, "collection-members");
    tap(cx, "collection-batch");
    wait(cx, "batch-target-codex");
    assert!(cx.debug_bounds("batch-target-cursor").is_none());
    assert!(cx.debug_bounds("batch-target-central").is_none());
    tap(cx, "batch-target-codex");
    tap(cx, "picker-submit");
    wait(cx, "batch-result");
    assert!(paths::app_data_dir()
        .join("platforms/codex/alpha/SKILL.md")
        .exists());
    press(cx, "escape");
    let path = dir.path().join("bundle.json");
    tap(cx, "collection-export");
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    redraw(cx);
    assert!(!path.exists());
    tap(cx, "collection-export");
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    for _ in 0..200 {
        redraw(cx);
        if path.is_file() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(path.is_file());
    redraw(cx);
    tap(cx, "collection-import");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    redraw(cx);
    tap(cx, "collection-import");
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    wait(cx, "collection-row-4");
    wait(cx, "skill-card-alpha");
    tap(cx, "nav-dashboard");
    press(cx, "ctrl-k");
    cx.simulate_input("Blank");
    let palette = cx.update(|w, cx| h.view.read(cx).palette(w, cx).unwrap());
    let has_blank = |cx: &gpui::App| {
        let view = palette.read(cx);
        !view.is_searching() && view.hits().any(|hit| hit.label == "Blank")
    };
    support::shell::settle(cx, has_blank);
    // Only the fake shell switches. Core remains local and rejects the foreign target.
    h.target.update(cx, |m, cx| m.switch("wsl-ubuntu", cx));
    support::shell::settle(cx, |cx| {
        h.target.read(cx).state().active().id == "wsl-ubuntu" && !palette.read(cx).is_searching()
    });
    assert!(
        !cx.read(has_blank),
        "previous target's collection is still listed"
    );
    h.target.update(cx, |m, cx| m.switch("local", cx));
    support::shell::settle(cx, has_blank);
    press(cx, "enter");
    wait(cx, "collection-empty-add");
    assert_eq!(
        cx.read(|cx| h.view.read(cx).route().clone()),
        Route::Collections
    );
}
