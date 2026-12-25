//! Rows span their list at every window width: names of any length leave the
//! buttons at the end of the row, one below the other.

use super::*;
use gpui::{px, size, Pixels};
use support::ui::bounds;

/// Every list has a row with a short name and one with a very long name.
struct Uneven;

fn names() -> [String; 2] {
    ["a".into(), "a-name-that-does-not-fit-in-one-row-".repeat(8)]
}

impl Source for Uneven {
    fn call(&self, target: String, request: Request) -> CoreFuture<Reply> {
        let reply = match request {
            Request::Refresh(..) => {
                let mut page = snapshot(3);
                for (row, name) in page.overview.top_skills.iter_mut().skip(1).zip(names()) {
                    row.skill = name;
                }
                refreshed(target, page)
            }
            Request::Detail(skill, _) => Reply::Detail(SkillUsageDetail {
                skill,
                count: 2,
                sessions: 2,
                first_used_ms: 1,
                last_used_ms: 2,
                by_project: names()
                    .map(|name| SkillProjectCount {
                        project: format!("/root/{name}"),
                        count: 1,
                        sessions: 1,
                        last_used_ms: 1,
                    })
                    .into(),
                weekly: days(),
                match_status: UsageSkillMatchStatus::Unmatched,
                resolved_skill_id: None,
                static_token_estimate: None,
                static_byte_count: None,
            }),
            Request::Unused(_) => Reply::Unused(UnusedSkillsReport {
                central: names()
                    .map(|name| UnusedSkillEntry {
                        skill_id: Some(name.clone()),
                        name,
                        match_status: UsageSkillMatchStatus::Matched,
                        origin: UnusedSkillOrigin::Central,
                        agents: vec![],
                        installs: vec![],
                        installed_path: None,
                        call_count: 0,
                        last_used_ms: None,
                        static_token_estimate: None,
                        static_byte_count: None,
                        status: UnusedSkillStatus::NeverUsed,
                    })
                    .into(),
                platforms: vec![],
            }),
            request => unreachable!("{request:?}"),
        };
        Box::pin(async move { Ok(reply) })
    }
}

/// Each of `rows` starts and ends with `list`. The two buttons of a pair, one
/// after the short name and one after the long, share a column inside it, and
/// the last pair ends the rows.
#[track_caller]
fn lined_up(
    cx: &mut VisualTestContext,
    list: &'static str,
    rows: &[&'static str],
    buttons: &[[&'static str; 2]],
) {
    let area = bounds(cx, list);
    let window = cx.update(|window, _| window.viewport_size().width);
    let near = |a: Pixels, b: Pixels| (a - b).abs() <= px(1.);
    assert!(area.right() < window, "{list} leaves the {window} window");
    for row in rows {
        let line = bounds(cx, row);
        assert!(
            near(line.left(), area.left()) && near(line.right(), area.right()),
            "{row} does not span {list} in a {window} window: {line:?} in {area:?}"
        );
    }
    let mut end = None;
    for [short, long] in buttons {
        let (first, second) = (bounds(cx, short), bounds(cx, long));
        assert_eq!(first.left(), second.left(), "{short}, {long} at {window}");
        assert!(
            area.left() <= second.left() && second.right() <= area.right() + px(1.),
            "{long} is cut off in a {window} window: {second:?} in {area:?}"
        );
        end = Some(second.right());
    }
    assert!(
        end.is_none_or(|end| near(end, area.right())),
        "the buttons stop at {end:?}, {list} at {:?}",
        area.right()
    );
}

#[gpui::test]
fn rows_span_their_list_and_line_up_their_buttons_at_every_width(cx: &mut TestAppContext) {
    let (_, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Usage,
            usage: Some(Arc::new(Uneven)),
            ..Default::default()
        },
    );
    tap(cx, "usage-rank-1");
    wait(cx, "usage-detail-ready");
    for width in [760., 1100., 1440., 2048.] {
        // Tall enough to show every list without scrolling the page.
        cx.simulate_resize(size(px(width), px(2400.)));
        for _ in 0..3 {
            redraw(cx);
        }
        lined_up(
            cx,
            "usage-ranking",
            &[
                "usage-rank-line-0",
                "usage-rank-line-1",
                "usage-rank-line-2",
            ],
            &[["usage-open-1", "usage-open-2"]],
        );
        lined_up(
            cx,
            "usage-unused-list",
            &["usage-unused-0", "usage-unused-1"],
            &[
                ["usage-unused-open-0", "usage-unused-open-1"],
                ["usage-unlink-0", "usage-unlink-1"],
            ],
        );
        lined_up(
            cx,
            "usage-projects",
            &["usage-project-0", "usage-project-1"],
            &[],
        );
    }
}
