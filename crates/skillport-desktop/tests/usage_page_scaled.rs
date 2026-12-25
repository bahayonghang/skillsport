//! The usage page at 150 % text in both languages. Text size and language
//! belong to the whole process, so this is a test program of its own with one
//! test in it.
#[path = "usage_page/fixture.rs"]
#[allow(dead_code)]
mod fixture;
mod support;
use fixture::*;
use gpui::{px, Bounds, Pixels, TestAppContext, VisualTestContext};
use skillport_core::services::usage::aggregate::{RecentSkillCall, SkillProjectCount};
use skillport_desktop::{
    i18n::{set_language, Language},
    theme::{
        self,
        typography::{FontPreference, FontScale},
    },
};
use support::ui::bounds;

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

#[gpui::test]
fn the_column_has_room_for_large_text(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, &Usage::new(data()));
    wait(cx, "usage-recent-0");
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
        for (width, height) in [(1200., 1400.), (1200., 480.), (2048., 1400.)] {
            resize(cx, width, height);
            let at = format!("in {language:?} in a {width} x {height} window");
            stacked(
                cx,
                "usage-heatmap",
                &["usage-chart", "usage-readout-2026-03-19-111"],
                &at,
            );
            stacked(
                cx,
                "usage-recent",
                &["usage-recent-0", "usage-recent-1"],
                &at,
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
            tap(cx, "usage-rank-0");
            wait(cx, "usage-detail-ready");
            let blocks = [
                "usage-close",
                "usage-detail-skill",
                "usage-detail-calls",
                "usage-detail-first",
                "usage-detail-last",
                "usage-detail-estimate",
                "usage-detail-note",
                "usage-detail-chart",
                "usage-projects",
            ];
            let fits = if height > 480. {
                &blocks[..]
            } else {
                &blocks[..3]
            };
            stacked(cx, "usage-detail", fits, &at);
            tap(cx, "usage-close");
        }
    }
    set_language(Language::En);
    cx.update(|_, cx| theme::set_font_preference(FontPreference::default(), cx));
}
