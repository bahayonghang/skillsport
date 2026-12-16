//! Central in the retained application shell, with live inputs and the real
//! command palette. Core-backed persistence is exercised in library.rs.
mod support;

use gpui::{TestAppContext, VisualTestContext};
use support::shell::{mount_shell, Platforms};
use support::ui::{click, modal_ids, press, redraw};

fn wait_for(cx: &mut VisualTestContext, tag: &'static str) {
    for _ in 0..100 {
        redraw(cx);
        if cx.debug_bounds(tag).is_some() {
            return;
        }
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(30));
    }
    panic!("{tag} was not drawn");
}

fn tap(cx: &mut VisualTestContext, tag: &'static str) {
    wait_for(cx, tag);
    let center = cx.debug_bounds(tag).unwrap().center();
    click(cx, center.x, center.y);
}

#[gpui::test]
fn narrow_central_rows_keep_the_name_checkbox_and_actions_reachable(cx: &mut TestAppContext) {
    use support::ui::bounds;
    let (_h, cx) = mount_shell(cx, Platforms::default());
    cx.simulate_resize(gpui::size(gpui::px(760.), gpui::px(480.)));
    wait_for(cx, "skill-card-name-alpha-skill");
    let row = bounds(cx, "skill-card-alpha-skill");
    let name = bounds(cx, "skill-card-name-alpha-skill");
    let checkbox = bounds(cx, "skill-card-select-alpha-skill");
    assert!(
        name.size.width >= gpui::px(60.),
        "alpha-skill needs a visible name, got {name:?}"
    );
    assert!(name.left() >= checkbox.right());
    cx.simulate_mouse_move(name.center(), None, gpui::Modifiers::default());
    wait_for(cx, "skill-card-action-alpha-skill-2");
    for id in [
        "skill-card-action-alpha-skill-0",
        "skill-card-action-alpha-skill-1",
        "skill-card-action-alpha-skill-2",
    ] {
        let action = bounds(cx, id);
        assert!(
            action.left() >= name.right() && action.right() <= row.right(),
            "{id}"
        );
    }
    assert_eq!(name, bounds(cx, "skill-card-name-alpha-skill"));
    tap(cx, "skill-card-select-alpha-skill");
    wait_for(cx, "skill-card-action-alpha-skill-2");
    let title = bounds(cx, "page-header-title");
    let summary = bounds(cx, "page-header-summary");
    assert!(summary.top() >= title.bottom(), "{title:?} {summary:?}");
    assert!(summary.right() < bounds(cx, "central-facets-toggle").left());
    for id in [
        "central-more",
        "central-bulk-install",
        "central-bulk-uninstall",
        "central-bulk-delete",
    ] {
        assert!(bounds(cx, id).right() <= row.right(), "{id}");
    }
}

#[gpui::test]
fn search_and_palette_control_the_retained_central_page(cx: &mut TestAppContext) {
    let (h, cx) = mount_shell(cx, Platforms::default());
    wait_for(cx, "skill-card-alpha-skill");
    tap(cx, "central-search");
    cx.simulate_input("?");
    wait_for(cx, "central-no-match");
    assert!(modal_ids(cx).is_empty(), "typing ? must not open shortcuts");
    press(cx, "secondary-a");
    cx.simulate_input("has:no-tag reviews");
    wait_for(cx, "skill-card-alpha-skill");
    press(cx, "ctrl-k");
    cx.simulate_input("group by: status");
    redraw(cx);
    press(cx, "enter");
    wait_for(cx, "skill-group-unknown");
    tap(cx, "central-facets-toggle");
    wait_for(cx, "central-facets");
    tap(cx, "central-new-group");
    redraw(cx);
    assert!(modal_ids(cx).iter().any(|key| key == "central-edit"));
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    tap(cx, "central-facet-updates");
    wait_for(cx, "central-no-match");
    tap(cx, "central-facet-uncategorized");
    wait_for(cx, "skill-card-alpha-skill");
    tap(cx, "central-pin-facets");
    support::shell::settle(cx, |cx| h.settings.read(cx).central_sidebar_pinned());
}

#[gpui::test]
fn tag_groups_and_views_reach_the_active_store_from_real_modal_submits(cx: &mut TestAppContext) {
    use support::shell::{mount_shell_with, settle, ShellOptions};
    let dir = tempfile::tempdir().unwrap();
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_db: Some(dir.path().join("central.db")),
            ..Default::default()
        },
    );
    settle(cx, |cx| h.central.read(cx).library().is_some());
    tap(cx, "central-facets-toggle");
    tap(cx, "central-new-group");
    wait_for(cx, "central-name");
    cx.simulate_input("Development");
    press(cx, "enter");
    settle(cx, |cx| {
        h.central
            .read(cx)
            .library()
            .is_some_and(|lib| lib.groups.iter().any(|g| g.name == "Development"))
    });
    assert!(modal_ids(cx).is_empty());
    tap(cx, "central-search");
    cx.simulate_input("has:source");
    tap(cx, "central-save-view");
    wait_for(cx, "central-name");
    cx.simulate_input("With source");
    press(cx, "enter");
    settle(cx, |cx| {
        h.central.read(cx).library().is_some_and(|lib| {
            lib.views
                .iter()
                .any(|v| v.name == "With source" && v.query.contains("has%3Asource"))
        })
    });
    assert!(modal_ids(cx).is_empty());
}
