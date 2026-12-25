//! The unused skills as a table: which row says what, their order, and that a
//! button acts on the skill of its own row.

use super::table::{aligned, focused, headers, ranked, tooltip, Tags};
use super::*;
use gpui::{px, Modifiers, MouseButton, VisualTestContext};
use skillport_core::services::usage::aggregate::{UnusedAgentInstall, UnusedSkillEntry};
use support::{
    shell::Harness,
    ui::{bounds, click, modal_ids},
};

/// Called `calls` times, last `days` days ago.
fn called(calls: i64, days: i64, skill: UnusedSkillEntry) -> UnusedSkillEntry {
    UnusedSkillEntry {
        call_count: calls,
        last_used_ms: Some(days_ago(days)),
        ..skill
    }
}

/// Five skills in six rows, from the central library and two platforms. By age
/// the sources take turns.
fn mixed() -> Data {
    let mut data = Data::skills(3);
    data.central = vec![
        central_unused("alpha"),
        called(3, 200, central_unused("Beta")),
    ];
    data.platforms = vec![
        platform_unused("delta", &["codex"]),
        called(
            1200,
            300,
            platform_unused("gamma", &["codex", "claude-code"]),
        ),
        called(1, 100, platform_unused("Zeta", &["claude-code"])),
    ];
    data
}

const OLDEST_FIRST: [&str; 6] = [
    "1 alpha · Central library · Never used · 0 calls",
    "2 delta · codex · Never used · 0 calls",
    "3 gamma · claude-code · Stale · 1,200 calls",
    "4 gamma · codex · Stale · 1,200 calls",
    "5 Beta · Central library · Stale · 3 calls",
    "6 Zeta · claude-code · Stale · 1 calls",
];

#[gpui::test]
fn a_header_sorts_the_whole_list_across_its_sources(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, &Usage::new(mixed()));
    resize(cx, 2048., 900.);
    tap(cx, "usage-tabs-1");
    wait(cx, "usage-unused-5");
    assert!(!has(cx, "unused-sort-0"), "the sort buttons are gone");
    assert_eq!(ranked(cx), OLDEST_FIRST);
    let titles = ["Skill", "Source", "Last used"];
    assert_eq!(
        headers(cx, titles),
        ["Skill", "Source", "Last used, sorted ascending"]
    );
    // C: central library, l: claude-code, x: codex. Turned round, equal rows
    // keep their order.
    let expected: [(&str, [&str; 6], [&str; 3]); 7] = [
        (
            "usage-unused-head-last-used",
            [
                "Zeta l", "Beta C", "gamma l", "gamma x", "alpha C", "delta x",
            ],
            ["Skill", "Source", "Last used, sorted descending"],
        ),
        (
            "usage-unused-head-skill",
            [
                "alpha C", "Beta C", "delta x", "gamma l", "gamma x", "Zeta l",
            ],
            ["Skill, sorted ascending", "Source", "Last used"],
        ),
        (
            "usage-unused-head-skill",
            [
                "Zeta l", "gamma l", "gamma x", "delta x", "Beta C", "alpha C",
            ],
            ["Skill, sorted descending", "Source", "Last used"],
        ),
        (
            "usage-unused-head-source",
            [
                "alpha C", "Beta C", "gamma l", "Zeta l", "delta x", "gamma x",
            ],
            ["Skill", "Source, sorted ascending", "Last used"],
        ),
        (
            "usage-unused-head-source",
            [
                "delta x", "gamma x", "gamma l", "Zeta l", "alpha C", "Beta C",
            ],
            ["Skill", "Source, sorted descending", "Last used"],
        ),
        (
            "usage-unused-head-last-used",
            [
                "alpha C", "delta x", "gamma l", "gamma x", "Beta C", "Zeta l",
            ],
            ["Skill", "Source", "Last used, sorted ascending"],
        ),
        (
            "usage-unused-head-last-used",
            [
                "Zeta l", "Beta C", "gamma l", "gamma x", "alpha C", "delta x",
            ],
            ["Skill", "Source", "Last used, sorted descending"],
        ),
    ];
    for (header, rows, state) in expected {
        tap(cx, header);
        let shown = ranked(cx);
        assert_eq!(shown.len(), 6);
        for (place, (row, expected)) in shown.iter().zip(rows).enumerate() {
            let (name, source) = expected.split_once(' ').unwrap();
            let source = match source {
                "C" => "Central library",
                "l" => "claude-code",
                _ => "codex",
            };
            let start = format!("{} {name} · {source} · ", place + 1);
            assert!(row.starts_with(&start), "{header}: {shown:?}, not {rows:?}");
        }
        assert_eq!(headers(cx, titles), state);
    }
}

pub const TABLE: Tags = Tags {
    id: "usage-unused",
    list: "usage-unused-list",
    columns: &["skill", "source", "status", "calls", "last-used"],
};

/// A skill of the central library, linked to one platform.
fn linked(name: &str) -> UnusedSkillEntry {
    UnusedSkillEntry {
        agents: vec![UnusedAgentInstall {
            agent_id: "cursor".into(),
            link_type: "symlink".into(),
            installed_path: String::new(),
            has_pending_recovery: false,
        }],
        ..central_unused(name)
    }
}

#[gpui::test]
fn every_row_has_the_same_columns_whatever_it_is_missing(cx: &mut TestAppContext) {
    let [short, long] = short_and_long();
    let mut data = Data::skills(3);
    // Never used: no central skill, no installation, everything, and names that
    // fit in no column.
    data.central = vec![central_unused("b"), linked("c")];
    data.platforms = vec![
        platform_unused(&short, &["codex"]),
        called(
            1_234_567,
            400,
            platform_unused(&long, &["a-platform-the-user-named"]),
        ),
    ];
    let (h, cx) = open(cx, &Usage::new(data));
    tap(cx, "usage-tabs-1");
    wait(cx, "usage-unused-3");
    resize(cx, 2048., 900.);
    assert_eq!(aligned(cx, &TABLE, &[0, 1, 2, 3]), TABLE.columns);
    // One line each, the first right below the header.
    let row = bounds(cx, "usage-unused-0");
    assert_eq!(row.size.height, px(40.));
    let header = bounds(cx, "usage-unused-head-skill");
    assert!((row.top() - header.bottom()).abs() <= px(2.), "{header:?}");
    for (button, there) in [
        ("usage-unused-open-0", false),
        ("usage-unused-open-1", true),
        ("usage-unused-open-2", true),
        ("usage-unused-open-3", false),
    ] {
        assert_eq!(has(cx, button), there, "{button}");
    }
    let unlink = bounds(cx, "usage-unlink-0");
    for other in ["usage-unlink-1", "usage-unlink-2", "usage-unlink-3"] {
        assert_eq!(bounds(cx, other).left(), unlink.left(), "{other}");
    }
    // Neither the size nor the state of a match, which only calls can tell.
    let page = nodes(cx);
    assert!(page
        .iter()
        .any(|[role, name, _]| role == "ListItem" && name.starts_with("b · ")));
    for word in ["Unmapped", "Matched", "bytes", "Bytes"] {
        assert!(
            !page
                .iter()
                .any(|[role, name, _]| role == "ListItem" && name.contains(word)),
            "{word}"
        );
    }

    // Nothing to unlink: the button says so and does nothing.
    says(cx, "No linked platforms");
    tap(cx, "usage-unlink-1");
    assert!(modal_ids(cx).is_empty());
    // A click on the row itself does nothing either.
    for row in ["usage-unused-cell-0-skill", "usage-unused-cell-2-last-used"] {
        tap(cx, row);
        assert!(modal_ids(cx).is_empty());
        assert!(!has(cx, "usage-detail"));
        assert_eq!(cx.read(|cx| h.view.read(cx).route().clone()), Route::Usage);
    }
    tap(cx, "usage-unused-open-2");
    let route = cx.read(|cx| h.view.read(cx).route().clone());
    assert!(matches!(route, Route::Skill(key) if key.skill_id == "c"));
}

#[gpui::test]
fn a_row_tells_what_its_columns_cut_off_or_leave_out(cx: &mut TestAppContext) {
    let [_, long] = short_and_long();
    let mut data = Data::skills(3);
    data.central = vec![central_unused("alpha")];
    let platform = "a-platform-the-user-named";
    let mut old = called(1200, 400, platform_unused(&long, &[platform]));
    old.last_used_ms = Some(at("2025-03-04 05:06"));
    data.platforms = vec![old];
    let (h, cx) = open(cx, &Usage::new(data));
    tap(cx, "usage-tabs-1");
    wait(cx, "usage-unused-1");
    let source = format!("Source {platform}");
    let status = "Status Stale";
    let calls = "Total calls 1,200";
    let last = "Last used 2025-03-04 05:06";
    for (width, sidebar, columns, tip) in [
        (2048., 232, 5, source.clone()),
        (1440., 232, 5, source.clone()),
        (1300., 232, 4, format!("{source} · {calls}")),
        (1220., 232, 3, format!("{source} · {status} · {calls}")),
        // The list has the width of the column as well.
        (1200., 232, 5, source.clone()),
        (1100., 232, 5, source.clone()),
        (760., 232, 2, format!("{source} · {status} · {calls}")),
        // The widest sidebar in the smallest window.
        (
            760.,
            320,
            1,
            format!("{source} · {status} · {calls} · {last}"),
        ),
    ] {
        h.settings
            .update(cx, |settings, cx| settings.set_sidebar_width(sidebar, cx));
        resize(cx, width, 1300.);
        tooltip(cx, "usage-unused-1", &format!("{long}\n{tip}"));
        assert_eq!(aligned(cx, &TABLE, &[0, 1]).len(), columns, "{width}");
        let list = bounds(cx, "usage-unused-list");
        for button in ["usage-unused-open-0", "usage-unlink-0", "usage-unlink-1"] {
            let button = bounds(cx, button);
            assert!(button.right() <= list.right() + px(1.), "{width}");
        }
    }
    tooltip(
        cx,
        "usage-unused-0",
        "alpha\nSource Central library · Status Never used · Total calls 0 · Last used Never",
    );
}

fn at(local: &str) -> i64 {
    chrono::NaiveDateTime::parse_from_str(local, "%Y-%m-%d %H:%M")
        .unwrap()
        .and_local_timezone(chrono::Local)
        .unwrap()
        .timestamp_millis()
}

#[gpui::test]
fn the_days_and_the_state_choose_the_rows_and_the_tab_counts_skills(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, &Usage::new(mixed()));
    resize(cx, 2048., 900.);
    tap(cx, "usage-tabs-1");
    wait(cx, "usage-unused-5");
    // gamma is on two platforms.
    assert_eq!(tabs(cx)[1], "Unused 5");
    tap(cx, "usage-unused-head-source");
    tap(cx, "unused-state-2");
    assert_eq!(
        ranked(cx),
        [
            "1 Beta · Central library · Stale · 3 calls",
            "2 gamma · claude-code · Stale · 1,200 calls",
            "3 Zeta · claude-code · Stale · 1 calls",
            "4 gamma · codex · Stale · 1,200 calls",
        ]
    );
    says(cx, "3 / 5 unused");
    tap(cx, "unused-state-1");
    assert_eq!(
        ranked(cx),
        [
            "1 alpha · Central library · Never used · 0 calls",
            "2 delta · codex · Never used · 0 calls",
        ]
    );
    says(cx, "2 / 5 unused");
    assert_eq!(tabs(cx)[1], "Unused 5");
}

#[gpui::test]
fn the_note_of_a_filter_is_in_front_of_it_and_moves_no_row(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, &Usage::new(Data::skills(1200).with_unused(1200)));
    resize(cx, 1440., 900.);
    tap(cx, "usage-matches-1");
    says(cx, "1,199 / 1,200 skills");
    tap(cx, "usage-tabs-1");
    wait(cx, "usage-unused-0");
    let row = bounds(cx, "usage-unused-0");
    assert_eq!(cx.debug_bounds("usage-list-note"), None);
    tap(cx, "unused-state-1");
    says(cx, "1,200 / 1,200 unused");
    let note = bounds(cx, "usage-list-note");
    assert!(note.right() <= bounds(cx, "unused-threshold-0").left());
    assert!(note.bottom() <= bounds(cx, "usage-list").top());
    assert_eq!(bounds(cx, "usage-unused-0"), row);
}

/// Skills on one platform each, so that the options of the dialog tell them
/// apart as well as its title.
fn each_on_its_own() -> Data {
    let mut data = Data::skills(3);
    data.central = vec![linked("alpha"), called(3, 200, linked("Beta"))];
    data.platforms = vec![
        platform_unused("delta", &["codex"]),
        called(9, 300, platform_unused("gamma", &["kiro"])),
        called(1, 100, platform_unused("Zeta", &["claude-code"])),
    ];
    data
}

#[gpui::test]
fn unlink_is_for_the_row_it_is_in_after_every_sort(cx: &mut TestAppContext) {
    let usage = Usage::new(each_on_its_own());
    let (_, cx) = open(cx, &usage);
    resize(cx, 1440., 900.);
    tap(cx, "usage-tabs-1");
    wait(cx, "usage-unused-4");
    for (header, names) in [
        (None, ["alpha", "delta", "gamma", "Beta", "Zeta"]),
        (
            Some("usage-unused-head-skill"),
            ["alpha", "Beta", "delta", "gamma", "Zeta"],
        ),
        (
            Some("usage-unused-head-skill"),
            ["Zeta", "gamma", "delta", "Beta", "alpha"],
        ),
        (
            Some("usage-unused-head-source"),
            ["alpha", "Beta", "Zeta", "delta", "gamma"],
        ),
        (
            Some("usage-unused-head-source"),
            ["gamma", "delta", "Zeta", "alpha", "Beta"],
        ),
    ] {
        if let Some(header) = header {
            tap(cx, header);
        }
        for (i, name) in names.into_iter().enumerate() {
            assert!(ranked(cx)[i].starts_with(&format!("{} {name} · ", i + 1)));
            tap(cx, tag(format!("usage-unlink-{i}")));
            says(cx, &format!("Unlink “{name}”"));
            press(cx, "escape");
            assert!(modal_ids(cx).is_empty());
        }
    }
    let removed = || {
        let requests = usage.requests().into_iter();
        requests
            .filter_map(|request| match request {
                Request::Unlink(install) => Some([
                    install.skill,
                    install.agent,
                    install.row.unwrap_or_default(),
                ]),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(removed().is_empty(), "nothing goes without a confirmation");
    // The rows as sorted last; after each one the list is read again.
    for (row, left) in [
        ("usage-unlink-1", 5),
        ("usage-unlink-3", 5),
        ("usage-unlink-0", 5),
    ] {
        tap(cx, row);
        tap(cx, "usage-all");
        tap(cx, "usage-confirm-1");
        until(cx, "the list", |cx| {
            modal_ids(cx).is_empty() && has(cx, "usage-unused-4")
        });
        assert_eq!(ranked(cx).len(), left);
        assert_eq!(ranked(cx)[0], "1 gamma · kiro · Stale · 9 calls");
    }
    assert_eq!(
        removed(),
        [
            ["delta", "codex", "codex-delta"],
            ["alpha", "cursor", ""],
            ["gamma", "kiro", "kiro-gamma"],
        ]
    );
    let reads = |request: &Request| matches!(request, Request::Unused(_));
    let last = usage.requests().pop();
    assert!(last.as_ref().is_some_and(reads), "{last:?}");
}

#[gpui::test]
fn the_keyboard_sorts_by_the_header_and_goes_on_to_the_buttons(cx: &mut TestAppContext) {
    let mut data = each_on_its_own();
    data.central
        .extend((0..100).map(|i| called(1, 101 + i, linked(&format!("more-{i:02}")))));
    let (_, cx) = open(cx, &Usage::new(data));
    resize(cx, 1440., 900.);
    tap(cx, "usage-tabs-1");
    wait(cx, "usage-unused-4");
    let path = ["tab"; 8].map(|key| {
        press(cx, key);
        focused(cx)
    });
    assert_eq!(
        path,
        [
            "90d",
            "All",
            "Skill",
            "Source",
            "Last used, sorted ascending",
            "Open skill alpha",
            "Unlink alpha from agents",
            "Unlink delta from agents",
        ]
    );
    press(cx, "shift-tab shift-tab shift-tab enter");
    assert_eq!(focused(cx), "Last used, sorted descending");
    assert!(ranked(cx)[0].starts_with("1 Zeta · "));
    press(cx, "tab");
    assert_eq!(focused(cx), "Unlink Zeta from agents");
    // Rows out of sight come into it.
    for _ in 0..60 {
        press(cx, "tab");
    }
    let name = focused(cx);
    let skill = name
        .strip_prefix("Unlink ")
        .or(name.strip_prefix("Open skill "));
    let skill = skill.unwrap().trim_end_matches(" from agents");
    let row = ranked(cx)
        .into_iter()
        .find(|row| row.contains(&format!(" {skill} · ")))
        .unwrap();
    let place = row.split(' ').next().unwrap().parse::<usize>().unwrap();
    assert!(place > 25, "{row}");
    let list = bounds(cx, "usage-unused-list");
    let button = bounds(cx, tag(format!("usage-unlink-{}", place - 1)));
    assert!(
        button.top() >= list.top() && button.bottom() <= list.bottom(),
        "{button:?} in {list:?}"
    );
    // Another order starts at its first row.
    tap(cx, "usage-unused-head-skill");
    assert!(ranked(cx)[0].starts_with("1 alpha · "));
}

#[gpui::test]
fn the_keyboard_brings_the_list_of_a_short_window_into_sight(cx: &mut TestAppContext) {
    let mut data = Data::skills(3);
    data.central = (0..100).map(|i| linked(&format!("item-{i:02}"))).collect();
    let (_, cx) = open(cx, &Usage::new(data));
    resize(cx, 1200., 480.);
    tap(cx, "usage-tabs-1");
    wait(cx, "usage-unused-0");
    let start = bounds(cx, "usage-unused-list");
    assert!(start.bottom() > px(480.));

    // A press of the mouse moves nothing from under it.
    tap(cx, "usage-unlink-1");
    says(cx, "Unlink “item-01”");
    assert_eq!(bounds(cx, "usage-unused-list"), start);
    press(cx, "escape");
    assert_eq!(focused(cx), "Unlink item-01 from agents");
    assert!(bounds(cx, "usage-unused-list").bottom() <= px(481.));

    wheel_page(cx, px(9000.));
    tap(cx, "usage-unused-head-last-used");
    assert_eq!(bounds(cx, "usage-unused-list"), start);
    press(cx, "tab");
    assert_eq!(focused(cx), "Open skill item-00");
    assert!(bounds(cx, "usage-unused-list").bottom() <= px(481.));
}

/// `names`, each on one platform only and never called.
fn on_codex(names: &[&str]) -> Data {
    let mut data = Data::skills(3);
    data.central = vec![];
    data.platforms = names
        .iter()
        .map(|name| platform_unused(name, &["codex"]))
        .collect();
    data
}

/// A scan in the background puts another skill in front of the rows that are
/// there.
fn another_comes_first(h: &Harness, usage: &Usage, cx: &mut VisualTestContext) {
    usage.set("local", None, on_codex(&["alpha", "beta", "gamma"]));
    h.usage
        .update(cx, |model, cx| model.scan_completed("local", cx));
    wait(cx, "usage-unused-2");
}

#[gpui::test]
fn a_click_is_for_the_skill_that_was_there_when_the_button_went_down(cx: &mut TestAppContext) {
    let usage = Usage::new(on_codex(&["beta", "gamma"]));
    let (h, cx) = open(cx, &usage);
    resize(cx, 1440., 900.);
    tap(cx, "usage-tabs-1");
    wait(cx, "usage-unused-1");
    let at = bounds(cx, "usage-unlink-0").center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    another_comes_first(&h, &usage, cx);
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    redraw(cx);
    assert!(modal_ids(cx).is_empty(), "opened for alpha, not for beta");
    tap(cx, "usage-unlink-1");
    says(cx, "Unlink “beta”");
}

#[gpui::test]
fn the_focus_stays_with_the_skill_it_was_on(cx: &mut TestAppContext) {
    let usage = Usage::new(on_codex(&["beta", "gamma"]));
    let (h, cx) = open(cx, &usage);
    resize(cx, 1440., 900.);
    tap(cx, "usage-tabs-1");
    wait(cx, "usage-unused-1");
    tab_to(cx, "Unlink beta from agents");
    another_comes_first(&h, &usage, cx);
    assert_eq!(focused(cx), "Unlink beta from agents");
    press(cx, "enter");
    says(cx, "Unlink “beta”");

    press(cx, "escape");
    assert_eq!(focused(cx), "Unlink beta from agents");
}

#[gpui::test]
fn the_focus_stays_in_the_list_when_its_row_goes_away(cx: &mut TestAppContext) {
    let usage = Usage::new(on_codex(&["alpha", "beta", "gamma"]));
    let (h, cx) = open(cx, &usage);
    resize(cx, 1440., 900.);
    tap(cx, "usage-tabs-1");
    wait(cx, "usage-unused-2");
    // Its last installation is unlinked.
    tab_to(cx, "Unlink beta from agents");
    press(cx, "enter");
    tap(cx, "usage-all");
    usage.set("local", None, on_codex(&["alpha", "gamma"]));
    tap(cx, "usage-confirm-1");
    until(cx, "the new report", |cx| {
        tabs(cx)[1] == "Unused 2" && has(cx, "usage-unused-0")
    });
    press(cx, "tab");
    assert_eq!(focused(cx), "Unlink alpha from agents");
    // A scan in the background does not find it any more.
    usage.set("local", None, on_codex(&["gamma"]));
    h.usage
        .update(cx, |model, cx| model.scan_completed("local", cx));
    until(cx, "the new report", |cx| !has(cx, "usage-unused-1"));
    press(cx, "tab");
    assert_eq!(focused(cx), "Unlink gamma from agents");
}

#[gpui::test]
fn a_list_that_got_the_focus_has_a_ring_for_the_keyboard(cx: &mut TestAppContext) {
    let usage = Usage::new(on_codex(&["alpha", "beta", "gamma"]));
    let (h, cx) = open_wide(cx, &usage);
    let ring = "usage-unused-ring";
    for keyboard in [false, true] {
        // Its row is on the other tab, so the detail closes to the list.
        tap(cx, "usage-tabs-0");
        tap(cx, "usage-rank-0");
        wait(cx, "usage-detail-ready");
        tap(cx, "usage-tabs-1");
        wait(cx, "usage-unused-2");
        if keyboard {
            tab_to(cx, "Close usage detail");
            press(cx, "enter");
        } else {
            tap(cx, "usage-close");
        }
        assert!(!has(cx, "usage-detail"));
        assert_eq!(focused(cx), "Unused");
        assert_eq!(has(cx, ring), keyboard, "keyboard: {keyboard}");
    }
    assert_eq!(bounds(cx, ring), bounds(cx, "usage-unused-list"));
    // From there on the button in use has its own.
    press(cx, "tab");
    assert_eq!(focused(cx), "Unlink alpha from agents");
    assert!(!has(cx, ring));
    // Its row goes away under the keyboard.
    usage.set("local", None, on_codex(&["beta", "gamma"]));
    h.usage
        .update(cx, |model, cx| model.scan_completed("local", cx));
    until(cx, "the new report", |cx| !has(cx, "usage-unused-2"));
    assert_eq!(focused(cx), "Unused");
    assert!(has(cx, ring));
    let row = bounds(cx, "usage-unused-0").center();
    click(cx, row.x, row.y);
    assert!(!has(cx, ring), "the mouse is in use");
}

#[track_caller]
fn tab_to(cx: &mut VisualTestContext, name: &str) {
    for _ in 0..30 {
        press(cx, "tab");
        if focused(cx) == name {
            return;
        }
    }
    panic!("Tab does not reach {name:?}")
}
