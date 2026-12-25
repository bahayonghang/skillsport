//! The usage page in both languages at every text size: its tables, its tabs and
//! their filters. Text size and language belong to the whole process, so this
//! is a test program of its own with one test in it.
#[path = "usage_page/faces.rs"]
mod faces;
#[path = "usage_page/fixture.rs"]
#[allow(dead_code)]
mod fixture;
mod support;
use faces::{Faces, REGULAR};
use fixture::*;
use gpui::{px, Bounds, Pixels, TestAppContext, TestDispatcher, VisualTestContext};
use skillport_core::services::usage::UsageSkillMatchStatus as Match;
use skillport_desktop::{
    i18n::{set_language, Language},
    theme::{
        self,
        typography::{fonts, FontPreference, FontScale, TextRole},
    },
};
use std::sync::Arc;
use support::ui::press;

/// A thousand skills in either list, the first ones with the widest figures.
fn data() -> Data {
    let mut data = Data::skills(1000).with_unused(1000);
    for (row, status) in
        data.skills
            .iter_mut()
            .zip([Match::Matched, Match::Ambiguous, Match::Unmatched])
    {
        row.skill = short_and_long()[1].clone();
        row.count += 1_234_567;
        (row.projects, row.sessions) = (12_345, 12_345);
        row.last_used_ms = 1_766_000_000_000;
        row.match_status = status;
    }
    // The first in the list was never used. The other two were, long ago, and
    // are at its end.
    data.central[0].name = short_and_long()[1].clone();
    let unused = &mut data.central[1];
    unused.name = short_and_long()[1].clone();
    (unused.call_count, unused.last_used_ms) = (1_234_567, Some(days_ago(1000)));
    let platform = "a-platform-with-a-name-for-no-column";
    let mut other = platform_unused(&short_and_long()[1], &[platform]);
    (other.call_count, other.last_used_ms) = (1_234_567, Some(days_ago(900)));
    data.platforms = vec![other];
    data
}

/// What the parts of a table are tagged with, and its rows with the widest
/// text.
struct Tags {
    id: &'static str,
    line: &'static str,
    list: &'static str,
    first: &'static str,
    columns: &'static [&'static str],
    buttons: &'static [&'static str],
    top: &'static [usize],
    end: &'static [usize],
}

const RANKING: Tags = Tags {
    id: "usage-rank",
    line: "usage-rank-line",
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
    buttons: &["usage-open"],
    first: "usage-rank-0",
    top: &[0, 1, 2],
    // The widest place.
    end: &[998, 999],
};

const UNUSED: Tags = Tags {
    id: "usage-unused",
    line: "usage-unused",
    list: "usage-unused-list",
    columns: &["skill", "source", "status", "calls", "last-used"],
    buttons: &["usage-unused-open", "usage-unlink"],
    first: "usage-unused-0",
    top: &[0, 1],
    // The ones that were used, long ago.
    end: &[999, 1000],
};

/// The tabs with a table, and the filters of each.
const TABS: [(&str, &[&str]); 2] = [
    ("usage-tabs-0", &["usage-matches"]),
    ("usage-tabs-1", &["unused-threshold", "unused-state"]),
];

fn area(cx: &mut VisualTestContext, id: &str) -> Option<Bounds<Pixels>> {
    // `debug_bounds` takes only ids that live as long as the program.
    cx.debug_bounds(Box::leak(id.to_owned().into_boxed_str()))
}

#[track_caller]
fn inside(cx: &mut VisualTestContext, inner: &str, outer: &str, at: &str) {
    let [Some(content), Some(room)] = [inner, outer].map(|id| area(cx, id)) else {
        panic!("{at}: no {inner} or no {outer}")
    };
    assert!(
        content.left() >= room.left() - px(0.5)
            && content.right() <= room.right() + px(0.5)
            && content.top() >= room.top()
            && content.bottom() <= room.bottom(),
        "{at}: {inner} {content:?} is cut off by {outer} {room:?}"
    );
}

/// The columns `table` shows. Their titles and `rows` are all in sight and
/// next to each other.
#[track_caller]
fn whole(cx: &mut VisualTestContext, table: &Tags, rows: &[usize], at: &str) -> Vec<&'static str> {
    let Tags { id, line, .. } = table;
    let mut shown = table.columns.to_vec();
    shown.retain(|column| area(cx, &format!("{id}-head-{column}")).is_some());
    for row in rows {
        let line = format!("{line}-{row}");
        for column in &shown {
            let cell = format!("{id}-cell-{row}-{column}");
            inside(cx, &format!("{id}-content-{row}-{column}"), &cell, at);
            inside(cx, &cell, &line, at);
        }
        for button in table.buttons {
            let button = format!("{button}-{row}");
            if area(cx, &button).is_some() {
                inside(cx, &button, &line, at);
            }
        }
    }
    for column in shown.iter().filter(|column| **column != "share") {
        let header = format!("{id}-head-{column}");
        inside(cx, &format!("{header}-title"), &header, at);
    }
    let header = area(cx, &format!("{id}-head-skill")).unwrap();
    let mut above = header.bottom();
    for row in rows {
        let line = area(cx, &format!("{line}-{row}")).unwrap();
        assert!(line.top() >= above, "{at}: {line:?} is covered");
        above = line.bottom();
    }
    // It shrinks with small text and does not have to grow with large text.
    let text = header.size.width - px(16.);
    let least = px(200.) * f32::min(fonts().scale.factor(), 1.);
    assert!(text >= least, "{at}: {text} is left for the names");
    shown
}

/// The choices of the controls above a table, in the order of the page.
fn choices(cx: &mut VisualTestContext, ids: &[&str]) -> Vec<String> {
    let all = ids
        .iter()
        .flat_map(|id| (0..4).map(move |i| format!("{id}-{i}")));
    all.filter(|id| area(cx, id).is_some()).collect()
}

/// The page is no wider than the window has room for, and the tabs and filters
/// are inside it and do not cover each other or the list.
#[track_caller]
fn page_fits(cx: &mut VisualTestContext, list: &str, controls: &[&str], at: &str) {
    let page = area(cx, "usage-scroll").unwrap();
    let mut above = page.top();
    for block in ["usage-figures", "usage-sources", "usage-tabs", list] {
        let block_at = area(cx, block).unwrap();
        assert!(
            block_at.left() >= page.left() + px(23.5)
                && block_at.right() <= page.right() - px(23.5),
            "{at}: {block} is at {block_at:?} in {page:?}"
        );
        assert!(block_at.top() >= above, "{at}: {block} is covered");
        above = block_at.bottom();
    }
    let ids = choices(cx, controls);
    let bounds = ids
        .iter()
        .map(|id| area(cx, id).unwrap())
        .collect::<Vec<_>>();
    for (i, (id, choice)) in ids.iter().zip(&bounds).enumerate() {
        inside(cx, id, "usage-tabs", at);
        for (other, covered) in ids.iter().zip(&bounds).skip(i + 1) {
            assert!(
                !choice.intersects(covered),
                "{at}: {id} {choice:?} covers {other} {covered:?}"
            );
        }
    }
}

/// A platform the user named may be cut short, the ones that come with the
/// application are not, nor is the library.
#[track_caller]
fn sources_fit(cx: &mut VisualTestContext, at: &str) {
    let cell = area(cx, "usage-unused-cell-0-source").unwrap();
    let room = cell.size.width - px(16.);
    for source in [
        "Central library",
        "中央技能库",
        "kimi-code-cli",
        "antigravity",
    ] {
        let ems = source.chars().map(|c| REGULAR.em(c)).sum::<f32>();
        let text = TextRole::Meta.scaled_size() * ems;
        assert!(text <= room, "{at}: {source} is {text} wide, not {room}");
    }
}

#[test]
fn the_tables_have_room_for_their_text() {
    let cx =
        &mut TestAppContext::build_with_text_system(TestDispatcher::new(0), None, Arc::new(Faces));
    let (h, window) = open(cx, &Usage::new(data()));
    wait(window, "usage-rank-0");
    for percent in [80, 100, 150] {
        let text = FontPreference {
            scale: FontScale::from_percent(percent).unwrap(),
            ..Default::default()
        };
        window.update(|_, cx| theme::set_font_preference(text, cx));
        for language in [Language::En, Language::Zh] {
            set_language(language);
            let at = format!("{language:?} at {percent} %");
            for sidebar in ["open", "collapsed"] {
                for width in [760., 1100., 1200., 1440., 2048.] {
                    resize(window, width, 1000.);
                    let at = format!("{at} in a window {width} wide, sidebar {sidebar}");
                    for ((tab, filters), table) in TABS.iter().zip([&RANKING, &UNUSED]) {
                        tap(window, tab);
                        wait(window, table.first);
                        let shown = whole(window, table, table.top, &at);
                        let all = table.columns;
                        assert!(width < 2048. || shown == all, "{at}: only {shown:?}");
                        let controls = [&["usage-tabs"], *filters].concat();
                        page_fits(window, "usage-list", &controls, &at);
                    }
                }
                press(window, "ctrl-b");
            }
            sources_fit(window, &at);
            // The widest sidebar leaves the least room there is.
            let sidebar = |window: &mut VisualTestContext, width| {
                h.settings
                    .update(window, |settings, cx| settings.set_sidebar_width(width, cx));
            };
            sidebar(window, 320);
            resize(window, 760., 1000.);
            for (tab, filters) in TABS {
                tap(window, tab);
                let controls = [&["usage-tabs"][..], filters].concat();
                let at = format!("{at} beside the widest sidebar");
                page_fits(window, "usage-list", &controls, &at);
            }
            sidebar(window, 232);
            resize(window, 2048., 1000.);
            for ((tab, _), table) in TABS.iter().zip([&RANKING, &UNUSED]) {
                tap(window, tab);
                wheel(window, table.list, px(-100_000.));
                whole(window, table, table.end, &at);
                wheel(window, table.list, px(100_000.));
            }
        }
    }
    cx.run_until_parked();
    cx.quit();
}
