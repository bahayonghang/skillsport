//! Settings page geometry. Sources: `DESIGN.md` "Layout" (232 px category
//! rail, 980 px detail column, 64 px setting cards) and
//! `desktop-shell-settings.md` §2–3 (16 / 12 px card padding, 18 px leading
//! icon, 56 px child indent, 48 px child rows, 52 px narrow rail). The gaps
//! and control widths are this ticket's choice on the 4 px grid.

use gpui::{px, Pixels};

/// Category rail width.
pub const NAV_W: Pixels = px(232.);
/// Narrow-pane icon strip (`desktop-shell-settings.md`: 52–56 px).
pub const NAV_RAIL_W: Pixels = px(52.);
/// Below this page width the rail collapses to the icon strip.
pub const NARROW_PAGE: Pixels = px(760.);
/// Detail column max width.
pub const DETAIL_MAX_W: Pixels = px(980.);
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
