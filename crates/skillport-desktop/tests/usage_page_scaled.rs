//! The activity, the recent calls and the detail at 150 % text in both
//! languages, in the column and in the list's place. Text size and language
//! belong to the whole process, so this is a test program of its own with one
//! test in it.
#[path = "usage_page/faces.rs"]
#[allow(dead_code)]
mod faces;
#[path = "usage_page/fixture.rs"]
#[allow(dead_code)]
mod fixture;
mod support;
use fixture::*;
use gpui::{px, Bounds, Pixels, TestAppContext, TestDispatcher, VisualTestContext};
use skillport_core::services::usage::aggregate::{RecentSkillCall, SkillProjectCount};
use skillport_desktop::{
    i18n::{set_language, Language},
    theme::{
        self,
        typography::{FontPreference, FontScale},
    },
};
use std::sync::Arc;
use support::ui::{bounds, press};

fn data() -> Data {
    let mut data = Data::skills(30);
    data.recent = (0..20)
        .map(|i| RecentSkillCall {
            source: "GitHub Copilot".into(),
            project: format!("/root/{}", short_and_long()[i % 2]),
            resolved_skill_id: Some(i.to_string()),
            ..call(&short_and_long()[i % 2], 1_770_000_000_000 - i as i64)
        })
        .collect();
    data.projects = (0..4)
        .map(|i| SkillProjectCount {
            project: format!("/root/{}", short_and_long()[i % 2]),
            count: 1234,
            sessions: 123,
            last_used_ms: 1,
        })
        .collect();
    data.skills[0].static_token_estimate = Some(123_456);
    data.skills[0].static_byte_count = Some(493_824);
    data
}

/// `blocks` are one below the other inside the card `card`.
#[track_caller]
fn stacked(cx: &mut VisualTestContext, card: &'static str, blocks: &[&'static str], at: &str) {
    let room: Bounds<Pixels> = bounds(cx, card).inset(px(16.));
    let mut above = room.top();
    for id in blocks {
        let block = bounds(cx, id);
        assert!(
            block.top() >= above - px(1.) && block.bottom() <= room.bottom(),
            "{id} {at}: {block:?} below {above} in {room:?}"
        );
        assert!(
            block.left() >= room.left() && block.right() <= room.right(),
            "{id} {at}: {block:?} in {room:?}"
        );
        above = block.bottom();
    }
}

/// Clicks `id`, which a short window may have to scroll to first.
#[track_caller]
fn reach(cx: &mut VisualTestContext, id: &'static str) {
    let page = bounds(cx, "usage-scroll");
    let below = bounds(cx, id).bottom() - page.bottom();
    wheel_page(cx, -below.max(px(0.)));
    tap(cx, id);
}

#[test]
fn the_column_and_its_tab_have_room_for_large_text() {
    let test = &mut TestAppContext::build_with_text_system(
        TestDispatcher::new(0),
        None,
        Arc::new(faces::Faces),
    );
    let (_, cx) = open(test, &Usage::new(data()));
    wait(cx, "usage-rank-0");
    cx.update(|_, cx| {
        let scale = FontScale::from_percent(150).unwrap();
        let large = FontPreference {
            scale,
            ..Default::default()
        };
        theme::set_font_preference(large, cx)
    });
    for language in [Language::En, Language::Zh] {
        set_language(language);
        for sidebar in ["open", "collapsed"] {
            for (width, height) in [
                (760., 1400.),
                (760., 480.),
                (1100., 1400.),
                (1200., 1400.),
                (1200., 480.),
                (1440., 1400.),
                (2048., 1400.),
            ] {
                resize(cx, width, height);
                let at =
                    format!("in {language:?} in a {width} x {height} window, sidebar {sidebar}");
                fits(cx, height, &at);
            }
            press(cx, "ctrl-b");
        }
    }
    test.run_until_parked();
    test.quit();
}

#[track_caller]
fn fits(cx: &mut VisualTestContext, height: f32, at: &str) {
    wheel_page(cx, px(2000.));
    if has(cx, "usage-tabs-2") {
        reach(cx, "usage-tabs-2");
    }
    let page = bounds(cx, "usage-scroll");
    let aside = bounds(cx, "usage-aside");
    assert!(
        aside.left() >= page.left() + px(24.) && aside.right() <= page.right() - px(24.),
        "{at}: {aside:?} in {page:?}"
    );
    stacked(
        cx,
        "usage-heatmap",
        &["usage-chart", "usage-readout-2026-03-19-111"],
        at,
    );
    stacked(
        cx,
        "usage-recent",
        &["usage-recent-0", "usage-recent-1"],
        at,
    );
    for i in 0..2 {
        let row = bounds(cx, tag(format!("usage-recent-{i}")));
        let time = bounds(cx, tag(format!("recent-time-{i}")));
        let source = bounds(cx, tag(format!("recent-source-{i}")));
        assert!(source.right() <= time.left(), "{at}: {source:?}, {time:?}");
        assert!(
            time.right() <= row.right() && time.bottom() <= row.bottom(),
            "{at}: {time:?} in {row:?}"
        );
    }
    let [heatmap, recent] = ["usage-heatmap", "usage-recent"].map(|id| bounds(cx, id));
    assert!(
        heatmap.right() <= recent.left() || heatmap.bottom() <= recent.top(),
        "{at}: {heatmap:?} covers {recent:?}"
    );

    wheel_page(cx, px(2000.));
    if has(cx, "usage-tabs-2") {
        reach(cx, "usage-tabs-0");
    }
    reach(cx, "usage-rank-0");
    wait(cx, "usage-detail-ready");
    let figures = [
        "usage-close",
        "usage-detail-skill",
        "usage-detail-calls",
        "usage-detail-first",
        "usage-detail-last",
        "usage-detail-estimate",
        "usage-detail-note",
        "usage-detail-chart",
    ];
    let [chart, projects] = ["usage-detail-chart", "usage-projects"].map(|id| bounds(cx, id));
    // Below the chart, or next to the figures where there is room for both.
    let below = projects.top() >= chart.bottom();
    assert!(
        below || projects.left() >= chart.right(),
        "{at}: {projects:?} covers {chart:?}"
    );
    if height > 480. {
        stacked(cx, "usage-detail", &figures, at);
        stacked(cx, "usage-detail", &["usage-close", "usage-projects"], at);
    } else {
        stacked(cx, "usage-detail", &figures[..3], at);
    }
    reach(cx, "usage-close");
}
