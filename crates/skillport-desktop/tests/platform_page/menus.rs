//! The cleanup and selection menus, the bulk dock and the page header.

use std::time::Duration;

use gpui::{px, size, Pixels, TestAppContext, VisualTestContext};
use skillport_core::{db, runtime};
use skillport_desktop::i18n::Language;
use skillport_desktop::shell::route::Route;

use super::fixture::{
    block, cards, go, has_label, nodes, open, rest, shown, tab_to, tabs, tag_of, Observed, Page,
};
use super::support::shell::settle;
use super::support::ui::{bounds, click, modal_ids, press, redraw, toast_messages};
use super::{tap, wait};

fn choose(cx: &mut VisualTestContext, menu: &'static str, item: &'static str) {
    tap(cx, menu);
    tap(cx, item);
}

fn selected<'a>(cx: &mut VisualTestContext, keys: &[&'a str]) -> Vec<&'a str> {
    rest(cx);
    keys.iter()
        .copied()
        .filter(|key| shown(cx, &format!("skill-card-bar-{key}")))
        .collect()
}

/// Every connection of the database: reads and scans wait until it is dropped.
struct Held(Option<Box<dyn std::any::Any + Send>>);

impl Drop for Held {
    fn drop(&mut self) {
        // Pooled connections return themselves on the core runtime.
        let held = self.0.take();
        drop(runtime::spawn(async move { drop(held) }));
    }
}

fn hold(page: &Page, cx: &mut VisualTestContext) -> Held {
    let seed = page.seed.clone();
    block(cx, async move {
        let mut held = Vec::new();
        for _ in 0..seed.db.options().get_max_connections() {
            held.push(seed.db.acquire().await.unwrap());
        }
        Held(Some(Box::new(held)))
    })
}

#[gpui::test]
fn one_cleanup_scan_runs_at_a_time_and_an_empty_result_is_said(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, "claude-code", |seed| async move {
        seed.central("mine").await;
        seed.user("mine", "mine").await;
    });
    assert_eq!(cards(cx, &["mine"]), ["mine"]);
    let held = hold(&page, cx);
    choose(cx, "platform-cleanup", "menu-item-removed");
    // The menu still opens and says what runs; its items do nothing.
    tap(cx, "platform-cleanup");
    wait(cx, "menu-item-duplicates");
    let tree = cx.update(|window, _| window.debug_a11y_tree_json());
    assert!(tree.unwrap().contains("Scanning..."));
    tap(cx, "menu-item-duplicates");
    press(cx, "escape");
    assert!(!shown(cx, "platform-no-removed"));
    drop(held);
    wait(cx, "platform-no-removed");
    rest(cx);
    assert!(
        !shown(cx, "platform-no-duplicates"),
        "the second choice must not start a scan"
    );
    assert!(has_label(cx, "No cleanable removed-skill copies found"));
    assert!(modal_ids(cx).is_empty());

    // The keyboard opens the menu and runs the other scan.
    tab_to(cx, "Clean up");
    press(cx, "enter");
    wait(cx, "menu-item-duplicates");
    press(cx, "enter");
    wait(cx, "platform-no-duplicates");
    assert!(!shown(cx, "platform-no-removed"), "one notice at a time");
}

#[gpui::test]
fn scan_results_go_to_update_center_and_never_reach_another_target(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, "claude-code", |seed| async move {
        seed.central("review").await;
        seed.user("mine", "review").await;
        seed.plugin("extra", "review", "demo").await;
    });
    choose(cx, "platform-cleanup", "menu-item-duplicates");
    wait(cx, "update-tab-duplicates");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    let held = hold(&page, cx);
    choose(cx, "platform-cleanup", "menu-item-duplicates");
    page.h
        .target
        .update(cx, |model, cx| model.switch("wsl-ubuntu", cx));
    settle(cx, |cx| {
        page.h.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    drop(held);
    rest(cx);
    rest(cx);
    assert!(modal_ids(cx).is_empty(), "a result of the old target");
    page.h
        .target
        .update(cx, |model, cx| model.switch("local", cx));
    settle(cx, |cx| {
        page.h.target.read(cx).state().active().id == "local"
            && page.h.target.read(cx).state().switching().is_none()
    });
    rest(cx);
    rest(cx);
    assert!(modal_ids(cx).is_empty(), "nor after coming back");

    // An empty result is not carried over either.
    go(&page, cx, Route::Platform("claude-code".into()));
    choose(cx, "platform-cleanup", "menu-item-removed");
    wait(cx, "platform-no-removed");
    page.h
        .target
        .update(cx, |model, cx| model.switch("wsl-ubuntu", cx));
    settle(cx, |cx| {
        page.h.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    rest(cx);
    assert!(!shown(cx, "platform-no-removed"));
}

#[gpui::test]
fn the_select_menu_and_the_dock_act_on_the_current_manageable_results(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, "claude-code", |seed| async move {
        for id in ["alpha", "beta"] {
            seed.central(id).await;
            seed.user(id, id).await;
        }
        seed.install("kiro", "alpha", "copy").await;
        seed.user("solo", "solo").await;
        seed.plugin("extra", "extra", "demo").await;
        db::update_agent_enabled(&seed.db, "hermes", true)
            .await
            .unwrap();
        seed.install("hermes", "gadget", "copy").await;
    });
    let all = ["alpha", "beta", "solo", "extra"];
    assert!(!shown(cx, "platform-bulk-dock"));
    choose(cx, "platform-select", "menu-item-select-results");
    assert_eq!(selected(cx, &all), ["alpha", "beta", "solo"]);
    for tag in [
        "platform-bulk-count",
        "platform-bulk-install",
        "platform-bulk-uninstall",
        "platform-bulk-clear",
    ] {
        assert!(shown(cx, tag), "missing {tag}");
    }
    tap(cx, "platform-bulk-clear");
    assert_eq!(selected(cx, &all), [""; 0]);
    assert!(!shown(cx, "platform-bulk-dock"));
    choose(cx, "platform-select", "menu-item-select-universal");
    assert_eq!(
        selected(cx, &all),
        ["alpha"],
        "installed on the most platforms"
    );

    // Nothing can be selected in the other tab, and the dock goes away.
    tap(cx, "platform-tabs-1");
    assert_eq!(cards(cx, &all), ["extra"]);
    assert!(!shown(cx, "platform-select"));
    assert!(!shown(cx, "platform-bulk-dock"));
    assert!(!shown(cx, "skill-card-select-extra"));

    // From the keyboard: the arrow keys change the tab, then Enter the menu.
    press(cx, "left");
    assert_eq!(tabs(cx), ["Manageable 3*", "Read-only plugins 1"]);
    tab_to(cx, "Select");
    press(cx, "enter");
    wait(cx, "menu-item-select-results");
    press(cx, "enter");
    assert_eq!(selected(cx, &all), ["alpha", "beta", "solo"]);

    // Other categories only uninstall.
    go(&page, cx, Route::Platform("hermes".into()));
    wait(cx, "skill-card-gadget");
    choose(cx, "platform-select", "menu-item-select-results");
    wait(cx, "platform-bulk-uninstall");
    assert!(shown(cx, "platform-bulk-clear"));
    assert!(!shown(cx, "platform-bulk-install"));
}

#[gpui::test]
fn a_transfer_counts_a_skill_once_and_keeps_every_row_of_a_failed_one(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, "claude-code", |seed| async move {
        seed.central("good").await;
        seed.user("good", "good").await;
        // Not in Central, and its source folders are gone.
        for row in ["shared-one", "shared-two"] {
            seed.user(row, "shared").await;
            std::fs::remove_file(seed.folder("claude-code", row).join("SKILL.md")).unwrap();
        }
    });
    let all = ["good", "shared-one", "shared-two"];
    choose(cx, "platform-select", "menu-item-select-results");
    assert_eq!(selected(cx, &all), all);
    tap(cx, "platform-bulk-install");
    tap(cx, "install-copy");
    tap(cx, "install-target-codex");
    assert!(
        nodes(cx)
            .iter()
            .any(|(role, label, _)| role == "Button" && label.contains("2 skill")),
        "three rows are two skills: {:?}",
        nodes(cx)
    );
    tap(cx, "central-confirm");
    settle(cx, |cx| !page.h.central.read(cx).mutating());
    rest(cx);
    assert_eq!(modal_ids(cx), ["central-manage"], "the failure stays open");
    assert!(page.root().join("kiro/good/SKILL.md").is_file());
    assert!(!page.root().join("kiro/shared").exists());
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    assert_eq!(selected(cx, &all), ["shared-one", "shared-two"]);
    assert!(shown(cx, "platform-bulk-dock"));
}

#[gpui::test]
fn toasts_rise_above_the_dock_until_it_hides_or_the_page_is_left(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, "claude-code", |seed| async move {
        seed.user("mine", "mine").await;
    });
    let push = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            skillport_desktop::ui::Toast::error("still here").push(window, cx);
        });
        rest(cx);
        assert_eq!(toast_messages(cx), ["still here"]);
    };
    choose(cx, "platform-select", "menu-item-select-results");
    wait(cx, "platform-bulk-dock");
    push(cx);
    let dock = bounds(cx, "platform-bulk-dock");
    assert!(bounds(cx, "toast").bottom() <= dock.top() + px(0.5));
    for other in [Route::Central, Route::Platform("kiro".into())] {
        go(&page, cx, other);
        assert!(bounds(cx, "toast").bottom() > dock.top(), "left the page");
        go(&page, cx, Route::Platform("claude-code".into()));
        choose(cx, "platform-select", "menu-item-select-results");
        wait(cx, "platform-bulk-dock");
        assert!(bounds(cx, "toast").bottom() <= dock.top() + px(0.5));
    }
    wait(cx, "platform-bulk-dock");
    assert!(bounds(cx, "toast").bottom() <= bounds(cx, "platform-bulk-dock").top() + px(0.5));
    tap(cx, "platform-bulk-clear");
    assert!(
        bounds(cx, "toast").bottom() > dock.top(),
        "the dock is gone"
    );
}

const DIRECT: [&str; 4] = [
    "platform-facets-toggle",
    "platform-presentation",
    "platform-cleanup",
    "platform-refresh",
];

#[gpui::test]
fn the_header_folds_step_by_step_and_keeps_every_action(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, "claude-code", |seed| async move {
        seed.central("mine").await;
        seed.user("mine", "mine").await;
    });
    let within = |cx: &mut VisualTestContext, tag: &str, width: Pixels| {
        let at = bounds(cx, tag_of(tag));
        let title = bounds(cx, "page-header-title");
        assert!(at.right() <= width, "{tag} leaves the window: {at:?}");
        assert!(at.left() >= title.right(), "{tag} covers the title");
        at
    };
    for language in [Language::En, Language::Zh] {
        page.h
            .settings
            .update(cx, |settings, cx| settings.set_language(language, cx));
        let mut steps = Vec::new();
        for width in (360..=1400).rev().step_by(20) {
            let width = px(width as f32);
            cx.simulate_resize(size(width, px(700.)));
            redraw(cx);
            redraw(cx);
            let step = if shown(cx, "platform-more") {
                within(cx, "platform-facets-toggle", width);
                within(cx, "platform-more", width);
                "more"
            } else {
                for pair in DIRECT.windows(2) {
                    let (left, right) = (within(cx, pair[0], width), within(cx, pair[1], width));
                    assert!(left.right() <= right.left(), "{pair:?} overlap");
                }
                let cleanup = bounds(cx, "platform-cleanup").size.width;
                if cleanup > px(40.) {
                    "full"
                } else {
                    "icons"
                }
            };
            if !steps.contains(&step) {
                steps.push(step);
            }
        }
        assert_eq!(steps, ["full", "icons", "more"], "{language:?}");
    }
    page.h
        .settings
        .update(cx, |settings, cx| settings.set_language(Language::En, cx));
    // Everything folded away still works.
    wait(cx, "platform-more");
    assert!(nodes(cx)
        .iter()
        .all(|(role, label, _)| role != "Tab" || label != "Grid"));
    tap(cx, "platform-more");
    for item in [
        "menu-item-overflow-presentation",
        "menu-item-duplicates",
        "menu-item-removed",
        "menu-item-overflow-refresh",
    ] {
        wait(cx, item);
    }
    tap(cx, "menu-item-removed");
    wait(cx, "platform-no-removed");
    page.seed_later(cx);
    choose(cx, "platform-more", "menu-item-overflow-refresh");
    wait(cx, "skill-card-late");
    choose(cx, "platform-more", "menu-item-overflow-presentation");
    cx.simulate_resize(size(px(1400.), px(700.)));
    rest(cx);
    assert!(nodes(cx)
        .iter()
        .any(|(role, label, selected)| role == "Tab" && label == "Grid" && *selected));
}

impl Page {
    /// A skill the page has not read yet.
    fn seed_later(&self, cx: &mut VisualTestContext) {
        let seed = self.seed.clone();
        block(cx, async move { seed.user("late", "late").await });
    }
}

#[gpui::test]
fn closing_a_detail_returns_to_its_card_in_either_tab(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, "claude-code", |seed| async move {
        seed.user("mine", "mine").await;
        seed.observe(Observed {
            row: "extra",
            skill: "extra",
            kind: "plugin",
            read_only: true,
            source: "plugins/cache/org/demo/1.0",
            ..Default::default()
        })
        .await;
    });
    page.install_details(cx);
    for (tab, card) in [
        ("platform-tabs-0", "skill-card-mine"),
        ("platform-tabs-1", "skill-card-extra"),
    ] {
        tap(cx, tab);
        wait(cx, card);
        let at = bounds(cx, card).center();
        click(cx, at.x, at.y);
        assert_eq!(modal_ids(cx), ["skill-detail"]);
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());
        cx.executor().advance_clock(Duration::from_millis(60));
        press(cx, "enter");
        assert_eq!(modal_ids(cx), ["skill-detail"], "{card} has the focus");
        press(cx, "escape");
    }
}
