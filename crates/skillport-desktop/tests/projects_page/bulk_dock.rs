//! Selecting cards of a project, and the dock that acts on the selection.

use gpui::{
    point, px, Bounds, Modifiers, Pixels, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext,
};
use skillport_core::test_support::write_skill_md;
use skillport_desktop::i18n::Language;
use skillport_desktop::models::settings::ListPage;
use skillport_desktop::shell::route::Route;
use skillport_desktop::theme::typography::FontScale;
use skillport_desktop::ui::skill_card::Presentation::{Grid, List};

use crate::fixture::{
    bounds, clickable, gone, grouped, named, nodes, shown, tap, until, wait, Fixture,
};
use crate::support::ui::{modal_ids, press, redraw};

const CONTROLS: [&str; 4] = [
    "project-bulk-count",
    "project-bulk-install",
    "project-bulk-remove",
    "project-bulk-clear",
];

/// The skills each write of the dock would act on.
#[track_caller]
fn acts_on(cx: &mut VisualTestContext, install: usize, remove: usize) {
    let labels = [
        format!("Install to platforms ({install})"),
        format!("Remove from project ({remove})"),
    ];
    until(cx, &labels.join(", "), |cx| {
        labels.iter().all(|label| named(cx, label).len() == 1)
    });
}

/// Whether the one button whose name starts with `label` is disabled.
fn disabled(cx: &mut VisualTestContext, label: &str) -> bool {
    let nodes = nodes(cx);
    let mut found = nodes.iter().filter(|node| {
        node["role"] == "Button" && node["label"].as_str().is_some_and(|l| l.starts_with(label))
    });
    let node = found.next().unwrap_or_else(|| panic!("no button {label}"));
    assert!(found.next().is_none(), "two buttons {label}");
    !clickable(node)
}

fn overlap(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    let eps = px(0.5);
    a.left() + eps < b.right()
        && b.left() + eps < a.right()
        && a.top() + eps < b.bottom()
        && b.top() + eps < a.bottom()
}

#[track_caller]
fn inside(inner: Bounds<Pixels>, outer: Bounds<Pixels>, what: &str) {
    let eps = px(0.5);
    assert!(
        inner.left() >= outer.left() - eps
            && inner.right() <= outer.right() + eps
            && inner.top() >= outer.top() - eps
            && inner.bottom() <= outer.bottom() + eps,
        "{what}: {inner:?} leaves {outer:?}"
    );
}

#[gpui::test]
fn a_selection_spans_both_groups_and_outlives_view_detail_and_moves(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta", "gamma"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    write_skill_md(&fx.path(".kiro/skills/house"), "house", Some("own"));
    fx.rescan(cx);
    let house = fx.own_key(cx, "house");
    let (h, cx) = fx.open(cx, List);
    let view = |cx: &mut VisualTestContext, view| {
        h.settings.update(cx, |settings, cx| {
            settings.set_presentation(ListPage::Project, view, cx)
        });
        redraw(cx);
    };
    wait(cx, "skill-card-gamma");
    assert!(!shown(cx, "project-bulk-dock"));

    // From a card of the project to one that is not installed.
    tap(cx, "skill-card-select-alpha");
    wait(cx, "project-bulk-dock");
    acts_on(cx, 1, 1);
    let beta = bounds(cx, "skill-card-select-beta").center();
    cx.simulate_click(beta, Modifiers::shift());
    for key in ["alpha", &house, "beta"] {
        assert!(shown(cx, format!("skill-card-bar-{key}")), "{key}");
    }
    assert!(!shown(cx, "skill-card-bar-gamma"));
    acts_on(cx, 2, 2);

    view(cx, Grid);
    acts_on(cx, 2, 2);

    // Both kinds of card open the full detail, and closing it changes nothing.
    for (card, name) in [("alpha", "alpha"), ("beta", "beta")] {
        tap(cx, format!("skill-card-name-{card}"));
        assert_eq!(modal_ids(cx), ["skill-detail"], "{name}");
        wait(cx, "skill-markdown");
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());
        acts_on(cx, 2, 2);
    }

    // The switch moves the card to the other group; it stays selected.
    tap(cx, "skill-card-platform-beta-kiro");
    grouped(cx, "beta", "installed");
    acts_on(cx, 2, 3);
    view(cx, List);
    wait(cx, "skill-card-bar-beta");
    view(cx, Grid);
    tap(cx, "skill-card-platform-beta-kiro");
    grouped(cx, "beta", "available");
    acts_on(cx, 2, 2);
    view(cx, List);
    acts_on(cx, 2, 2);

    tap(cx, "skill-card-select-beta");
    acts_on(cx, 1, 2);
    press(cx, "secondary-a");
    acts_on(cx, 3, 2);
    press(cx, "escape");
    gone(cx, "project-bulk-dock");
    tap(cx, "skill-card-select-gamma");
    tap(cx, "project-bulk-clear");
    gone(cx, "project-bulk-dock");
    assert_eq!(fx.gate.writes(), 2, "only the two switches wrote");
}

#[gpui::test]
fn an_action_without_anything_to_do_is_disabled_and_says_why(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    write_skill_md(&fx.path(".kiro/skills/house"), "house", Some("own"));
    fx.rescan(cx);
    let house = fx.own_key(cx, "house");
    let (_, cx) = fx.open(cx, List);

    tap(cx, format!("skill-card-select-{house}"));
    acts_on(cx, 0, 1);
    assert!(disabled(cx, "Install to platforms (0)"));
    assert!(!disabled(cx, "Remove from project (1)"));
    assert_eq!(
        named(cx, "none of the selected skills is in Central").len(),
        1
    );
    tap(cx, "project-bulk-install");
    assert!(modal_ids(cx).is_empty());

    tap(cx, format!("skill-card-select-{house}"));
    tap(cx, "skill-card-select-alpha");
    acts_on(cx, 1, 0);
    assert!(disabled(cx, "Remove from project (0)"));
    assert!(!disabled(cx, "Install to platforms (1)"));
    let reason = "none of the selected skills is installed in this project";
    assert_eq!(named(cx, reason).len(), 1);
    // The mouse gets the reason too.
    let remove = bounds(cx, "project-bulk-remove").center();
    cx.simulate_mouse_move(remove, None, Modifiers::default());
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    let tip = "flat-tooltip:Unavailable: none of the selected skills is installed in this project";
    wait(cx, tip);
    tap(cx, "project-bulk-remove");
    assert!(modal_ids(cx).is_empty());
}

#[gpui::test]
fn the_dock_wraps_inside_the_results_in_both_languages_at_every_size(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    let (h, cx) = fx.open(cx, List);
    tap(cx, "skill-card-select-alpha");
    wait(cx, "project-bulk-dock");
    for language in [Language::En, Language::Zh] {
        for scale in [FontScale::default(), FontScale::MAX] {
            h.settings.update(cx, |settings, cx| {
                settings.set_language(language, cx);
                settings.set_font_scale(scale, cx);
            });
            for (width, height, facets) in [(1024., 640., true), (760., 480., false)] {
                cx.simulate_resize(gpui::size(px(width), px(height)));
                redraw(cx);
                if shown(cx, "project-facets") != facets {
                    tap(cx, "project-facets-toggle");
                }
                for _ in 0..3 {
                    redraw(cx);
                }
                let what = format!("{language:?} {scale:?} {width}");
                let dock = bounds(cx, "project-bulk-dock");
                inside(dock, bounds(cx, "project-results"), &what);
                let rects = CONTROLS.map(|id| (id, bounds(cx, id)));
                for (index, (id, rect)) in rects.iter().enumerate() {
                    assert!(rect.size.width > px(10.) && rect.size.height > px(10.));
                    inside(*rect, dock, &format!("{what} {id}"));
                    for (other, at) in &rects[index + 1..] {
                        assert!(!overlap(*rect, *at), "{what}: {id} covers {other}");
                    }
                }
            }
        }
    }
}

#[gpui::test]
fn the_last_card_scrolls_clear_of_the_dock(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..24).map(|i| format!("s-{i:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let fx = Fixture::new(cx, &names);
    fx.install(cx, "s-00", "claude-code", "symlink");
    let (h, cx) = fx.open(cx, List);
    // All cards are there once Central was read.
    wait(cx, "skill-card-s-01");
    let scroll = |cx: &mut VisualTestContext, lines: f32| {
        let position = bounds(cx, "project-results").center();
        for _ in 0..10 {
            cx.simulate_event(ScrollEvent {
                position,
                delta: ScrollDelta::Lines(point(0., lines)),
                ..Default::default()
            });
            redraw(cx);
        }
    };
    for (view, scale) in [
        (List, FontScale::default()),
        (Grid, FontScale::default()),
        (Grid, FontScale::MAX),
    ] {
        h.settings.update(cx, |settings, cx| {
            settings.set_presentation(ListPage::Project, view, cx);
            settings.set_font_scale(scale, cx);
        });
        cx.simulate_resize(gpui::size(px(1024.), px(640.)));
        redraw(cx);
        wait(cx, "project-results");
        scroll(cx, 100.);
        tap(cx, "skill-card-select-s-00");
        wait(cx, "project-bulk-dock");
        redraw(cx);
        scroll(cx, -100.);
        wait(cx, "skill-card-s-23");
        let dock = bounds(cx, "project-bulk-dock");
        let last = bounds(cx, "skill-card-s-23");
        assert!(last.bottom() <= dock.top() + px(0.5), "{view:?} {scale:?}");
        tap(cx, "skill-card-select-s-23");
        acts_on(cx, 2, 1);
        tap(cx, "project-bulk-clear");
        gone(cx, "project-bulk-dock");
        scroll(cx, -100.);
        let last = bounds(cx, "skill-card-s-23");
        assert!(last.bottom() > dock.top(), "the room is given back");
    }
}

#[gpui::test]
fn toasts_stay_above_the_dock_of_the_shown_project(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    let (h, cx) = fx.open(cx, List);
    wait(cx, "skill-card-alpha");
    cx.update(|window, cx| skillport_desktop::ui::Toast::success("Done").push(window, cx));
    wait(cx, "toast");
    let resting = bounds(cx, "toast");
    let go = |cx: &mut VisualTestContext, route: Route| {
        h.view.update(cx, |shell, cx| shell.navigate(route, cx));
        redraw(cx);
        redraw(cx);
    };
    tap(cx, "skill-card-select-alpha");
    wait(cx, "project-bulk-dock");
    redraw(cx);
    let lifted = bounds(cx, "toast");
    assert!(lifted.bottom() <= bounds(cx, "project-bulk-dock").top() + px(0.5));
    go(cx, Route::Dashboard);
    assert_eq!(bounds(cx, "toast"), resting, "another page");
    go(cx, Route::Project(fx.id.clone().into()));
    wait(cx, "project-bulk-dock");
    assert_eq!(bounds(cx, "toast"), lifted, "back on the project");
    go(cx, Route::Projects);
    assert_eq!(bounds(cx, "toast"), resting, "the list of projects");
    go(cx, Route::Project(fx.id.clone().into()));
    wait(cx, "skill-card-alpha");
    assert!(!shown(cx, "project-bulk-dock"), "opened anew");
    assert_eq!(bounds(cx, "toast"), resting);
}
