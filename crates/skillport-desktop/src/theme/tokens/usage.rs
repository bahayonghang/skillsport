//! Skill usage page geometry.

use gpui::{px, Pixels};

/// Content width (`window_width - sidebar_width`) at or above which the
/// activity and the recent calls sit beside the list instead of below it.
pub const SPLIT_MIN_W: Pixels = px(824.);
/// The part of the width inside the page padding that goes to that column,
/// and the limits of what it gets.
pub const ASIDE_SHARE: f32 = 0.28;
pub const ASIDE_MIN_W: Pixels = px(360.);
pub const ASIDE_MAX_W: Pixels = px(520.);
/// The weekday names beside the heatmap.
pub const HEAT_AXIS_W: Pixels = px(40.);
/// Rows a list keeps in a window too short for them; the page scrolls instead.
pub const LIST_MIN_ROWS: f32 = 5.;
/// The same for the recent calls below the heatmap.
pub const RECENT_MIN_ROWS: f32 = 2.;

/// How wide the column beside the list is in a page of width `page` inside its
/// padding. Whole pixels, so that the heatmap in it is drawn sharp.
pub fn aside_w(page: Pixels) -> Pixels {
    (page * ASIDE_SHARE).clamp(ASIDE_MIN_W, ASIDE_MAX_W).round()
}
