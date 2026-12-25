//! What the tables go without as their list gets narrower, and in which order.
//! In both of them a skill keeps its name and its buttons, and in the ranking
//! its calls.

use super::table::{aligned, Tags, RANKING};
use super::unused::TABLE as UNUSED;
use super::*;
use gpui::{px, Pixels, VisualTestContext};
use support::ui::bounds;

fn near(a: Pixels, b: Pixels) -> bool {
    (a - b).abs() <= px(1.)
}

/// A table, its tab and its [`STEPS`].
type Steps = (&'static Tags, &'static str, &'static [(f32, &'static str)]);

/// The width a list needs for all columns, and for those that are left after
/// each one that goes.
const STEPS: [Steps; 2] = [
    (
        &RANKING,
        "usage-tabs-0",
        &[
            (804., "sessions"),
            (740., "projects"),
            (676., "share"),
            (596., "status"),
            (496., "last-used"),
            (380., "place"),
            (336., ""),
        ],
    ),
    (
        &UNUSED,
        "usage-tabs-1",
        &[
            (669., "calls"),
            (585., "status"),
            (501., "source"),
            (404., "last-used"),
            (288., ""),
        ],
    ),
];

/// The buttons and the calls that every row shows whole, whatever goes.
fn stays(table: &Tags) -> &'static [&'static str] {
    match table.id {
        "usage-rank" => &["usage-open-1", "usage-rank-cell-1-calls"],
        _ => &["usage-unused-open-1", "usage-unlink-1"],
    }
}

/// Everything there is of row 1 is inside its list.
#[track_caller]
fn whole(cx: &mut VisualTestContext, table: &Tags, at: &str) {
    let list = bounds(cx, table.list);
    for part in stays(table) {
        let part_at = bounds(cx, part);
        assert!(
            part_at.left() >= list.left() && part_at.right() <= list.right() + px(1.),
            "{at}: {part} at {part_at:?} in {list:?}"
        );
    }
}

#[gpui::test]
fn the_columns_go_one_after_the_other_and_leave_the_names_200_px(cx: &mut TestAppContext) {
    let (h, cx) = open(cx, &Usage::new(Data::skills(3).with_unused(3)));
    wait(cx, "usage-rank-0");
    // As it starts, as wide as it gets, and collapsed.
    for sidebar in [232., 320., 52.] {
        if sidebar == 52. {
            press(cx, "ctrl-b");
        } else {
            h.settings.update(cx, |settings, cx| {
                settings.set_sidebar_width(sidebar as u16, cx)
            });
        }
        redraw(cx);
        assert_eq!(f32::from(bounds(cx, "sidebar").size.width), sidebar);
        for (table, tab, steps) in STEPS {
            tap(cx, tab);
            let mut left = table.columns.to_vec();
            for (width, goes) in steps {
                // Page padding, a line, and the padding of the card.
                let window = width + sidebar + 48. + 1. + 34.;
                // The application's window is no smaller.
                if window <= 760. {
                    continue;
                }
                let at = format!("{} in {width} px beside {sidebar}", table.id);
                for less in [0., 1.] {
                    resize(cx, window - less, 900.);
                    let list = bounds(cx, table.list);
                    assert!(
                        near(list.size.width, px(width - less)),
                        "{at}: {:?}",
                        list.size.width
                    );
                    if less > 0. {
                        left.retain(|column| column != goes);
                    }
                    assert_eq!(aligned(cx, table, &[1]), left, "{at}, {less} less");
                    whole(cx, table, &at);
                    let name = bounds(cx, tag(format!("{}-cell-1-skill", table.id)));
                    if less == 0. || !goes.is_empty() {
                        // 8 px on either side of its text.
                        assert!(name.size.width >= px(216.), "{at}: {name:?}");
                    }
                }
            }
            // The smallest window the application has.
            resize(cx, 760., 900.);
            let at = format!("{} in the smallest window beside {sidebar}", table.id);
            assert_eq!(aligned(cx, table, &[1]), left, "{at}");
            whole(cx, table, &at);
            let name = bounds(cx, tag(format!("{}-cell-1-skill", table.id)));
            assert!(name.size.width >= px(216.), "{at}: {name:?}");
        }
    }
}
