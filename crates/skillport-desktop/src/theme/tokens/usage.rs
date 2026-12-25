//! Skill usage page geometry.

use gpui::{px, Pixels};

// Columns of the tables: room for the text at 100 % text size, with the cell
// padding on top. Measured in Segoe UI and Microsoft YaHei UI, in both
// languages.

/// Position in the list, four digits.
pub const PLACE_W: Pixels = px(28.);
/// What a narrow list leaves of the name before it gives up a column.
pub const NAME_MIN_W: Pixels = px(200.);
/// Dot and state.
pub const STATUS_W: Pixels = px(84.);
/// Whether an unused skill was ever used.
pub const UNUSED_STATE_W: Pixels = px(68.);
/// The central library, or a platform by its name.
pub const SOURCE_W: Pixels = px(81.);
/// Projects, sessions.
pub const COUNT_W: Pixels = px(48.);
/// Date and minute.
pub const TIME_W: Pixels = px(100.);
/// Calls, seven digits, or their title with the arrow.
pub const CALLS_W: Pixels = px(68.);
/// Bar that compares the calls, and its track.
pub const SHARE_W: Pixels = px(64.);
pub const SHARE_H: Pixels = px(6.);
/// One call next to thousands is still a mark, not an empty track.
pub const SHARE_MIN_W: Pixels = px(2.);
/// Table header.
pub const HEAD_H: Pixels = px(32.);
/// Arrow of the column a table is sorted by.
pub const ARROW: Pixels = px(12.);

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
