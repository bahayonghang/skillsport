//! The ranking as a table: its columns, its header, the order of its rows and
//! what a row says.

use super::*;
use gpui::{px, Modifiers, Pixels, VisualTestContext};
use skillport_core::services::usage::UsageSkillMatchStatus;
use support::ui::{accessible_tree, bounds};

fn near(a: Pixels, b: Pixels) -> bool {
    (a - b).abs() <= px(1.)
}

/// Six skills with ties: Beta, delta and gamma were called equally often, delta
/// and gamma also at the same time. Zeta has no central skill.
fn six() -> Data {
    let mut data = Data::skills(0);
    data.skills = [
        ("gamma", 40, 300),
        ("alpha", 1200, 500),
        ("Zeta", 6141, 100),
        ("Beta", 40, 700),
        ("epsilon", 1, 900),
        ("delta", 40, 300),
    ]
    .map(|(name, count, last)| skill(name, count, last))
    .into();
    data.skills[2].match_status = UsageSkillMatchStatus::Unmatched;
    data.skills[2].resolved_skill_id = None;
    data
}

pub fn tree(cx: &mut VisualTestContext) -> serde_json::Value {
    cx.simulate_accessibility_activation();
    redraw(cx);
    let tree = cx.update(|window, _| window.debug_a11y_tree_json());
    accessible_tree(&tree.expect("accessibility tree is active"))
}

/// What a screen reader says at each key press.
#[track_caller]
pub fn focused(cx: &mut VisualTestContext) -> String {
    let tree = tree(cx);
    let node = ["active_descendant_focus", "gpui_focus"]
        .into_iter()
        .find_map(|key| tree[key].as_str())
        .expect("something has the focus");
    let name = &tree["nodes"][node]["aria"]["label"];
    name.as_str().unwrap_or_default().into()
}

/// The rows from the top as they are read out: `place name count calls`.
pub fn ranked(cx: &mut VisualTestContext) -> Vec<String> {
    let tree = tree(cx);
    let mut rows = tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .filter_map(|node| {
            let aria = &node["aria"];
            Some((
                aria["position_in_set"].as_u64()?,
                aria["label"].as_str()?.to_owned(),
            ))
        })
        .collect::<Vec<_>>();
    rows.sort();
    rows.into_iter()
        .map(|(place, name)| format!("{place} {name}"))
        .collect()
}

/// The header buttons of the columns `titles`, as they are read out.
pub fn headers(cx: &mut VisualTestContext, titles: [&str; 3]) -> Vec<String> {
    let names = nodes(cx)
        .into_iter()
        .filter(|[role, ..]| role == "Button")
        .map(|[_, name, _]| name)
        .collect::<Vec<_>>();
    titles
        .into_iter()
        .flat_map(|title| {
            let state = format!("{title}, ");
            names
                .iter()
                .filter(move |name| *name == title || name.starts_with(&state))
                .cloned()
        })
        .collect()
}

const BY_CALLS: [&str; 6] = [
    "1 Zeta 6,141 calls",
    "2 alpha 1,200 calls",
    "3 Beta 40 calls",
    "4 delta 40 calls",
    "5 gamma 40 calls",
    "6 epsilon 1 calls",
];

#[gpui::test]
fn a_header_sorts_by_its_column_and_turns_round_the_second_time(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, &Usage::new(six()));
    resize(cx, 1440., 900.);
    wait(cx, "usage-rank-5");
    assert!(!has(cx, "usage-sort-0"), "the sort buttons are gone");
    assert_eq!(ranked(cx), BY_CALLS);
    let titles = ["Skill", "Last used", "Calls"];
    assert_eq!(
        headers(cx, titles),
        ["Skill", "Last used", "Calls, sorted descending"]
    );
    // Different values turn round; the equal ones keep their order.
    let expected: [(&str, [&str; 6], [&str; 3]); 6] = [
        (
            "usage-rank-head-calls",
            ["epsilon", "Beta", "delta", "gamma", "alpha", "Zeta"],
            ["Skill", "Last used", "Calls, sorted ascending"],
        ),
        (
            "usage-rank-head-last-used",
            ["epsilon", "Beta", "alpha", "delta", "gamma", "Zeta"],
            ["Skill", "Last used, sorted descending", "Calls"],
        ),
        (
            "usage-rank-head-last-used",
            ["Zeta", "delta", "gamma", "alpha", "Beta", "epsilon"],
            ["Skill", "Last used, sorted ascending", "Calls"],
        ),
        (
            "usage-rank-head-skill",
            ["alpha", "Beta", "delta", "epsilon", "gamma", "Zeta"],
            ["Skill, sorted ascending", "Last used", "Calls"],
        ),
        (
            "usage-rank-head-skill",
            ["Zeta", "gamma", "epsilon", "delta", "Beta", "alpha"],
            ["Skill, sorted descending", "Last used", "Calls"],
        ),
        (
            "usage-rank-head-calls",
            ["Zeta", "alpha", "Beta", "delta", "gamma", "epsilon"],
            ["Skill", "Last used", "Calls, sorted descending"],
        ),
    ];
    for (header, names, state) in expected {
        tap(cx, header);
        let rows = ranked(cx);
        for (place, (row, name)) in rows.iter().zip(names).enumerate() {
            let start = format!("{} {name} ", place + 1);
            assert!(row.starts_with(&start), "{header}: {rows:?}, not {names:?}");
        }
        assert_eq!(headers(cx, titles), state);
    }
    assert_eq!(ranked(cx), BY_CALLS);
}

/// How a table tags its parts.
pub struct Tags {
    pub id: &'static str,
    pub list: &'static str,
    pub columns: &'static [&'static str],
}

pub const RANKING: Tags = Tags {
    id: "usage-rank",
    list: "usage-ranking",
    columns: &[
        "place",
        "skill",
        "status",
        "projects",
        "sessions",
        "last-used",
        "share",
        "calls",
    ],
};

/// The columns of the header, each checked against the cells of `rows`: the
/// same edges, one after the other, none past the end of the list.
#[track_caller]
pub fn aligned(cx: &mut VisualTestContext, table: &Tags, rows: &[usize]) -> Vec<&'static str> {
    let list = bounds(cx, table.list);
    let mut end = list.left();
    let mut shown = vec![];
    for &column in table.columns {
        let header = tag(format!("{}-head-{column}", table.id));
        let there = has(cx, header);
        for row in rows {
            let cell = tag(format!("{}-cell-{row}-{column}", table.id));
            assert_eq!(has(cx, cell), there, "{cell} without its header");
            if there {
                let (header, cell) = (bounds(cx, header), bounds(cx, cell));
                assert!(
                    near(header.left(), cell.left()) && near(header.right(), cell.right()),
                    "{column} of row {row} is at {cell:?}, its header at {header:?}"
                );
            }
        }
        if there {
            let header = bounds(cx, header);
            assert!(header.left() >= end - px(1.), "{column} covers another one");
            end = header.right();
            shown.push(column);
        }
    }
    assert!(end <= list.right() + px(1.), "{shown:?} leave the list");
    shown
}

#[gpui::test]
fn the_header_stays_above_the_columns_of_every_row(cx: &mut TestAppContext) {
    let mut data = Data::skills(1000);
    for (row, name) in data.skills.iter_mut().zip(short_and_long()) {
        row.skill = name;
    }
    let (_, cx) = open(cx, &Usage::new(data));
    wait(cx, "usage-rank-0");
    resize(cx, 2048., 1100.);
    // The first row has a short name and no central skill, the second a name
    // too long for any row.
    assert_eq!(aligned(cx, &RANKING, &[0, 1, 2]), RANKING.columns);
    assert!(!has(cx, "usage-open-0") && has(cx, "usage-open-1"));

    let header = bounds(cx, "usage-rank-head-skill");
    let list = bounds(cx, "usage-ranking");
    assert!(header.top() > bounds(cx, "usage-list").top());
    assert!(near(header.bottom(), list.top()) || header.bottom() < list.top());
    wheel(cx, "usage-ranking", px(-900.));
    assert!(!has(cx, "usage-rank-0"));
    assert_eq!(bounds(cx, "usage-rank-head-skill"), header);
    assert_eq!(aligned(cx, &RANKING, &[30]), RANKING.columns);
    assert!(!has(cx, "usage-rank-100"), "only the rows in sight exist");
    until(cx, "the last row", |cx| {
        wheel(cx, "usage-ranking", px(-9000.));
        cx.debug_bounds("usage-rank-line-999")
            .is_some_and(|row| row.bottom() <= list.bottom() + px(1.))
    });
    assert_eq!(aligned(cx, &RANKING, &[999]), RANKING.columns);
}

#[gpui::test]
fn a_filter_counts_its_rows_and_leaves_the_bars_and_the_list_alone(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, &Usage::new(six()));
    resize(cx, 1440., 900.);
    wait(cx, "usage-rank-5");
    let list = bounds(cx, "usage-ranking");
    let row = bounds(cx, "usage-rank-0");
    let room = bounds(cx, "usage-rank-cell-0-share").size.width - px(16.);
    let bar = |cx: &mut VisualTestContext, id| bounds(cx, id).size.width;
    // Zeta has the most calls of all, 6141. alpha has 1200.
    assert!(near(bar(cx, "usage-share-0"), room));
    assert!(near(bar(cx, "usage-share-1"), room * (1200. / 6141.)));
    assert!(bar(cx, "usage-share-5") >= px(1.), "one call is not none");
    let counted = |cx: &mut VisualTestContext| {
        nodes(cx)
            .into_iter()
            .filter(|[role, name, _]| role == "Status" && name.ends_with(" skills"))
            .map(|[_, name, _]| name)
            .collect::<Vec<_>>()
    };
    assert!(counted(cx).is_empty());

    tap(cx, "usage-matches-1");
    assert_eq!(counted(cx), ["5 / 6 skills"]);
    assert_eq!(
        ranked(cx),
        [
            "1 alpha 1,200 calls",
            "2 Beta 40 calls",
            "3 delta 40 calls",
            "4 gamma 40 calls",
            "5 epsilon 1 calls",
        ]
    );
    assert!(near(bar(cx, "usage-share-0"), room * (1200. / 6141.)));
    tap(cx, "usage-rank-head-skill");
    assert_eq!(ranked(cx)[0], "1 alpha 1,200 calls");
    assert_eq!(counted(cx), ["5 / 6 skills"]);

    tap(cx, "usage-matches-2");
    assert_eq!(counted(cx), ["1 / 6 skills"]);
    assert_eq!(ranked(cx), ["1 Zeta 6,141 calls"]);
    assert_eq!(bounds(cx, "usage-ranking"), list);
    assert_eq!(bounds(cx, "usage-rank-0"), row);
}

/// Rests the mouse on the row and reads the tooltip.
#[track_caller]
pub fn tooltip(cx: &mut VisualTestContext, row: &'static str, text: &str) {
    // Off the last row first, whose tooltip would stay.
    for area in ["usage-calls", row] {
        let at = bounds(cx, area).center();
        cx.simulate_mouse_move(at, None, Modifiers::default());
        redraw(cx);
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
    }
    let tip = tag(format!("flat-tooltip:{text}"));
    assert!(has(cx, tip), "{row} does not say {text:?}");
}

#[gpui::test]
fn a_row_tells_what_the_columns_leave_out(cx: &mut TestAppContext) {
    let long = short_and_long()[1].clone();
    let mut data = Data::skills(2);
    data.skills[0].static_token_estimate = Some(12_345);
    data.skills[1].skill = long.clone();
    (data.skills[1].projects, data.skills[1].sessions) = (12, 3456);
    let last = local(data.skills[1].last_used_ms);
    let (h, cx) = open(cx, &Usage::new(data));
    wait(cx, "usage-rank-1");
    resize(cx, 2048., 900.);
    tooltip(
        cx,
        "usage-rank-0",
        "item-0000\nSKILL.md estimate · About 12,345 tokens\nStatic estimate, not actual consumption",
    );
    tooltip(
        cx,
        "usage-rank-1",
        &format!("{long}\nSKILL.md estimate unavailable"),
    );
    // Narrower and narrower: first the counts go, then the bar and the status.
    // At 1200 the list has the width of the column as well.
    let figures = format!("Status Matched · Projects 12 · Sessions 3,456 · Last used {last}");
    let left_out = [
        (1440., 232, "\nSessions 3,456"),
        (
            1220.,
            232,
            "\nStatus Matched · Projects 12 · Sessions 3,456",
        ),
        (1200., 232, ""),
        (1100., 232, "\nSessions 3,456"),
        (760., 232, &format!("\n{figures}")),
        // The widest sidebar in the smallest window.
        (760., 320, &format!("\n# 2 · {figures}")),
    ];
    for (width, sidebar, figures) in left_out {
        h.settings
            .update(cx, |settings, cx| settings.set_sidebar_width(sidebar, cx));
        resize(cx, width, 900.);
        tooltip(
            cx,
            "usage-rank-1",
            &format!("{long}{figures}\nSKILL.md estimate unavailable"),
        );
        aligned(cx, &RANKING, &[0, 1]);
    }
}

#[gpui::test]
fn the_focus_goes_through_the_header_and_stays_with_its_skill(cx: &mut TestAppContext) {
    let mut data = Data::skills(1000);
    for (i, row) in data.skills.iter_mut().enumerate() {
        row.last_used_ms = 5000 - i as i64;
    }
    let (_, cx) = open(cx, &Usage::new(data));
    wait(cx, "usage-rank-0");
    tap(cx, "usage-tabs-0");
    let path = ["tab"; 5].map(|key| {
        press(cx, key);
        focused(cx)
    });
    assert_eq!(
        path,
        [
            "All",
            "Skill",
            "Last used",
            "Calls, sorted descending",
            "item-0000 1,000 calls",
        ]
    );
    press(cx, "shift-tab enter");
    assert_eq!(focused(cx), "Calls, sorted ascending");
    // The row in use went to the end; the list shows its start.
    assert!(has(cx, "usage-rank-0") && !has(cx, "usage-rank-999"));
    press(cx, "tab");
    assert_eq!(focused(cx), "item-0000 1,000 calls");
    let list = bounds(cx, "usage-ranking");
    assert!(bounds(cx, "usage-rank-line-999").bottom() <= list.bottom() + px(1.));

    press(cx, "up up");
    assert_eq!(focused(cx), "item-0002 998 calls");
    tap(cx, "usage-rank-head-last-used");
    press(cx, "tab tab");
    assert_eq!(focused(cx), "item-0002 998 calls");
    assert!(has(cx, "usage-rank-2") && !has(cx, "usage-rank-997"));
    press(cx, "home shift-tab shift-tab space");
    assert_eq!(focused(cx), "Last used, sorted ascending");
    press(cx, "tab tab up");
    assert_eq!(focused(cx), "item-0001 999 calls");

    // The filter lets that skill through; after the next one it is gone.
    tap(cx, "usage-matches-1");
    press(cx, "tab tab tab tab");
    assert_eq!(focused(cx), "item-0001 999 calls");
    tap(cx, "usage-matches-2");
    press(cx, "tab tab tab tab");
    assert_eq!(focused(cx), "item-0000 1,000 calls");
    press(cx, "enter");
    wait(cx, "usage-detail-ready");
    tap(cx, "usage-close");

    // The page of a short window scrolls to the list with it.
    resize(cx, 1200., 480.);
    wheel_page(cx, px(9000.));
    tap(cx, "usage-health");
    press(cx, "escape");
    assert!(bounds(cx, "usage-ranking").bottom() > px(480.));
    press(cx, "tab tab tab tab tab tab");
    assert_eq!(focused(cx), "item-0000 1,000 calls");
    assert!(bounds(cx, "usage-ranking").bottom() <= px(481.));
}
