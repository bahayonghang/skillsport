//! Settings page geometry. Sources: `DESIGN.md` "Layout" (top 3-section tabs,
//! inline search, 64 px setting cards) and `desktop-shell-settings.md` §3
//! (16 / 12 px card padding, 18 px leading icon, 56 px child indent, 48 px
//! child rows). Header, tabs, and detail column share a centered 1120 px outer
//! frame (1072 px card inner width after 24 px × 2 page padding) inside a
//! full-width scroll viewport, with 2-column / side-by-side breakpoints at
//! 1080 px and mutually exclusive platform switch breakpoints (`<= 760` 1 col,
//! `761..1079` 2 cols, `>= 1080` 3 cols).

use gpui::{px, Pixels};

/// Plain logical-pixel breakpoints shared with `views::settings::layout`.
pub const SWITCH_MEDIUM_PX: f32 = 760.;
pub const DETAIL_MAX_W_PX: f32 = 1120.;
pub const WIDE_DETAIL_PX: f32 = 1080.;

/// Inline search box width bounds inside the Settings `PageHeader`.
pub const SEARCH_MIN_W: Pixels = px(260.);
pub const SEARCH_DEFAULT_W: Pixels = px(280.);
pub const SEARCH_MAX_W: Pixels = px(320.);
/// Minimum height of the top 3-section underline tabs bar (grows when wrapped).
pub const TABS_MIN_H: Pixels = px(44.);
/// Unified outer frame max width on wide viewports (including `24 px × 2` page padding).
pub const DETAIL_MAX_W: Pixels = px(DETAIL_MAX_W_PX);
/// Detail width at or above which balanced multi-column layouts activate.
pub const WIDE_DETAIL: Pixels = px(WIDE_DETAIL_PX);
/// Gap between grid columns and side-by-side panes in wide settings layouts.
pub const GRID_GAP: Pixels = px(12.);
/// Width of the side-by-side live typography specimen pane on wide viewports.
pub const PREVIEW_PANE_W: Pixels = px(320.);
/// Setting card / expander header minimum height.
pub const CARD_MIN_H: Pixels = px(64.);
/// Card horizontal padding.
pub const CARD_PAD_X: Pixels = px(16.);
/// Card vertical padding.
pub const CARD_PAD_Y: Pixels = px(12.);
/// Leading icon.
pub const CARD_ICON: Pixels = px(18.);
/// Gap after the leading icon.
pub const CARD_ICON_GAP: Pixels = px(16.);
/// Expander child row indent (aligns under the header's label column).
pub const CHILD_INDENT: Pixels = px(56.);
/// Expander child row minimum height.
pub const CHILD_MIN_H: Pixels = px(48.);
/// Gap between cards.
pub const CARD_GAP: Pixels = px(4.);
/// Gap between groups of cards (a page heading and its cards).
pub const GROUP_GAP: Pixels = px(24.);
/// Width the page reserves for a select-style trailing control.
pub const CONTROL_SELECT_W: Pixels = px(200.);
/// Width the page reserves for a three-part segmented control.
pub const CONTROL_SEGMENTED_W: Pixels = px(300.);
/// Width the page reserves for a text field plus its button.
pub const CONTROL_FIELD_W: Pixels = px(360.);
/// Width the page reserves for a switch or a single button.
pub const CONTROL_BUTTON_W: Pixels = px(140.);
/// Search results flyout max height.
pub const RESULTS_MAX_H: Pixels = px(320.);
/// Searchable font picker trigger width.
pub const FONT_PICKER_W: Pixels = px(260.);
/// Searchable font picker flyout width.
pub const FONT_PICKER_FLYOUT_W: Pixels = px(320.);
/// Searchable font picker virtualized list max height (8 rows of `size::NAV_ROW`).
pub const FONT_PICKER_LIST_MAX_H: Pixels = px(256.);
/// Width reserved for the font picker plus its one-click reset button.
pub const FONT_PICKER_CONTROL_W: Pixels = px(420.);
