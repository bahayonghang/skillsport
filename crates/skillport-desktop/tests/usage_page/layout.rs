//! Where things are on the page: the figures, the platforms, the tabs and a
//! list that fills the rest of the window.

use super::*;
use gpui::{px, Pixels, VisualTestContext};
use skillport_core::services::usage::aggregate::UnusedSkillEntry;
use support::ui::bounds;

fn near(a: Pixels, b: Pixels) -> bool {
    (a - b).abs() <= px(1.)
}

/// Called once, 45 or 75 days ago.
fn stale(name: &str, days: i64) -> UnusedSkillEntry {
    UnusedSkillEntry {
        call_count: 1,
        last_used_ms: Some(days_ago(days)),
        ..central_unused(name)
    }
}

/// Ten skills are ranked, nine of them installed. Three are unused for 30
/// days, two for 60, one for 90. Claude has other numbers.
fn counted() -> Usage {
    let mut all = Data::skills(10);
    all.central = vec![central_unused("never"), stale("autumn", 75)];
    // Two rows, one skill.
    all.platforms = vec![UnusedSkillEntry {
        call_count: 1,
        last_used_ms: Some(days_ago(45)),
        ..platform_unused("winter", &["claude-code", "codex"])
    }];
    let mut claude = Data::skills(4);
    claude.central = vec![central_unused("never"), stale("autumn", 75)];
    Usage::new(all).platform("Claude", claude)
}

#[gpui::test]
fn tab_counts_follow_the_platform_and_the_days_but_no_filter(cx: &mut TestAppContext) {
    let usage = counted();
    usage.hold(Some(|r| matches!(r, Request::Unused(_))));
    let (_, cx) = open(cx, &usage);
    wait(cx, "usage-rank-0");
    // A count that is not known yet is left out, not zero.
    assert_eq!(tabs(cx), ["Call ranking 10", "Unused"]);
    usage.hold(None);
    until(cx, "the unused count", |cx| tabs(cx)[1] == "Unused 1");

    // Installed: nine of the ten.
    tap(cx, "usage-matches-1");
    wait(cx, "usage-size-9");
    assert_eq!(tabs(cx), ["Call ranking 10", "Unused 1"]);
    says(cx, "9 / 10 skills");

    tap(cx, "usage-tabs-1");
    wait(cx, "usage-unused-0");
    for (choice, count) in [("unused-threshold-0", 3), ("unused-threshold-1", 2)] {
        tap(cx, choice);
        assert_eq!(
            tabs(cx),
            ["Call ranking 10".into(), format!("Unused {count}")]
        );
        assert_eq!(has(cx, "usage-unused-3"), count == 3);
    }
    // Stale: one of the two.
    tap(cx, "unused-state-2");
    assert!(!has(cx, "usage-unused-1"));
    assert_eq!(tabs(cx), ["Call ranking 10", "Unused 2"]);
    says(cx, "1 / 2 unused");

    tap(cx, "unused-threshold-0");
    assert_eq!(tabs(cx)[1], "Unused 3");
    tap(cx, "usage-source-1");
    until(cx, "Claude's counts", |cx| {
        tabs(cx) == ["Call ranking 4", "Unused 2"]
    });
}

/// `list` has room for five of its rows and ends where the page does.
#[track_caller]
fn fills(cx: &mut VisualTestContext, list: &'static str, row: &'static str) {
    let window = cx.update(|window, _| window.viewport_size().height);
    let (area, row, card) = (bounds(cx, list), bounds(cx, row), bounds(cx, "usage-list"));
    assert!(
        area.size.height >= row.size.height * 5.,
        "{list} has no room for five rows in a {window} window: {area:?}"
    );
    assert!(
        near(card.bottom(), window - px(24.)),
        "{list} ends at {:?} in a {window} window",
        card.bottom()
    );
    assert!(
        near(area.bottom(), card.bottom() - px(17.)),
        "{area:?}, {card:?}"
    );
}

#[gpui::test]
fn either_list_fills_the_window_below_the_tabs(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, &Usage::new(Data::skills(1000).with_unused(1000)));
    wait(cx, "usage-rank-0");
    for width in [1200., 1280.] {
        for height in [800., 1300., 2000.] {
            resize(cx, width, height);
            tap(cx, "usage-tabs-0");
            fills(cx, "usage-ranking", "usage-rank-line-0");
            tap(cx, "usage-tabs-1");
            wait(cx, "usage-unused-0");
            fills(cx, "usage-unused-list", "usage-unused-0");
            // Only the rows in sight exist.
            assert!(!has(cx, "usage-unused-100"));
        }
    }
}

#[gpui::test]
fn a_short_window_keeps_five_rows_and_scrolls_the_page_to_the_last_one(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, &Usage::new(Data::skills(30).with_unused(30)));
    wait(cx, "usage-rank-0");
    // With the activity beside the list, and in a tab of its own.
    for width in [1280., 800.] {
        resize(cx, width, 480.);
        for (tab, list, first, last) in [
            (
                "usage-tabs-0",
                "usage-ranking",
                "usage-rank-line-0",
                "usage-rank-line-29",
            ),
            (
                "usage-tabs-1",
                "usage-unused-list",
                "usage-unused-0",
                "usage-unused-29",
            ),
        ] {
            tap(cx, tab);
            wait(cx, first);
            let row = bounds(cx, first).size.height;
            let area = bounds(cx, list);
            assert!(area.size.height >= row * 5., "{list} at {width}: {area:?}");
            assert!(area.bottom() > px(480.), "nothing to scroll at {width}");
            wheel_page(cx, px(460.) - area.bottom());
            assert!(near(bounds(cx, list).bottom(), px(460.)), "at {width}");
            until(cx, last, |cx| {
                wheel(cx, list, px(-40.));
                cx.debug_bounds(last)
                    .is_some_and(|row| row.bottom() <= px(460.))
            });
            assert!(bounds(cx, last).top() > px(97.));
            until(cx, first, |cx| {
                wheel(cx, list, px(40.));
                cx.debug_bounds(first).is_some()
            });
            wheel_page(cx, px(2000.));
        }
    }
}

#[gpui::test]
fn the_keyboard_reaches_the_last_row_of_a_short_window(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, &Usage::new(Data::skills(1000)));
    wait(cx, "usage-rank-0");
    resize(cx, 1200., 480.);
    tap(cx, "usage-tabs-0");
    // Tabs, the filter, three sortable columns, then the list.
    press(cx, "tab tab tab tab tab end");
    let last = bounds(cx, "usage-rank-line-999");
    assert!(last.bottom() <= px(480.), "{last:?}");
}

#[gpui::test]
fn a_narrow_window_has_the_activity_in_a_tab_and_a_list_that_fills_the_page(
    cx: &mut TestAppContext,
) {
    let (_, cx) = open(cx, &Usage::new(Data::skills(1000)));
    wait(cx, "usage-rank-0");
    resize(cx, 1000., 800.);
    fills(cx, "usage-ranking", "usage-rank-line-0");
    // Nothing is below it.
    wheel_page(cx, px(-2000.));
    fills(cx, "usage-ranking", "usage-rank-line-0");
    tap(cx, "usage-tabs-2");
    wheel_page(cx, px(-2000.));
    let last = bounds(cx, "usage-recent-1");
    assert!(last.bottom() <= px(800.), "{last:?}");
}

#[gpui::test]
fn the_blocks_keep_the_page_padding_and_the_gaps(cx: &mut TestAppContext) {
    let (_, cx) = open_wide(cx, &Usage::new(Data::skills(1000)));
    wait(cx, "usage-rank-0");
    let [page, figures, sources, tabs, list, aside, rows] = [
        "usage-scroll",
        "usage-figures",
        "usage-sources",
        "usage-tabs",
        "usage-list",
        "usage-aside",
        "usage-ranking",
    ]
    .map(|id| bounds(cx, id));
    for (what, gap) in [
        ("page left", figures.left() - page.left()),
        ("page top", figures.top() - page.top()),
        ("page right", page.right() - aside.right()),
        ("page bottom", page.bottom() - list.bottom()),
        ("figures", sources.top() - figures.bottom()),
        ("platforms", tabs.top() - sources.bottom()),
        ("tabs", list.top() - tabs.bottom()),
        ("list", aside.left() - list.right()),
    ] {
        assert!(near(gap, px(24.)), "{what}: {gap}");
    }
    // 16 and the line around the card.
    assert!(
        near(rows.left() - list.left(), px(17.)),
        "{rows:?}, {list:?}"
    );
    assert!(
        near(list.bottom() - rows.bottom(), px(17.)),
        "{rows:?}, {list:?}"
    );
}

#[gpui::test]
fn the_header_names_the_target_and_the_scan(cx: &mut TestAppContext) {
    let data = Data::skills(3);
    let scanned = local(data.scanned_at.unwrap());
    let usage = Usage::new(data);
    let (_, cx) = open(cx, &usage);
    wait(cx, "usage-rank-0");
    let done = format!("Local · Last scan: {scanned}");
    says(cx, &done);
    let header = bounds(cx, "page-header-summary");
    assert!(header.bottom() <= bounds(cx, "usage-scroll").top());

    usage.hold(Some(|r| matches!(r, Request::Refresh(..))));
    tap(cx, "usage-refresh");
    says(cx, "Local · Scanning session logs across platforms…");
    // The last snapshot stays while a new one is on its way.
    assert_eq!(tabs(cx)[0], "Call ranking 3");
    usage.hold(None);
    until(cx, "the scan", |cx| {
        nodes(cx).iter().any(|[_, name, _]| *name == done)
    });
}

#[gpui::test]
fn the_calls_are_the_one_large_figure(cx: &mut TestAppContext) {
    let mut data = Data::skills(3);
    data.kpis.total_calls = 6141;
    data.kpis.unique_skills = 4711;
    data.kpis.unique_projects = 12;
    data.kpis.unique_sources = 2;
    data.kpis.unique_sessions = 1034;
    let (_, cx) = open(cx, &Usage::new(data));
    wait(cx, "usage-rank-0");
    for text in [
        "6,141 Calls",
        "12 Projects",
        "2 Sources",
        "All recorded history",
    ] {
        says(cx, text);
    }
    // The tab counts the skills.
    assert!(!nodes(cx).iter().any(|[_, name, _]| name.contains("4711")));
    let calls = bounds(cx, "usage-calls").size.height;
    for other in ["usage-projects-total", "usage-spread", "usage-range"] {
        assert!(bounds(cx, other).size.height * 1.5 < calls, "{other}");
    }
    tap(cx, "usage-source-1");
    until(cx, "Claude's figures", |cx| {
        nodes(cx)
            .iter()
            .any(|[_, name, _]| name == "1,034 Sessions")
    });
}

#[gpui::test]
fn the_menu_has_every_platform_and_gives_the_focus_back(cx: &mut TestAppContext) {
    let mut data = Data::skills(5);
    data.providers = vec![
        provider("Claude", 3, true),
        provider("Codex", 0, false),
        provider("Cursor", 5, true),
        // Calls of an earlier scan.
        provider("Kiro", 2, false),
        provider("Gemini", 0, true),
    ];
    let usage = Usage::new(data.clone());
    data.skills.truncate(2);
    let usage = usage.platform("Kiro", data);
    let (_, cx) = open(cx, &usage);
    wait(cx, "usage-rank-0");
    for (button, there) in [
        ("usage-source-0", true),
        ("usage-source-1", true),
        ("usage-source-2", false),
        ("usage-source-3", true),
        ("usage-source-4", true),
        ("usage-source-5", false),
    ] {
        assert_eq!(has(cx, button), there, "{button}");
    }
    tap(cx, "usage-health");
    let states = |cx: &mut VisualTestContext| {
        let mut items = nodes(cx)
            .into_iter()
            .filter(|[role, ..]| role == "MenuItem")
            .map(|[_, name, state]| format!("{name}: {state}"))
            .collect::<Vec<_>>();
        items.sort();
        items
    };
    let all = [
        "Claude: Available · 3 calls",
        "Codex: Unavailable · 0 calls",
        "Cursor: Available · 5 calls",
        "Gemini: Available · 0 calls",
        "Kiro: Unavailable · 2 calls",
    ];
    assert_eq!(states(cx), all);
    let menu = bounds(cx, "menu-item-provider-3");
    assert!(menu.right() < px(1200.), "{menu:?}");

    // Closed either way, the button that opened it has the focus.
    press(cx, "escape");
    assert!(states(cx).is_empty());
    press(cx, "enter");
    assert_eq!(states(cx), all);
    tap(cx, "menu-item-provider-3");
    wait(cx, "usage-size-2");
    assert!(states(cx).is_empty());
    press(cx, "enter");
    assert_eq!(states(cx), all);
}

#[gpui::test]
fn tabs_and_routes_come_back_to_the_same_rows(cx: &mut TestAppContext) {
    let (h, cx) = open(cx, &Usage::new(Data::skills(100).with_unused(100)));
    wait(cx, "usage-rank-0");
    tap(cx, "usage-matches-1");
    tap(cx, "usage-rank-head-skill");
    wait(cx, "usage-size-99");
    wheel(cx, "usage-ranking", px(-300.));
    let ranked = bounds(cx, "usage-rank-line-10");
    assert!(!has(cx, "usage-rank-line-0"));

    tap(cx, "usage-tabs-1");
    tap(cx, "unused-threshold-0");
    tap(cx, "unused-state-1");
    tap(cx, "usage-unused-head-skill");
    wheel(cx, "usage-unused-list", px(-500.));
    let unused = bounds(cx, "usage-unused-14");
    assert!(!has(cx, "usage-unused-0"));
    let days = bounds(cx, "unused-threshold-0");

    for _ in 0..2 {
        tap(cx, "usage-tabs-0");
        assert_eq!(bounds(cx, "usage-rank-line-10"), ranked);
        assert!(has(cx, "usage-size-99"));
        says(cx, "99 / 100 skills");
        tap(cx, "usage-tabs-1");
        assert_eq!(bounds(cx, "usage-unused-14"), unused);
        assert_eq!(bounds(cx, "unused-threshold-0"), days);
        says(cx, "100 / 100 unused");
        says(cx, "Skill, sorted ascending");
        // The open tab is still open after a visit to another page.
        for route in [Route::Dashboard, Route::Usage] {
            h.view.update(cx, |view, cx| view.navigate(route, cx));
            redraw(cx);
        }
        assert_eq!(bounds(cx, "usage-unused-14"), unused);
    }
    // Nothing of it is a setting, so the next start begins at the defaults.
    assert_eq!(h.store.take(), []);
}

#[gpui::test]
fn placeholders_stand_where_the_content_comes(cx: &mut TestAppContext) {
    let usage = Usage::new(Data::skills(30).with_unused(30));
    usage.hold(Some(|_| true));
    let (_, cx) = open_wide(cx, &usage);
    let blocks = |cx: &mut VisualTestContext| {
        [
            "usage-figures",
            "usage-calls",
            "usage-sources",
            "usage-source-0",
            "usage-health",
            "usage-tabs",
            "usage-list",
            "usage-aside",
        ]
        .map(|id| (id, bounds(cx, id)))
    };
    let before = blocks(cx);
    assert_eq!(tabs(cx), ["Call ranking", "Unused"]);
    assert!(!nodes(cx).iter().any(|[_, name, _]| name == "0 Calls"));
    tap(cx, "usage-tabs-1");
    let list = bounds(cx, "usage-list");
    tap(cx, "usage-tabs-0");

    usage.hold(None);
    wait(cx, "usage-rank-0");
    for ((id, before), (_, after)) in before.into_iter().zip(blocks(cx)) {
        assert!(
            near(before.origin.x, after.origin.x)
                && near(before.origin.y, after.origin.y)
                && near(before.size.height, after.size.height),
            "{id} moves from {before:?} to {after:?}"
        );
    }
    tap(cx, "usage-tabs-1");
    wait(cx, "usage-unused-0");
    assert_eq!(bounds(cx, "usage-list"), list);
}
