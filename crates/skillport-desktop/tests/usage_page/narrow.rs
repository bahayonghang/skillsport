//! A window with no room for the column: its heatmap and its calls are the third
//! tab, and an open detail stands where the list was.

use super::aside::{calls, projects};
use super::table::{focused, ranked, tree};
use super::*;
use gpui::{px, Bounds, Pixels, VisualTestContext};
use support::ui::{bounds, click};

fn near(a: Pixels, b: Pixels) -> bool {
    (a - b).abs() <= px(1.)
}

/// Resizes the window until the page has `width` between its paddings.
fn content(cx: &mut VisualTestContext, width: f32, height: f32) {
    let sidebar = f32::from(bounds(cx, "sidebar").size.width);
    resize(cx, width + sidebar + 48., height);
}

/// Every tab as it is read out, in the order of the page.
fn all_tabs(cx: &mut VisualTestContext) -> Vec<String> {
    let names = nodes(cx);
    ["Call ranking", "Unused", "Activity"]
        .into_iter()
        .filter_map(|tab| {
            let mut tabs = names.iter().filter(|[role, ..]| role == "Tab");
            tabs.find(|[_, name, _]| name.starts_with(tab))
                .map(|[_, name, _]| name.clone())
        })
        .collect()
}

#[gpui::test]
fn the_column_is_a_tab_below_940_px_of_content(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, &Usage::new(Data::skills(30).with_unused(7)));
    wait(cx, "usage-rank-0");
    for sidebar in [232., 52.] {
        assert_eq!(f32::from(bounds(cx, "sidebar").size.width), sidebar);
        content(cx, 940., 800.);
        let (list, aside) = (bounds(cx, "usage-list"), bounds(cx, "usage-aside"));
        assert!(
            aside.left() > list.right(),
            "{sidebar}: {aside:?}, {list:?}"
        );
        assert_eq!(all_tabs(cx), ["Call ranking 30", "Unused 7"]);

        content(cx, 939., 800.);
        assert!(!has(cx, "usage-aside"), "{sidebar}");
        assert_eq!(all_tabs(cx), ["Call ranking 30", "Unused 7", "Activity"]);
        let list = bounds(cx, "usage-list");
        tap(cx, "usage-tabs-2");
        assert!(!has(cx, "usage-list"));
        assert_eq!(bounds(cx, "usage-aside"), list, "{sidebar}");
        // Their filters are about the lists.
        assert!(!has(cx, "usage-matches-0") && !has(cx, "unused-state-0"));
        for part in ["usage-heat-111", "usage-recent-1"] {
            assert!(has(cx, part), "{part}");
        }
        tap(cx, "usage-tabs-0");
        press(cx, "ctrl-b");
    }
}

/// `ids` are inside `area`, each one `beside` the one before it or below it.
#[track_caller]
fn arranged(cx: &mut VisualTestContext, area: Bounds<Pixels>, ids: &[&'static str], beside: bool) {
    let mut before: Option<Bounds<Pixels>> = None;
    for id in ids {
        let block = bounds(cx, id);
        assert!(
            block.left() >= area.left() - px(1.) && block.right() <= area.right() + px(1.),
            "{id}: {block:?} in {area:?}"
        );
        if let Some(before) = before {
            let after = if beside {
                block.left() - before.right()
            } else {
                block.top() - before.bottom()
            };
            assert!(after >= px(0.), "{id}: {block:?} covers {before:?}");
        }
        before = Some(block);
    }
}

#[gpui::test]
fn the_activity_and_the_detail_use_the_width_of_the_list(cx: &mut TestAppContext) {
    let mut data = Data::skills(30);
    data.recent = calls(12);
    data.projects = projects();
    let (_, cx) = open(cx, &Usage::new(data));
    wait(cx, "usage-rank-0");
    // The window the application starts with has room for two cards side by
    // side, the smallest one has not.
    for (width, height, beside) in [(1200., 800., true), (760., 1100., false)] {
        resize(cx, width, height);
        let at = format!("in a {width} x {height} window");
        tap(cx, "usage-tabs-2");
        let page = bounds(cx, "usage-scroll");
        let list = bounds(cx, "usage-aside");
        assert!(
            near(list.left(), page.left() + px(24.))
                && near(list.right(), page.right() - px(24.))
                && near(list.bottom(), px(height - 24.)),
            "{at}: {list:?}"
        );
        arranged(cx, list, &["usage-heatmap", "usage-recent"], beside);
        let recent = bounds(cx, "usage-recent");
        assert!(near(recent.right(), list.right()), "{at}: {recent:?}");
        assert!(near(recent.bottom(), list.bottom()), "{at}: {recent:?}");
        let (calls, fifth) = (
            bounds(cx, "usage-recent-calls"),
            bounds(cx, "usage-recent-4"),
        );
        assert!(
            fifth.bottom() <= calls.bottom(),
            "{at}: {fifth:?}, {calls:?}"
        );

        tap(cx, "usage-recent-0");
        wait(cx, "usage-detail-ready");
        assert_eq!(bounds(cx, "usage-detail"), list, "{at}");
        arranged(cx, list, &["usage-detail-chart", "usage-projects"], beside);
        let projects = bounds(cx, "usage-projects");
        assert!(
            near(projects.right(), list.right() - px(17.)),
            "{projects:?}"
        );
        // A figure is near its name.
        let (chart, first) = (
            bounds(cx, "usage-detail-chart"),
            bounds(cx, "usage-detail-first"),
        );
        assert!(
            near(first.right(), chart.right()),
            "{at}: {first:?}, {chart:?}"
        );
        tap(cx, "usage-close");
    }
}

#[gpui::test]
fn another_tab_closes_the_detail(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, &Usage::new(Data::skills(30).with_unused(30)));
    wait(cx, "usage-rank-0");
    for (from, trigger, to, row) in [
        (
            "usage-tabs-0",
            "usage-rank-3",
            "usage-tabs-1",
            "usage-unused-0",
        ),
        (
            "usage-tabs-0",
            "usage-rank-3",
            "usage-tabs-2",
            "usage-recent-0",
        ),
        (
            "usage-tabs-2",
            "usage-recent-0",
            "usage-tabs-0",
            "usage-rank-0",
        ),
        (
            "usage-tabs-2",
            "usage-recent-0",
            "usage-tabs-1",
            "usage-unused-0",
        ),
    ] {
        tap(cx, from);
        tap(cx, trigger);
        wait(cx, "usage-detail-ready");
        assert!(!has(cx, trigger));
        tap(cx, to);
        assert!(has(cx, row), "{from}, then {to}");
        assert!(!has(cx, "usage-detail"), "{from}, then {to}");
        // It does not wait behind the tab it was opened from either.
        tap(cx, from);
        assert!(has(cx, trigger) && !has(cx, "usage-detail"));
    }

    // With the keyboard, from the button that closes it.
    tap(cx, "usage-tabs-0");
    tap(cx, "usage-rank-3");
    wait(cx, "usage-detail-ready");
    press(cx, "shift-tab shift-tab right");
    assert_eq!(focused(cx), "Unused 30");
    assert!(has(cx, "usage-unused-0") && !has(cx, "usage-detail"));
}

/// Scrolls the page until all of `area` is in sight, and then `area` until
/// `row` is.
#[track_caller]
fn scroll_to(cx: &mut VisualTestContext, area: &'static str, row: &'static str) {
    let window = cx.update(|window, _| window.viewport_size().height);
    let below = bounds(cx, area).bottom() - window;
    if below > px(0.) {
        wheel_page(cx, -below);
    }
    until(cx, row, |cx| {
        let room = bounds(cx, area);
        // A call has a line below it.
        let end = room.bottom() - px(1.);
        let row = cx.debug_bounds(row);
        let there = row.is_some_and(|row| row.top() >= room.top() && row.bottom() <= end);
        if !there {
            wheel(cx, area, px(-40.))
        }
        there
    });
}

#[gpui::test]
fn a_detail_closes_to_the_tab_the_rows_and_the_focus_it_came_from(cx: &mut TestAppContext) {
    let mut data = Data::skills(100);
    data.recent = calls(12);
    let usage = Usage::new(data);
    let (_, cx) = open(cx, &usage);
    wait(cx, "usage-rank-0");
    for (width, height) in [(1200., 800.), (1000., 480.), (760., 480.)] {
        resize(cx, width, height);
        for (tab, area, trigger, skill) in [
            (
                "usage-tabs-0",
                "usage-ranking",
                "usage-rank-20",
                "item-0020",
            ),
            (
                "usage-tabs-2",
                "usage-recent-calls",
                "usage-recent-9",
                "called-9",
            ),
        ] {
            let at = format!("{trigger} in a {width} x {height} window");
            wheel_page(cx, px(2000.));
            tap(cx, tab);
            scroll_to(cx, area, trigger);
            let before = [area, trigger, tab].map(|id| bounds(cx, id));
            tap(cx, trigger);
            for again in [false, true] {
                wait(cx, "usage-detail-ready");
                let asked = usage.requests();
                assert_eq!(asked.last(), Some(&Request::Detail(skill.into(), None)));
                // Its name, its first figures and the way back are in sight.
                assert!(!has(cx, area));
                let top = bounds(cx, "usage-scroll").top();
                for part in ["usage-close", "usage-detail-skill", "usage-detail-calls"] {
                    let part = bounds(cx, part);
                    assert!(
                        part.top() >= top && part.bottom() <= px(height),
                        "{at}: {part:?}"
                    );
                }
                assert_eq!(focused(cx), "Close usage detail");
                // The mouse the first time, the keyboard the second time.
                if again {
                    press(cx, "enter");
                } else {
                    tap(cx, "usage-close");
                }
                assert!(!has(cx, "usage-detail"), "{at}");
                let after = [area, trigger, tab].map(|id| bounds(cx, id));
                assert_eq!(after, before, "{at}");
                if !again {
                    press(cx, "enter");
                }
            }
        }
    }
}

#[gpui::test]
fn the_wheel_moves_the_calls_and_the_figures_before_the_page(cx: &mut TestAppContext) {
    let mut data = Data::skills(30);
    data.recent = calls(12);
    data.projects = projects();
    let (_, cx) = open(cx, &Usage::new(data));
    wait(cx, "usage-rank-0");
    resize(cx, 760., 480.);
    for (tab, area, part) in [
        ("usage-tabs-2", "usage-recent-calls", "usage-recent-0"),
        ("usage-tabs-0", "usage-detail-body", "usage-detail-calls"),
    ] {
        wheel_page(cx, px(2000.));
        tap(cx, tab);
        if area == "usage-detail-body" {
            tap(cx, "usage-rank-1");
            wait(cx, "usage-detail-ready");
        }
        // So far that its middle is in sight, not to the end of the page.
        wheel_page(cx, px(2000.));
        let below = bounds(cx, area).center().y - px(470.);
        wheel_page(cx, -below.max(px(0.)));
        let (room, first) = (bounds(cx, area), bounds(cx, part));
        wheel(cx, area, px(-30.));
        assert_eq!(bounds(cx, area), room, "{area}");
        assert_eq!(bounds(cx, part).top(), first.top() - px(30.));
        for _ in 0..40 {
            wheel(cx, area, px(-60.));
        }
        assert!(bounds(cx, area).top() < room.top(), "{area}: {room:?}");
        // Back the same way.
        let end = bounds(cx, area);
        wheel(cx, area, px(30.));
        assert_eq!(bounds(cx, area), end, "{area}");
    }
}

/// Platforms whose buttons take most of a short window, and a list, calls and
/// projects of any length.
fn crowded() -> Data {
    let mut data = Data::skills(100).with_unused(100);
    data.recent = calls(12);
    data.projects = projects();
    data.providers = (0..16)
        .map(|i| provider(&format!("Platform number {i}"), 1, true))
        .collect();
    data
}

/// `ids` are whole in the part of the window that shows the page.
#[track_caller]
fn in_sight(cx: &mut VisualTestContext, ids: &[&'static str], at: &str) {
    let page = bounds(cx, "usage-scroll");
    for id in ids {
        let part = bounds(cx, id);
        assert!(
            part.top() >= page.top() && part.bottom() <= page.bottom(),
            "{at}: {id} at {part:?} in {page:?}"
        );
    }
}

#[gpui::test]
fn a_short_window_scrolls_to_the_detail_and_to_the_tabs(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, &Usage::new(crowded()));
    wait(cx, "usage-rank-0");
    resize(cx, 760., 480.);
    let tabs = ["usage-tabs-0", "usage-tabs-1", "usage-tabs-2"];
    assert!(
        bounds(cx, "usage-list").top() > px(480.),
        "not a short window"
    );
    scroll_to(cx, "usage-ranking", "usage-rank-12");
    let row = bounds(cx, "usage-rank-12");
    tap(cx, "usage-rank-12");
    wait(cx, "usage-detail-ready");
    // It fills the window as far as it is tall enough.
    in_sight(
        cx,
        &["usage-close", "usage-detail-calls", "usage-detail-estimate"],
        "a detail",
    );
    assert!(bounds(cx, "usage-detail").bottom() >= px(456.));
    tap(cx, "usage-close");
    assert_eq!(bounds(cx, "usage-rank-12"), row);

    // The keyboard goes back to the tabs, which are above the window by now.
    for (key, tab) in [
        ("right", "Unused 100"),
        ("right", "Activity"),
        ("home", "Call ranking 100"),
    ] {
        wheel_page(cx, px(-2000.));
        assert!(bounds(cx, tabs[0]).top() < bounds(cx, "usage-scroll").top());
        while !tabs_have_the_focus(cx) {
            press(cx, "shift-tab");
        }
        press(cx, key);
        assert_eq!(focused(cx), tab);
        in_sight(cx, &tabs, tab);
        // A click on a tab that is in sight moves nothing.
        let before = bounds(cx, tabs[1]);
        for other in [tabs[1], tabs[2], tabs[0]] {
            tap(cx, other);
            assert_eq!(bounds(cx, tabs[1]), before, "{other}");
        }
        tap(
            cx,
            match key {
                "home" => tabs[0],
                _ if tab == "Activity" => tabs[2],
                _ => tabs[1],
            },
        );
    }
}

fn tabs_have_the_focus(cx: &mut VisualTestContext) -> bool {
    let at = focused(cx);
    ["Call ranking ", "Unused ", "Activity"]
        .iter()
        .any(|tab| at.starts_with(tab))
}

/// Both sides of the breakpoint.
const WIDE: f32 = 1220.;
const NARROW: f32 = 1219.;

fn numbered() -> Data {
    let mut data = Data::skills(100).with_unused(100);
    data.recent = calls(12);
    data
}

#[gpui::test]
fn an_open_detail_and_the_list_outlive_the_breakpoint(cx: &mut TestAppContext) {
    let usage = Usage::new(numbered());
    let (_, cx) = open(cx, &usage);
    wait(cx, "usage-rank-0");
    for height in [800., 480.] {
        resize(cx, WIDE, height);
        tap(cx, "usage-matches-1");
        tap(cx, "usage-rank-head-skill");
        scroll_to(cx, "usage-ranking", "usage-rank-20");
        let unchanged = |cx: &mut VisualTestContext| {
            says(cx, "99 / 100 skills");
            says(cx, "Skill, sorted ascending");
            ["usage-ranking", "usage-rank-20", "usage-matches-1"].map(|id| bounds(cx, id).top())
        };
        let wide = unchanged(cx);
        tap(cx, "usage-rank-20");
        wait(cx, "usage-detail-ready");
        let asked = usage.requests().len();
        for _ in 0..2 {
            resize(cx, NARROW, height);
            assert!(!has(cx, "usage-ranking"));
            in_sight(cx, &["usage-close", "usage-detail-calls"], "narrow");
            says(cx, "item-0021");
            assert_eq!(focused(cx), "Close usage detail");
            resize(cx, WIDE, height);
            let (list, detail) = (bounds(cx, "usage-list"), bounds(cx, "usage-detail"));
            assert!(detail.left() > list.right());
            says(cx, "item-0021");
            assert_eq!(focused(cx), "Close usage detail");
            assert_eq!(unchanged(cx), wide, "{height}");
        }
        resize(cx, NARROW, height);
        // It was read once.
        assert_eq!(usage.requests().len(), asked);
        tap(cx, "usage-close");
        let narrow = unchanged(cx);
        if height == 800. {
            assert_eq!(narrow, wide);
        }
        // In a short window the list is only as tall as next to the column if
        // there is one.
        let list = bounds(cx, "usage-ranking");
        let row = bounds(cx, "usage-rank-20");
        assert!(
            row.top() >= list.top() && row.bottom() <= list.bottom().min(px(height)),
            "{height}: {row:?} in {list:?}"
        );
        press(cx, "enter");
        wait(cx, "usage-detail-ready");
        says(cx, "item-0021");
        press(cx, "enter");
        assert_eq!(unchanged(cx), narrow, "{height}");
        // Back to the start, for the next height.
        tap(cx, "usage-rank-head-calls");
        tap(cx, "usage-matches-0");
        wheel_page(cx, px(2000.));
    }
}

#[gpui::test]
fn a_widened_activity_gives_way_to_the_list_that_was_open(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, &Usage::new(numbered()));
    wait(cx, "usage-rank-0");
    for (tab, list, row, other) in [
        (
            "usage-tabs-1",
            "usage-unused-list",
            "usage-unused-20",
            "usage-ranking",
        ),
        (
            "usage-tabs-0",
            "usage-ranking",
            "usage-rank-20",
            "usage-unused-list",
        ),
    ] {
        resize(cx, NARROW, 800.);
        tap(cx, tab);
        scroll_to(cx, list, row);
        let at = bounds(cx, row).top();
        tap(cx, "usage-tabs-2");
        scroll_to(cx, "usage-recent-calls", "usage-recent-9");
        assert!(!has(cx, list));

        resize(cx, WIDE, 800.);
        assert!(!has(cx, "usage-tabs-2"));
        assert!(has(cx, "usage-recent-9") && !has(cx, other));
        assert_eq!(bounds(cx, row).top(), at, "{tab}");
        // Nobody chose another tab in between.
        resize(cx, NARROW, 800.);
        assert!(has(cx, "usage-recent-9") && !has(cx, list), "{tab}");
        resize(cx, WIDE, 800.);

        // Now somebody does, or opens a row of the list.
        if tab == "usage-tabs-1" {
            tap(cx, "usage-tabs-0");
            resize(cx, NARROW, 800.);
            assert!(has(cx, "usage-ranking"));
        } else {
            tap(cx, row);
            wait(cx, "usage-detail-ready");
            resize(cx, NARROW, 800.);
            tap(cx, "usage-close");
            assert_eq!(bounds(cx, row).top(), at);
        }
    }
}

#[gpui::test]
fn a_detail_closes_to_what_is_there_after_the_breakpoint(cx: &mut TestAppContext) {
    let mut data = numbered();
    // The only call of a skill in the list.
    data.recent[5].skill = "item-0050".into();
    let usage = Usage::new(data);
    let (_, cx) = open(cx, &usage);
    wait(cx, "usage-rank-0");
    let reopens = |cx: &mut VisualTestContext, skill: &str| {
        press(cx, "enter");
        wait(cx, "usage-detail-ready");
        let asked = usage.requests();
        assert_eq!(asked.last(), Some(&Request::Detail(skill.into(), None)));
        press(cx, "enter");
        assert!(!has(cx, "usage-detail"));
    };
    // From a call on the third tab, there and back: to that call.
    tap(cx, "usage-tabs-2");
    tap(cx, "usage-recent-3");
    wait(cx, "usage-detail-ready");
    for width in [WIDE, NARROW] {
        resize(cx, width, 800.);
        assert!(has(cx, "usage-detail-ready"));
    }
    tap(cx, "usage-close");
    assert!(has(cx, "usage-recent-3") && !has(cx, "usage-ranking"));
    reopens(cx, "called-3");
    // The same, closed where the calls are a column.
    tap(cx, "usage-recent-3");
    resize(cx, WIDE, 800.);
    tap(cx, "usage-close");
    reopens(cx, "called-3");

    // From a call in the column, which is not there any more: to the list.
    tap(cx, "usage-tabs-1");
    tap(cx, "usage-tabs-0");
    scroll_to(cx, "usage-ranking", "usage-rank-20");
    let row = bounds(cx, "usage-rank-20");
    scroll_to(cx, "usage-recent-calls", "usage-recent-5");
    tap(cx, "usage-recent-5");
    wait(cx, "usage-detail-ready");
    resize(cx, NARROW, 800.);
    press(cx, "enter");
    assert!(!has(cx, "usage-recent-5"));
    assert_eq!(focused(cx), "Call ranking");
    assert_eq!(bounds(cx, "usage-rank-20").top(), row.top());
    press(cx, "home");
    assert_eq!(focused(cx), "item-0000 100 calls");

    // From a row, after the other list was opened: to that one.
    resize(cx, WIDE, 800.);
    tap(cx, "usage-rank-3");
    wait(cx, "usage-detail-ready");
    tap(cx, "usage-tabs-1");
    resize(cx, NARROW, 800.);
    assert!(has(cx, "usage-detail-ready") && !has(cx, "usage-unused-0"));
    tap(cx, "usage-close");
    assert!(has(cx, "usage-unused-0"));
    press(cx, "tab");
    assert_eq!(focused(cx), "Open skill unused-0000");
}

#[gpui::test]
fn the_focus_goes_to_what_takes_the_place_of_its_control(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, &Usage::new(numbered()));
    wait(cx, "usage-rank-0");
    let heatmap = "Skill calls over the last 16 weeks · 2026-03-19: 111 calls";
    // In the column, then in the list: its rows stay where they are.
    resize(cx, WIDE, 800.);
    scroll_to(cx, "usage-ranking", "usage-rank-20");
    let row = bounds(cx, "usage-rank-20").top();
    for control in ["usage-heat-111", "recent-open-1"] {
        resize(cx, WIDE, 800.);
        if control == "recent-open-1" {
            tap(cx, "usage-heat-111");
            press(cx, "tab tab tab");
            assert_eq!(focused(cx), "Open skill called-1");
        } else {
            tap(cx, control);
            press(cx, "end");
            assert_eq!(focused(cx), heatmap);
        }
        resize(cx, NARROW, 800.);
        // Not on its first row, which is above the ones in sight.
        assert_eq!(focused(cx), "Call ranking", "{control}");
        assert_eq!(bounds(cx, "usage-rank-20").top(), row, "{control}");
    }
    // In the list, then the detail stands there.
    resize(cx, WIDE, 800.);
    tap(cx, "usage-rank-20");
    wait(cx, "usage-detail-ready");
    tap(cx, "usage-rank-head-calls");
    assert!(focused(cx).starts_with("Calls, "));
    resize(cx, NARROW, 800.);
    assert_eq!(focused(cx), "Close usage detail");
    press(cx, "enter");

    // On the third tab, then there are two.
    tap(cx, "usage-tabs-2");
    press(cx, "right left");
    assert_eq!(focused(cx), "Activity");
    resize(cx, WIDE, 800.);
    assert!(focused(cx).ends_with(" calls"), "{}", focused(cx));
    // The same way back: the heatmap is the first thing on that tab.
    resize(cx, NARROW, 800.);
    assert_eq!(focused(cx), heatmap);
    // What is in both layouts keeps the focus.
    for width in [WIDE, NARROW] {
        resize(cx, width, 800.);
        assert_eq!(focused(cx), heatmap);
    }
    press(cx, "tab");
    let call = focused(cx);
    assert!(call.starts_with("called-0 · "), "{call}");
    for width in [WIDE, NARROW] {
        resize(cx, width, 800.);
        assert_eq!(focused(cx), call);
    }
}

#[gpui::test]
fn the_order_stays_when_its_column_goes(cx: &mut TestAppContext) {
    let mut data = numbered();
    // The oldest have the most calls.
    for (i, row) in data.skills.iter_mut().enumerate() {
        row.last_used_ms = 1_000 + i as i64;
    }
    for (i, row) in data.central.iter_mut().enumerate() {
        row.call_count = 1;
        row.last_used_ms = Some(days_ago(400 - i as i64));
    }
    let (h, cx) = open(cx, &Usage::new(data));
    wait(cx, "usage-rank-0");
    let sidebar = |cx: &mut VisualTestContext, width| {
        h.settings
            .update(cx, |settings, cx| settings.set_sidebar_width(width, cx));
    };
    for (tab, head, table) in [
        ("usage-tabs-0", "usage-rank-head-last-used", "item"),
        ("usage-tabs-1", "usage-unused-head-last-used", "unused"),
    ] {
        sidebar(cx, 232);
        resize(cx, 1200., 800.);
        tap(cx, tab);
        tap(cx, head);
        let first = |cx: &mut VisualTestContext| ranked(cx)[0].clone();
        assert!(
            first(cx).starts_with(&format!("1 {table}-0099 ")),
            "{}",
            first(cx)
        );
        assert_eq!(focused(cx), "Last used, sorted descending");
        sidebar(cx, 320);
        resize(cx, 760., 800.);
        assert!(!has(cx, head));
        assert!(
            first(cx).starts_with(&format!("1 {table}-0099 ")),
            "{}",
            first(cx)
        );
        // The button that had the focus is gone: the list has it now.
        press(cx, "tab");
        assert!(focused(cx).contains("-0099"), "{}", focused(cx));
        resize(cx, 1200., 800.);
        assert!(has(cx, head));
        says(cx, "Last used, sorted descending");
    }
}

#[gpui::test]
fn the_keyboard_brings_the_activity_into_sight(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, &Usage::new(crowded()));
    wait(cx, "usage-rank-0");
    // On the tab in a short window and in one that is not, and in the column.
    for (width, height) in [(760., 480.), (1200., 800.), (1280., 800.)] {
        resize(cx, width, height);
        if width < WIDE {
            wheel_page(cx, px(2000.));
            let below = bounds(cx, "usage-tabs-2").bottom() - px(height);
            wheel_page(cx, -below.max(px(0.)));
            tap(cx, "usage-tabs-2");
        }
        let (mut seen, mut opens) = (Vec::new(), Vec::new());
        if focused(cx).starts_with("Skill calls over") {
            seen.push(0);
        }
        for (key, start) in [("tab", 2000.), ("shift-tab", -2000.)] {
            // From wherever the page was left, to its other end.
            wheel_page(cx, px(start));
            for _ in 0..80 {
                press(cx, key);
                let on = focused(cx);
                let at = format!("{on} in a {width} x {height} window");
                // Either control of a call brings all of its row into sight.
                let open = on.strip_prefix("Open skill ");
                if on.starts_with("Skill calls over") {
                    in_sight(cx, &["usage-chart"], &at);
                    seen.push(0);
                } else if let Some(call) = open.unwrap_or(&on).strip_prefix("called-") {
                    let i: usize = call.split(' ').next().unwrap().parse().unwrap();
                    let row = tag(format!("usage-recent-{i}"));
                    in_sight(cx, &[row], &at);
                    let (row, calls) = (bounds(cx, row), bounds(cx, "usage-recent-calls"));
                    assert!(
                        row.top() >= calls.top() && row.bottom() <= calls.bottom(),
                        "{at}: {row:?} in {calls:?}"
                    );
                    seen.push(i + 1);
                    if open.is_some() {
                        opens.push(i);
                    }
                }
                let turned = match key {
                    "tab" => seen.last() == Some(&12),
                    _ => seen.last() == Some(&0),
                };
                if turned {
                    break;
                }
            }
        }
        let there = 0..=12;
        let back = (0..=12).rev();
        let mut all: Vec<_> = there.chain(back).collect();
        all.dedup();
        seen.dedup();
        assert_eq!(seen, all);
        // Every other call has one. The last one is where the keyboard turned.
        assert_eq!(opens, [1, 3, 5, 7, 9, 9, 7, 5, 3, 1]);
    }
}

#[gpui::test]
fn a_click_on_a_call_that_is_cut_off_moves_nothing(cx: &mut TestAppContext) {
    let (h, cx) = open(cx, &Usage::new(numbered()));
    wait(cx, "usage-rank-0");
    for width in [1200., 1280.] {
        resize(cx, width, 800.);
        if width < WIDE {
            tap(cx, "usage-tabs-2");
        }
        // The upper half of the second call is above the ones in sight.
        wheel(cx, "usage-recent-calls", px(1000.));
        let first = bounds(cx, "usage-recent-0");
        let second = bounds(cx, "usage-recent-1");
        wheel(cx, "usage-recent-calls", first.top() - second.center().y);
        let calls = bounds(cx, "usage-recent-calls");
        let ids = ["usage-recent-1", "recent-open-1"];
        let before = ids.map(|id| bounds(cx, id));
        assert!(before[0].top() < calls.top() && before[0].bottom() > calls.top());
        // With the keyboard before, so that only the last press counts.
        press(cx, "shift");
        for id in ids {
            let part = bounds(cx, id);
            click(cx, part.center().x, part.bottom() - px(4.));
            if id == "recent-open-1" {
                let route = cx.read(|cx| h.view.read(cx).route().clone());
                assert!(matches!(route, Route::Skill(_)), "{route:?}");
                h.view
                    .update(cx, |view, cx| view.navigate(Route::Usage, cx));
            } else {
                wait(cx, "usage-detail-ready");
                tap(cx, "usage-close");
            }
            assert_eq!(ids.map(|id| bounds(cx, id)), before, "{id} at {width}");
        }
    }
}

#[gpui::test]
fn another_platform_or_target_closes_the_detail_and_keeps_the_tab(cx: &mut TestAppContext) {
    let usage = Usage::new(numbered())
        .platform("Claude", numbered())
        .target("wsl-ubuntu", numbered());
    let (h, cx) = open(cx, &usage);
    wait(cx, "usage-rank-0");
    for (tab, trigger) in [
        ("usage-tabs-2", "usage-recent-1"),
        ("usage-tabs-0", "usage-rank-1"),
    ] {
        tap(cx, "usage-source-0");
        wait(cx, "usage-source-1");
        tap(cx, tab);
        tap(cx, trigger);
        wait(cx, "usage-detail-ready");
        tap(cx, "usage-source-1");
        wait(cx, trigger);
        assert!(!has(cx, "usage-detail"), "{trigger}");
        assert_eq!(focused(cx), "Claude");
        tap(cx, trigger);
        wait(cx, "usage-detail-ready");
        for target in ["wsl-ubuntu", "local"] {
            h.target.update(cx, |model, cx| model.switch(target, cx));
            wait(cx, trigger);
            assert!(!has(cx, "usage-detail"), "{trigger} on {target}");
        }
    }
}

#[gpui::test]
fn the_activity_waits_and_fails_on_its_tab(cx: &mut TestAppContext) {
    let usage = Usage::new(numbered());
    usage.fail(Some(|_| true));
    let (_, cx) = open(cx, &usage);
    wait(cx, "usage-retry");
    tap(cx, "usage-tabs-2");
    says(cx, "Could not load skill usage");
    assert!(!has(cx, "usage-aside"));
    usage.fail(None);
    usage.hold(Some(|_| true));
    tap(cx, "usage-retry");
    let blocks = ["usage-tabs", "usage-heatmap", "usage-recent"];
    wait(cx, "usage-recent");
    let before = blocks.map(|id| bounds(cx, id));
    assert!(!has(cx, "usage-recent-0"));
    usage.hold(None);
    wait(cx, "usage-recent-0");
    assert_eq!(blocks.map(|id| bounds(cx, id)), before);
}

#[gpui::test]
fn the_page_does_not_take_the_focus_of_the_one_before_it(cx: &mut TestAppContext) {
    let (h, cx) = open(cx, &Usage::new(numbered()));
    wait(cx, "usage-rank-0");
    // In the same width as last time, and in others.
    for width in [1200., 1280., 1000.] {
        h.view
            .update(cx, |view, cx| view.navigate(Route::Dashboard, cx));
        // One tab stop after another, to the first one that is not in the sidebar.
        wait(cx, "dashboard-central");
        until(cx, "a control of the dashboard", |cx| {
            press(cx, "tab");
            focused(cx) == "Browse Central Skills"
        });
        resize(cx, width, 800.);
        h.view
            .update(cx, |view, cx| view.navigate(Route::Usage, cx));
        wait(cx, "usage-rank-0");
        let tree = tree(cx);
        assert!(
            tree["gpui_focus"].is_null(),
            "{width}: {}",
            tree["gpui_focus"]
        );
    }
}
