//! Skill usage page geometry.

use gpui::{px, Pixels};

/// Content width (`window_width - sidebar_width`) at or above which the
/// activity and the recent calls sit beside the list instead of below it.
pub const SPLIT_MIN_W: Pixels = px(824.);
/// Width of that column.
pub const ASIDE_W: Pixels = px(360.);
/// Rows a list keeps in a window too short for them; the page scrolls instead.
pub const LIST_MIN_ROWS: f32 = 5.;
