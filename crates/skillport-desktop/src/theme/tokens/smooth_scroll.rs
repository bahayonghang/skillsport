//! Smooth-scroll container and overlay scrollbar geometry.

use gpui::{px, Pixels};

/// Pixels per discrete mouse wheel line (`ScrollDelta::Lines`).
pub const LINE_PX: Pixels = px(40.);
/// Vertical step per frame during `--perf-dashboard` scripted scroll.
pub const AUTOSCROLL_STEP: Pixels = px(120.);

/// Hit strip width reserved along the right edge for the vertical scrollbar.
pub const TRACK_WIDTH: Pixels = px(12.);
/// Resting scrollbar thumb width.
pub const THUMB_WIDTH: Pixels = px(4.);
/// Hovered or dragged scrollbar thumb width.
pub const THUMB_ACTIVE_WIDTH: Pixels = px(6.);
/// Inset from the viewport right, top, and bottom edges.
pub const THUMB_INSET: Pixels = px(3.);
/// Shortest vertical thumb rendered on tall documents.
pub const THUMB_MIN_LENGTH: Pixels = px(32.);
