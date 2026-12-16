//! Dashboard layout geometry and responsive breakpoints (UI-05).

use gpui::{px, Pixels};

/// Content width (`window_width - sidebar_width`) at or above which the 6-tile
/// Work Queues grid lays out as 6 equal columns on a single row.
pub const QUEUE_SIX_COL_MIN_W: Pixels = px(960.);
/// Content width at or above which Work Queues uses 3 columns across 2 rows;
/// below this width it collapses to 2 columns across 3 rows.
pub const QUEUE_THREE_COL_MIN_W: Pixels = px(720.);
/// Content width at or above which Dashboard two-column rows render side by side.
pub const SPLIT_MIN_W: Pixels = px(824.);
/// Content width at or above which the Readiness score tile sits beside the
/// four quality factor rails rather than stacking vertically.
pub const READINESS_INLINE_MIN_W: Pixels = px(480.);

/// Asymmetric two-column flex ratio (`1.25 : 0.85`, `DESIGN.md` "Dashboard").
pub const PRIMARY_COL_GROW: f32 = 1.25;
pub const SECONDARY_COL_GROW: f32 = 0.85;

/// Fixed width of the inset emerald Readiness score `StatTile`.
pub const READINESS_SCORE_W: Pixels = px(164.);
/// Height of horizontal progress rails (Readiness factors, platform bars, tags).
pub const RAIL_H: Pixels = px(6.);
/// Width of the inline progress bar inside each Enabled platform row.
pub const PLATFORM_BAR_W: Pixels = px(72.);
/// Minimum width of right-aligned tabular count cells.
pub const COUNT_MIN_W: Pixels = px(28.);
/// Minimum width of right-aligned timestamp cells in Recent logs.
pub const TIME_MIN_W: Pixels = px(44.);
/// Minimum height of a zero-count day stub in the 14-day Activity bar chart.
pub const ACTIVITY_BAR_MIN_H: Pixels = px(3.);
