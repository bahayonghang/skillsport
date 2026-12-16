//! Setting-card geometry rules (`desktop-shell-settings.md` §3), in logical
//! pixels as plain numbers so they test without GPUI.

/// Below this label width the trailing control moves under the label.
pub const LABEL_MIN_W: f32 = 120.;
/// Gap between the label stack and the trailing control.
pub const CONTROL_GAP: f32 = 16.;

/// Whether a card's trailing control must wrap onto its own row: the label
/// stack would get less than [`LABEL_MIN_W`] next to it. `inner_width` is the
/// card width minus its padding; `leading` the icon plus its gap.
pub fn control_wraps(inner_width: f32, leading: f32, control_width: f32) -> bool {
    inner_width - leading - control_width - CONTROL_GAP < LABEL_MIN_W
}

/// The scroll offset (`ScrollHandle` convention: 0 at the top, negative as
/// the page scrolls down) that centres a row in the viewport, clamped to the
/// scrollable range. `row_top` is the row's on-screen top at `offset`.
pub fn centered_offset(
    viewport_top: f32,
    viewport_height: f32,
    row_top: f32,
    row_height: f32,
    offset: f32,
    max_offset: f32,
) -> f32 {
    let content_top = row_top - viewport_top - offset;
    let target = -(content_top - (viewport_height - row_height) / 2.);
    target.clamp(-max_offset.max(0.), 0.)
}
