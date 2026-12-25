//! The column beside the list: the last 16 weeks, the latest calls, and in
//! their place the statistics of one skill.

use super::table::focused;
use super::*;
use gpui::{point, px, Bounds, Pixels, VisualTestContext};
use skillport_core::services::usage::aggregate::{RecentSkillCall, SkillProjectCount};
use support::ui::{bounds, click};

/// The window, the column in it and a day of the heatmap: at the lower limit,
/// at 28 % of the content and at the upper limit.
const WIDTHS: [(f32, f32, f32); 3] = [
    (1440., 360., 17.9),
    (2048., 495., 26.3),
    (2560., 520., 27.9),
];

fn near(a: Pixels, b: Pixels) -> bool {
    (a - b).abs() <= px(1.)
}

#[track_caller]
fn same(what: &str, a: Bounds<Pixels>, b: Bounds<Pixels>) {
    assert!(
        near(a.left(), b.left())
            && near(a.top(), b.top())
            && near(a.right(), b.right())
            && near(a.bottom(), b.bottom()),
        "{what}: {a:?} is not {b:?}"
    );
}

/// What a card leaves its content: 16 and the line around it are gone.
fn inside(card: Bounds<Pixels>) -> Bounds<Pixels> {
    card.inset(px(17.))
}

#[gpui::test]
fn the_column_widens_with_the_window_and_ends_with_the_list(cx: &mut TestAppContext) {
    let (_, cx) = open_wide(cx, &Usage::new(Data::skills(1000)));
    wait(cx, "usage-rank-0");
    for (window, width, _) in WIDTHS {
        // The second window is too short for it all and scrolls the page.
        for height in [1200., 480.] {
            resize(cx, window, height);
            let [list, aside, heatmap, recent] =
                ["usage-list", "usage-aside", "usage-heatmap", "usage-recent"]
                    .map(|id| bounds(cx, id));
            let at = format!("in a {window} x {height} window");
            assert!(near(aside.size.width, px(width)), "{at}: {aside:?}");
            assert!(near(aside.right(), px(window - 24.)), "{at}: {aside:?}");
            assert!(
                near(aside.left() - list.right(), px(24.)),
                "{at}: {aside:?}"
            );
            assert!(near(aside.top(), list.top()), "{at}: {aside:?}, {list:?}");
            assert!(
                near(aside.bottom(), list.bottom()),
                "{at}: {aside:?}, {list:?}"
            );
            // The heatmap has what it needs, the calls have the rest.
            assert!(near(recent.top() - heatmap.bottom(), px(24.)), "{at}");
            assert!(near(recent.bottom(), aside.bottom()), "{at}: {recent:?}");
        }
    }
}

#[gpui::test]
fn the_heatmap_fills_the_column_with_square_days_that_can_be_read(cx: &mut TestAppContext) {
    let (_, cx) = open_wide(cx, &Usage::new(Data::skills(3)));
    wait(cx, "usage-rank-0");
    for (window, _, side) in WIDTHS {
        resize(cx, window, 1200.);
        let (card, grid) = (bounds(cx, "usage-heatmap"), bounds(cx, "usage-chart"));
        let at = format!("in a {window} window");
        assert!(
            near(grid.right(), inside(card).right()),
            "{at}: {grid:?}, {card:?}"
        );
        assert!(near(grid.size.width, px(side) * 16.), "{at}: {grid:?}");
        assert!(near(grid.size.height, px(side) * 7.), "{at}: {grid:?}");
        for day in [0, 6, 7, 58, 111] {
            let cell = bounds(cx, tag(format!("usage-heat-{day}")));
            let (week, weekday) = ((day / 7) as f32, (day % 7) as f32);
            let corner = grid.origin + point(px(side) * week, px(side) * weekday);
            same(
                &format!("day {day} {at}"),
                cell,
                Bounds::new(corner, gpui::size(px(side), px(side))),
            );
            let date = days()[day].date.clone();
            let readout = tag(format!("usage-readout-{date}-{day}"));
            hover(cx, cell.center(), &format!("{date}: {day} calls"));
            // Up to its edges the day under the pointer is the day that is read.
            let edge = point(px(2.), px(2.));
            for position in [cell.origin + edge, cell.bottom_right() - edge] {
                tap(cx, "usage-heat-50");
                assert!(!has(cx, readout), "day {day} {at}");
                click(cx, position.x, position.y);
                assert!(has(cx, readout), "day {day} {at}");
            }
        }
        tap(cx, "usage-heat-50");
        press(cx, "right down");
        assert!(has(cx, "usage-readout-2026-01-25-58"), "{at}");
        press(cx, "left up");
        assert!(has(cx, "usage-readout-2026-01-17-50"), "{at}");
        press(cx, "home");
        assert!(has(cx, "usage-readout-2025-11-28-0"), "{at}");
    }
}

#[gpui::test]
fn a_day_with_a_thousand_calls_has_a_separator_in_both_charts(cx: &mut TestAppContext) {
    let mut data = Data::skills(3);
    data.heatmap[111].count = 1234;
    let (_, cx) = open_wide(cx, &Usage::new(data));
    wait(cx, "usage-rank-0");
    says(
        cx,
        "Skill calls over the last 16 weeks · 2026-03-19: 1,234 calls",
    );
    let today = bounds(cx, "usage-heat-111").center();
    hover(cx, today, "2026-03-19: 1,234 calls");
    tap(cx, "usage-rank-0");
    wait(cx, "usage-detail-ready");
    let today = bounds(cx, "usage-detail-heat-111").center();
    hover(cx, today, "2026-03-19: 1,234 calls");
}

#[gpui::test]
fn days_that_are_still_to_come_have_no_cell(cx: &mut TestAppContext) {
    let mut data = Data::skills(3);
    // From a Monday to a Sunday, with calls on every day of the last week.
    data.heatmap = days_from("2025-12-01");
    let (_, cx) = open_wide(cx, &Usage::new(data).today_is("2026-03-18"));
    wait(cx, "usage-rank-0");
    // Today is a Wednesday: three days in the last week.
    let days = |cx: &mut VisualTestContext, chart: &str| {
        (0..112)
            .filter(|day| has(cx, tag(format!("{chart}-heat-{day}"))))
            .collect::<Vec<_>>()
    };
    assert_eq!(days(cx, "usage"), (0..108).collect::<Vec<_>>());
    let today = "usage-readout-2026-03-18-107";
    assert!(has(cx, today));
    // Not to be reached by any key, nor by a click where Thursday would be.
    tap(cx, "usage-heat-94");
    for keys in ["end", "down", "right", "up right", "left right"] {
        press(cx, keys);
        assert!(has(cx, today), "{keys}");
    }
    let wednesday = bounds(cx, "usage-heat-107");
    let (x, thursday) = (wednesday.center().x, wednesday.bottom() + px(5.));
    click(cx, x, thursday);
    assert!(has(cx, today));
    assert!(!nodes(cx)
        .iter()
        .any(|[_, name, _]| name.contains("2026-03-19")));

    tap(cx, "usage-rank-0");
    wait(cx, "usage-detail-ready");
    assert_eq!(days(cx, "usage-detail"), (0..108).collect::<Vec<_>>());
    assert!(has(cx, "usage-detail-readout-2026-03-18-107"));
}

/// Calls an hour apart. The first is in a project with a short name; the next
/// one, of a skill that can be opened, in a project whose name fits no column.
pub fn calls(count: usize) -> Vec<RecentSkillCall> {
    (0..count)
        .map(|i| RecentSkillCall {
            project: format!("/root/{}", short_and_long()[i % 2]),
            resolved_skill_id: (i % 2 == 1).then(|| i.to_string()),
            ..call(
                &format!("called-{i}"),
                1_770_000_000_000 - i as i64 * 3_600_000,
            )
        })
        .collect()
}

#[gpui::test]
fn recent_calls_take_the_rest_of_the_column_and_keep_their_times(cx: &mut TestAppContext) {
    let mut data = Data::skills(3);
    data.recent = calls(12);
    let (_, cx) = open_wide(cx, &Usage::new(data));
    wait(cx, "usage-recent-0");
    says(cx, "Latest 12");
    for (window, ..) in WIDTHS {
        resize(cx, window, 1200.);
        let (card, list) = (bounds(cx, "usage-recent"), bounds(cx, "usage-recent-calls"));
        assert!(near(list.left(), inside(card).left()), "{list:?}, {card:?}");
        assert!(
            near(list.right(), inside(card).right()),
            "{list:?}, {card:?}"
        );
        assert!(
            near(list.bottom(), inside(card).bottom()),
            "{list:?}, {card:?}"
        );
        let mut times = Vec::new();
        for i in 0..2 {
            let row = bounds(cx, tag(format!("usage-recent-{i}")));
            let project = bounds(cx, tag(format!("recent-project-{i}")));
            let time = bounds(cx, tag(format!("recent-time-{i}")));
            assert!(project.right() <= time.left(), "{project:?}, {time:?}");
            assert!(time.right() <= row.right(), "{time:?}, {row:?}");
            times.push((time.left(), time.right()));
        }
        // The long name gives way, not the time next to it.
        assert_eq!(times[0], times[1], "in a {window} window");
    }
    // The wheel moves the calls and leaves the page where it is.
    resize(cx, 1280., 800.);
    let list = bounds(cx, "usage-recent-calls");
    assert!(bounds(cx, "usage-recent-11").top() > list.bottom());
    wheel(cx, "usage-recent-calls", px(-2000.));
    let last = bounds(cx, "usage-recent-11");
    assert!(last.bottom() <= list.bottom(), "{last:?}, {list:?}");
    assert_eq!(bounds(cx, "usage-recent-calls"), list);
}

#[gpui::test]
fn a_short_window_keeps_the_heatmap_and_two_calls(cx: &mut TestAppContext) {
    let mut data = Data::skills(1000);
    data.recent = calls(12);
    let (_, cx) = open_wide(cx, &Usage::new(data));
    wait(cx, "usage-recent-0");
    resize(cx, 1280., 480.);
    let (calls, second) = (
        bounds(cx, "usage-recent-calls"),
        bounds(cx, "usage-recent-1"),
    );
    assert!(second.bottom() <= calls.bottom(), "{second:?}, {calls:?}");
    let heatmap = bounds(cx, "usage-heatmap");
    let readout = bounds(cx, "usage-readout-2026-03-19-111");
    assert!(readout.bottom() <= inside(heatmap).bottom() + px(1.));
    // All of it can be scrolled to.
    wheel_page(cx, px(-2000.));
    assert!(bounds(cx, "usage-recent-1").bottom() <= px(480.));
}

#[gpui::test]
fn without_calls_the_column_counts_none(cx: &mut TestAppContext) {
    let (_, cx) = open_wide(cx, &Usage::new(Data::empty()));
    wait(cx, "usage-size-0");
    says(cx, "No activity in this period");
    assert!(!nodes(cx)
        .iter()
        .any(|[_, name, _]| name.starts_with("Latest")));
    assert!(near(
        bounds(cx, "usage-recent").bottom(),
        bounds(cx, "usage-list").bottom()
    ));
}

const BESIDE: [&str; 2] = ["usage-list", "usage-aside"];

/// The heatmap and the calls, or the detail in their place.
#[track_caller]
fn shows(cx: &mut VisualTestContext, detail: bool) {
    for (id, there) in [
        ("usage-detail", detail),
        ("usage-heatmap", !detail),
        ("usage-heat-0", !detail),
        ("usage-recent", !detail),
        ("usage-recent-0", !detail),
    ] {
        assert_eq!(has(cx, id), there, "{id}");
    }
}

#[gpui::test]
fn a_detail_takes_the_column_and_leaves_the_list_where_it_is(cx: &mut TestAppContext) {
    let mut data = Data::skills(1000);
    data.recent = calls(12);
    let usage = Usage::new(data);
    let (_, cx) = open_wide(cx, &usage);
    wait(cx, "usage-rank-0");
    for (width, height) in [(1280., 800.), (1280., 480.), (2048., 1300.)] {
        resize(cx, width, height);
        // Neither the page, if it can scroll, nor the list is at its top.
        wheel_page(cx, px(-180.));
        wheel(cx, "usage-ranking", px(-130.));
        for trigger in ["usage-rank-4", "usage-recent-0"] {
            let row = bounds(cx, "usage-rank-4");
            let [list, aside] = BESIDE.map(|id| bounds(cx, id));
            shows(cx, false);
            tap(cx, trigger);
            wait(cx, "usage-detail-ready");
            shows(cx, true);
            for closed in [false, true] {
                if closed {
                    tap(cx, "usage-close");
                    shows(cx, false);
                } else {
                    assert_eq!(bounds(cx, "usage-detail"), aside, "{trigger}");
                }
                assert_eq!(bounds(cx, "usage-rank-4"), row, "{trigger}");
                assert_eq!(BESIDE.map(|id| bounds(cx, id)), [list, aside], "{trigger}");
            }
        }
        wheel(cx, "usage-ranking", px(2000.));
        wheel_page(cx, px(2000.));
    }
}

fn details(request: &Request) -> bool {
    matches!(request, Request::Detail(..))
}

#[gpui::test]
fn only_the_skill_clicked_last_is_shown(cx: &mut TestAppContext) {
    // item-0000 has three calls, item-0001 two, item-0002 one.
    let usage = Usage::new(Data::skills(3));
    let (_, cx) = open_wide(cx, &usage);
    wait(cx, "usage-rank-0");
    let calls = |cx: &mut VisualTestContext| {
        nodes(cx)
            .into_iter()
            .map(|[_, name, _]| name)
            .filter(|name| name.ends_with(" calls · 1 sessions"))
            .collect::<Vec<_>>()
    };
    // The answers to the first two are late.
    usage.hold(Some(details));
    tap(cx, "usage-rank-0");
    tap(cx, "usage-rank-1");
    usage.hold(Some(
        |r| matches!(r, Request::Detail(skill, _) if skill != "item-0002"),
    ));
    tap(cx, "usage-rank-2");
    wait(cx, "usage-detail-ready");
    says(cx, "item-0002");
    assert_eq!(calls(cx), ["1 calls · 1 sessions"]);
    usage.hold(None);
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert_eq!(calls(cx), ["1 calls · 1 sessions"]);
    }

    // The answer to the last one is late: nothing of the skill before it stays.
    usage.hold(Some(
        |r| matches!(r, Request::Detail(skill, _) if skill == "item-0000"),
    ));
    tap(cx, "usage-rank-1");
    wait(cx, "usage-detail-ready");
    assert_eq!(calls(cx), ["2 calls · 1 sessions"]);
    tap(cx, "usage-rank-0");
    says(cx, "item-0000");
    assert!(!has(cx, "usage-detail-ready"));
    assert!(calls(cx).is_empty());
    usage.hold(None);
    wait(cx, "usage-detail-ready");
    assert_eq!(calls(cx), ["3 calls · 1 sessions"]);
}

#[gpui::test]
fn a_detail_is_read_and_fails_in_the_same_place(cx: &mut TestAppContext) {
    let usage = Usage::new(Data::skills(3));
    let (_, cx) = open_wide(cx, &usage);
    wait(cx, "usage-rank-0");
    let aside = bounds(cx, "usage-aside");
    usage.hold(Some(details));
    tap(cx, "usage-rank-0");
    wait(cx, "usage-detail");
    assert!(!has(cx, "usage-detail-ready") && !has(cx, "usage-detail-failed"));
    assert_eq!(bounds(cx, "usage-detail"), aside);
    usage.fail(Some(details));
    usage.hold(None);
    wait(cx, "usage-detail-failed");
    shows(cx, true);
    assert_eq!(bounds(cx, "usage-detail"), aside);
    let error = bounds(cx, "usage-detail-failed");
    assert!(error.right() <= inside(aside).right(), "{error:?}");
    // The next click is another try.
    usage.fail(None);
    tap(cx, "usage-rank-0");
    wait(cx, "usage-detail-ready");
    assert_eq!(bounds(cx, "usage-detail"), aside);
    tap(cx, "usage-close");
    shows(cx, false);
}

#[gpui::test]
fn closing_a_detail_gives_the_focus_back(cx: &mut TestAppContext) {
    let mut data = Data::skills(30);
    data.recent = calls(12);
    let usage = Usage::new(data);
    let (_, cx) = open_wide(cx, &usage);
    wait(cx, "usage-recent-0");
    let again = |cx: &mut VisualTestContext, skill: &str| {
        press(cx, "enter");
        wait(cx, "usage-detail-ready");
        let asked = usage.requests();
        assert_eq!(asked.last(), Some(&Request::Detail(skill.into(), None)));
        press(cx, "enter");
        assert!(!has(cx, "usage-detail"), "{skill}");
    };
    // A call further down than the column shows: it is still there.
    wheel(cx, "usage-recent-calls", px(-2000.));
    let call = bounds(cx, "usage-recent-10");
    tap(cx, "usage-recent-10");
    tap(cx, "usage-close");
    assert_eq!(bounds(cx, "usage-recent-10"), call);
    again(cx, "called-10");
    assert_eq!(bounds(cx, "usage-recent-10"), call);
    // A row, also when another one's detail was open before.
    tap(cx, "usage-rank-0");
    tap(cx, "usage-rank-2");
    tap(cx, "usage-close");
    again(cx, "item-0002");
    // The only row that Installed takes away: the list has the focus.
    tap(cx, "usage-rank-0");
    tap(cx, "usage-matches-1");
    wait(cx, "usage-size-29");
    tap(cx, "usage-close");
    again(cx, "item-0001");
    press(cx, "down");
    again(cx, "item-0002");
}

#[gpui::test]
fn a_detail_outlives_the_tab_but_not_the_platform_or_the_target(cx: &mut TestAppContext) {
    let usage = Usage::new(Data::skills(5))
        .platform("Claude", Data::skills(4))
        .target("wsl-ubuntu", Data::skills(3));
    let (h, cx) = open_wide(cx, &usage);
    tap(cx, "usage-rank-0");
    wait(cx, "usage-detail-ready");
    let detail = bounds(cx, "usage-detail");
    for (tab, row) in [
        ("usage-tabs-1", "usage-unused-0"),
        ("usage-tabs-0", "usage-rank-0"),
    ] {
        tap(cx, tab);
        wait(cx, row);
        assert!(has(cx, "usage-detail-ready"));
        assert_eq!(bounds(cx, "usage-detail"), detail);
    }
    tap(cx, "usage-source-1");
    wait(cx, "usage-size-4");
    shows(cx, false);
    tap(cx, "usage-rank-0");
    wait(cx, "usage-detail-ready");
    h.target
        .update(cx, |model, cx| model.switch("wsl-ubuntu", cx));
    wait(cx, "usage-size-3");
    shows(cx, false);
}

#[gpui::test]
fn the_list_gets_the_focus_of_a_detail_that_went_with_its_platform(cx: &mut TestAppContext) {
    let usage = Usage::default();
    let there = |usage: &Usage| {
        usage.set("local", None, Data::skills(9));
        usage.set("local", Some("Claude"), Data::skills(4));
    };
    there(&usage);
    let (h, cx) = open_wide(cx, &usage);
    // Beside the list, and in its place.
    for width in [1280., 1200.] {
        resize(cx, width, 800.);
        there(&usage);
        tap(cx, "usage-refresh");
        tap(cx, "usage-source-1");
        wait(cx, "usage-size-4");
        tap(cx, "usage-rank-0");
        wait(cx, "usage-detail-ready");
        assert_eq!(focused(cx), "Close usage detail");
        // A scan in the background finds no calls of the platform any more.
        let mut gone = Data::skills(7);
        gone.providers = vec![provider("Claude", 0, true), provider("Codex", 7, true)];
        usage.set("local", None, gone.clone());
        usage.set("local", Some("Claude"), gone);
        h.usage
            .update(cx, |model, cx| model.scan_completed("local", cx));
        wait(cx, "usage-size-7");
        assert!(!has(cx, "usage-detail"));
        assert_eq!(focused(cx), "item-0000 7 calls", "in a {width} window");
        press(cx, "down");
        assert_eq!(focused(cx), "item-0001 6 calls", "in a {width} window");
    }
}

/// Twelve projects, the second with a name that fits no column.
pub fn projects() -> Vec<SkillProjectCount> {
    (0..12)
        .map(|i| SkillProjectCount {
            project: format!("/root/{}", short_and_long()[i % 2]),
            count: 12 - i as i64,
            sessions: 1,
            last_used_ms: 1,
        })
        .collect()
}

#[gpui::test]
fn the_figures_of_a_detail_are_below_each_other_and_not_cut_off(cx: &mut TestAppContext) {
    let mut data = Data::skills(3);
    data.projects = projects();
    data.skills[1].count = 1200;
    data.skills[1].sessions = 1100;
    data.skills[1].static_token_estimate = Some(1234);
    data.skills[1].static_byte_count = Some(4936);
    let last = data.skills[1].last_used_ms;
    let [_, long] = short_and_long();
    data.skills[2].skill = long.clone();
    let (_, cx) = open_wide(cx, &Usage::new(data));
    wait(cx, "usage-rank-0");
    tap(cx, "usage-rank-0");
    wait(cx, "usage-detail-ready");
    for text in [
        "item-0001".to_owned(),
        "1,200 calls · 1,100 sessions".into(),
        format!("First used {}", local(1)),
        format!("Last used {}", local(last)),
        "SKILL.md estimate About 1,234 tokens".into(),
        "Static estimate, not actual consumption".into(),
    ] {
        says(cx, &text);
    }
    assert!(has(cx, "detail-open"));
    for (window, width, _) in WIDTHS {
        // Everything fits, and the projects have the rest.
        resize(cx, window, 1200.);
        let room = inside(bounds(cx, "usage-detail"));
        assert!(near(room.size.width, px(width - 34.)), "{room:?}");
        let mut above = room.top();
        for id in [
            "usage-close",
            "usage-detail-skill",
            "usage-detail-calls",
            "usage-detail-first",
            "usage-detail-last",
            "usage-detail-estimate",
            "usage-detail-note",
            "usage-detail-chart",
            "usage-projects",
        ] {
            let block = bounds(cx, id);
            assert!(block.top() >= above - px(1.), "{id} in {window}: {block:?}");
            assert!(
                block.left() >= room.left() - px(1.) && block.right() <= room.right() + px(1.),
                "{id} in {window}: {block:?}, {room:?}"
            );
            above = block.bottom();
        }
        let [days, first, projects] = [
            "usage-detail-heat-0",
            "usage-detail-chart",
            "usage-projects",
        ]
        .map(|id| bounds(cx, id));
        assert!(near(first.right(), room.right()), "{first:?}, {room:?}");
        assert!(near(days.size.width, days.size.height), "{days:?}");
        assert!(
            near(projects.bottom(), room.bottom()),
            "{projects:?}, {room:?}"
        );
    }

    // A name that does not fit is cut off, not the buttons above it.
    let close = bounds(cx, "usage-close");
    tap(cx, "usage-rank-2");
    wait(cx, "usage-detail-ready");
    says(cx, &long);
    let (card, name) = (bounds(cx, "usage-detail"), bounds(cx, "usage-detail-skill"));
    assert!(
        near(name.right(), inside(card).right()),
        "{name:?}, {card:?}"
    );
    assert_eq!(bounds(cx, "usage-close"), close);
    hover(cx, name.center(), &long);

    // No estimate is not an estimate of zero.
    tap(cx, "usage-rank-1");
    wait(cx, "usage-detail-ready");
    says(cx, "SKILL.md estimate Unavailable");
    assert!(!has(cx, "usage-detail-note") && !has(cx, "detail-open"));
}

#[gpui::test]
fn the_wheel_reaches_every_project_of_a_detail(cx: &mut TestAppContext) {
    let mut data = Data::skills(3);
    data.projects = projects();
    let (_, cx) = open_wide(cx, &Usage::new(data));
    wait(cx, "usage-rank-0");
    // With room for the detail, and with less than it needs.
    for height in [1000., 480.] {
        resize(cx, 1280., height);
        tap(cx, "usage-rank-1");
        wait(cx, "usage-detail-ready");
        wheel_page(cx, px(-2000.));
        let room = inside(bounds(cx, "usage-detail"));
        let body = "usage-detail-body";
        assert!(near(bounds(cx, body).bottom(), room.bottom()));
        wheel(cx, body, px(-2000.));
        let list = bounds(cx, "usage-projects");
        assert!(
            list.bottom() <= room.bottom() + px(1.),
            "{list:?}, {room:?}"
        );
        assert!(list.size.height >= px(119.), "three projects: {list:?}");
        until(cx, "the last project", |cx| {
            wheel(cx, "usage-projects", px(-40.));
            cx.debug_bounds("usage-project-11")
                .is_some_and(|row| row.bottom() <= list.bottom() + px(1.))
        });
        assert!(!has(cx, "usage-project-0"));
        // The next detail starts at its beginning.
        tap(cx, "usage-rank-2");
        wait(cx, "usage-project-0");
        assert!(has(cx, "usage-detail-calls"));
        let (first, area) = (bounds(cx, "usage-detail-calls"), bounds(cx, body));
        assert!(near(first.top(), area.top()), "{first:?}, {area:?}");
        wheel_page(cx, px(2000.));
        tap(cx, "usage-close");
    }
}
