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
/// Width of that column.
pub const ASIDE_W: Pixels = px(360.);
/// Rows a list keeps in a window too short for them; the page scrolls instead.
pub const LIST_MIN_ROWS: f32 = 5.;
