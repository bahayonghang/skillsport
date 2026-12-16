//! Setting-card geometry and adaptive wide-layout rules (`desktop-shell-settings.md`
//! §3, `#133`), in logical pixels as plain numbers so they test without GPUI.

use crate::theme::tokens::settings as tokens;

/// Below this label width the trailing control moves under the label.
pub const LABEL_MIN_W: f32 = 120.;
/// Gap between the label stack and the trailing control.
pub const CONTROL_GAP: f32 = 16.;
/// At or below this settings page width the category rail collapses to 52 px.
pub const NARROW_PAGE_W: f32 = tokens::NARROW_PAGE_PX;
/// Expanded category rail width.
pub const NAV_W: f32 = tokens::NAV_W_PX;
/// Collapsed narrow icon rail width.
pub const NAV_RAIL_W: f32 = tokens::NAV_RAIL_W_PX;
/// Maximum centered detail column width on wide viewports.
pub const DETAIL_MAX_W: f32 = tokens::DETAIL_MAX_W_PX;
/// Detail width at or above which 2-column / side-by-side layouts activate.
pub const WIDE_DETAIL_W: f32 = tokens::WIDE_DETAIL_PX;
/// Detail width at or above which platform switches move from 1 to 2 columns.
pub const MEDIUM_SWITCH_DETAIL_W: f32 = tokens::NARROW_PAGE_PX;

/// Whether the settings page collapses its left category rail to an icon strip.
pub fn is_narrow_page(page_width: f32) -> bool {
    page_width <= NARROW_PAGE_W
}

/// Width of the left category rail for a settings page of `page_width`.
pub fn rail_width(page_width: f32) -> f32 {
    if is_narrow_page(page_width) {
        NAV_RAIL_W
    } else {
        NAV_W
    }
}

/// Effective centered detail column width (capped at [`DETAIL_MAX_W`]).
pub fn detail_width(page_width: f32) -> f32 {
    (page_width - rail_width(page_width)).clamp(0., DETAIL_MAX_W)
}

/// Whether `detail_w` is wide enough for 2-column cards and side-by-side panes.
pub fn is_wide_detail(detail_w: f32) -> bool {
    detail_w >= WIDE_DETAIL_W
}

/// Peer card columns for a detail column of width `detail_w`.
pub fn card_columns(detail_w: f32) -> usize {
    if is_wide_detail(detail_w) {
        2
    } else {
        1
    }
}

/// Platform visibility switch grid columns inside `SettingsPage`.
pub fn platform_switch_columns(detail_w: f32) -> usize {
    if is_wide_detail(detail_w) {
        3
    } else if detail_w >= MEDIUM_SWITCH_DETAIL_W {
        2
    } else {
        1
    }
}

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
