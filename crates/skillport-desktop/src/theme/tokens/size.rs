//! Fixed geometry named in `DESIGN.md` ("App Shell", "Sidebar", "Skill List &
//! Cards") and spec D10.

use gpui::{px, Pixels};

pub const TITLE_BAR: Pixels = px(40.);
/// Native caption buttons (min / max / close).
pub const CAPTION_W: Pixels = px(46.);
pub const CAPTION_H: Pixels = px(32.);
/// Glyph size inside a caption button.
pub const CAPTION_ICON: Pixels = px(14.);
pub const PAGE_HEADER: Pixels = px(56.);
pub const COMMAND_BAR: Pixels = px(44.);
pub const LIST_ROW: Pixels = px(40.);
pub const NAV_ROW: Pixels = px(32.);
/// Smallest menu flyout width.
pub const MENU_MIN_W: Pixels = px(160.);
pub const MENU_DESCRIPTION_W: Pixels = px(256.);
pub const WINDOW_W: Pixels = px(1200.);
pub const WINDOW_H: Pixels = px(800.);
/// Below this width the sidebar collapses (spec D10).
pub const WINDOW_MIN_W: Pixels = px(760.);
pub const WINDOW_MIN_H: Pixels = px(480.);

// `ui/` component geometry. `DESIGN.md` names the 16 px checkbox, the
// 20 px badge, the 2 px focus ring and the 3 px selection bar; the rest
// are the WinUI 3 control metrics (standard control 32 px, ToggleSwitch
// 40 x 20 with a 12 px knob, ProgressBar track, ContentDialog width).
/// Button, input, select and segmented height.
pub const CONTROL_H: Pixels = px(32.);
/// Inline icon in controls and rows (`DESIGN.md` sidebar icons are 18).
pub const ICON: Pixels = px(16.);
/// Sidebar / navigation glyphs.
pub const NAV_ICON: Pixels = px(18.);
/// Checkbox and radio box (`DESIGN.md` "List 行").
pub const CHECK: Pixels = px(16.);
/// Glyph inside a checked checkbox.
pub const CHECK_GLYPH: Pixels = px(12.);
/// Dot inside a selected radio.
pub const RADIO_DOT: Pixels = px(6.);
pub const SWITCH_W: Pixels = px(40.);
pub const SWITCH_H: Pixels = px(20.);
pub const SWITCH_KNOB: Pixels = px(12.);
/// Status badge height (`DESIGN.md` "状态与徽章").
pub const BADGE_H: Pixels = px(20.);
/// Keyboard focus ring width (`DESIGN.md` "Sidebar" 状态).
pub const FOCUS_RING: Pixels = px(2.);
/// Accent bar of the selected navigation row / tab.
pub const SELECTION_BAR: Pixels = px(3.);
pub const SPINNER: Pixels = px(16.);
pub const PROGRESS_H: Pixels = px(4.);
/// Prominent 6 px progress bar track used inside Update Center execution hero cards.
pub const PROGRESS_HERO_H: Pixels = px(6.);
/// Dialog body width (WinUI ContentDialog sits between 320 and 548).
pub const DIALOG_W: Pixels = px(440.);
pub const IMPORT_DIALOG_W: Pixels = px(600.);
pub const IMPORT_WORKSPACE_H: Pixels = px(720.);
/// Leave room for the snapshot, virtual lists and actions on short windows.
pub const IMPORT_WORKSPACE_MIN_H: Pixels = px(408.);
/// Smallest clamped centered dialog width on narrow viewports.
pub const DIALOG_MIN_W: Pixels = px(320.);
/// Smallest clamped centered dialog height on very short viewports.
pub const DIALOG_MIN_H: Pixels = px(180.);
/// Viewport safety margin around centered dialogs (16 px per side).
pub const DIALOG_VIEWPORT_MARGIN: Pixels = px(32.);
/// Standard header bar height for closable centered dialogs.
pub const DIALOG_HEADER_H: Pixels = px(52.);
/// Wide centered modal width for Update Center (1.x `sm:max-w-5xl`, clamped to viewport).
pub const UPDATE_DIALOG_W: Pixels = px(1024.);
/// Update Center height for forms, write progress, summaries and short opening lists (clamped to viewport).
pub const UPDATE_DIALOG_COMPACT_H: Pixels = px(480.);
/// Update Center height for checks, rechecks and opening lists with four or more rows.
pub const UPDATE_DIALOG_MAX_H: Pixels = px(760.);
/// Max width of the centered confirmation card inside `Pane::Clear`.
pub const UPDATE_CLEAR_CARD_MAX_W: Pixels = px(520.);
/// Minimum width of each metric cell inside Update Center segmented strips.
pub const UPDATE_METRIC_CELL_MIN_W: Pixels = px(108.);
/// Compact icon size inside Update Center activity feed rows.
pub const UPDATE_ACTIVITY_ICON: Pixels = px(12.);
/// Fixed bottom action bar height for Update Center (16 px padding around 32 px controls).
pub const UPDATE_ACTION_BAR_H: Pixels = px(64.);
/// Fixed row height for Update Center inventory rows (4px grid; skill line + metadata line).
pub const UPDATE_INVENTORY_ROW_H: Pixels = px(72.);
/// Height the Update Center list region keeps on short windows: one inventory row, the
/// surface outline and the gap below it.
pub const UPDATE_LIST_MIN_H: Pixels = px(82.);
/// Fixed row height for Update Center auxiliary lists (reset preview and expanded failure details).
pub const UPDATE_AUX_ROW_H: Pixels = px(56.);
/// Fixed row height for the repositories of a running Update Center check.
pub const UPDATE_PROGRESS_ROW_H: Pixels = px(40.);
/// Minimum bottom scroll clearance applied to `CardList` while the Central
/// floating bulk dock is visible (`DESIGN.md` `size.bulk-dock-clearance`, 4px grid).
pub const BULK_DOCK_CLEARANCE: Pixels = px(96.);

/// Bottom scroll clearance needed for a `CardList` to clear a bottom-anchored
/// floating dock of `dock_height` (16 px bottom inset + 16 px breathing gap,
/// floored at [`BULK_DOCK_CLEARANCE`]).
pub fn bulk_dock_clearance(dock_height: Pixels) -> Pixels {
    let min = f32::from(BULK_DOCK_CLEARANCE);
    let inset = f32::from(super::spacing::LG) * 2.0;
    px((f32::from(dock_height).ceil() + inset).max(min))
}
/// Minimum width floor for a truncatable metadata segment inside an Update Center inventory row.
pub const UPDATE_CHIP_MIN_W: Pixels = px(96.);
/// Minimum width for Update Center toolbar selects so controls stay aligned at wide
/// viewports and the last-refreshed label wraps cleanly below them at 760x480.
pub const UPDATE_TOOLBAR_SELECT_MIN_W: Pixels = px(232.);
/// Width the Update Center selection note keeps before the footer button group wraps.
pub const UPDATE_SELECTION_NOTE_MIN_W: Pixels = px(96.);
/// Crisp 1 px hairline thickness (top specular rim, tree guide).
pub const HAIRLINE: Pixels = px(1.);
/// Recessed Central Facet secondary sidebar width (`212..=220 px`).
pub const FACET_PANEL_W: Pixels = px(216.);
/// Repository tree child indent inside the Facet sidebar (4px grid).
pub const TREE_INDENT: Pixels = px(16.);
/// Maximum width of the standalone startup error panel.
pub const STARTUP_MAX_W: Pixels = px(640.);
/// Standalone `Route::Skill` reading width cap and non-central preview dialog width.
pub const DETAIL_W: Pixels = px(980.);
/// Centered Skill Detail modal logical width cap (4px grid, clamped to viewport).
pub const DETAIL_DIALOG_W: Pixels = px(1320.);
/// Centered Skill Detail modal logical height cap (4px grid, clamped to viewport).
pub const DETAIL_DIALOG_H: Pixels = px(860.);
/// Right inspector column width inside Skill Detail modals (4px grid).
pub const DETAIL_ASIDE: Pixels = px(336.);
pub const DETAIL_SPLIT: Pixels = px(800.);
pub const DASHBOARD_SPLIT: Pixels = px(824.);
pub const ACTIVITY_PLOT_H: Pixels = px(128.);
pub const TOAST_W: Pixels = px(360.);
pub const RULE_LIST_MIN_W: Pixels = px(160.);
pub const RULE_DETAIL_W: Pixels = px(360.);
pub const TOOLTIP_MAX_W: Pixels = px(320.);
/// Reading width of an empty-state message.
pub const EMPTY_MAX_W: Pixels = px(420.);
/// Smallest select trigger width.
pub const SELECT_MIN_W: Pixels = px(160.);
/// Debug `--gallery`: one state column / the row label column.
pub const GALLERY_CELL: Pixels = px(128.);
/// Debug `--gallery`: height of the virtual-list sample.
pub const GALLERY_LIST_H: Pixels = px(240.);

// App shell (`DESIGN.md` "App Shell", "Sidebar"; spec D10).
/// Default sidebar width.
pub const SIDEBAR_W: Pixels = px(232.);
/// Below this window width an unpinned facet panel starts closed.
pub const FACETS_BREAKPOINT: Pixels = px(1400.);
/// Drag / keyboard resize range (also `policy::SIDEBAR_WIDTH_*`).
pub const SIDEBAR_MIN_W: Pixels = px(200.);
pub const SIDEBAR_MAX_W: Pixels = px(320.);
/// Collapsed icon rail.
pub const SIDEBAR_RAIL_W: Pixels = px(52.);
/// The sidebar collapses to the rail below this window width.
pub const SIDEBAR_NARROW_WINDOW: Pixels = px(760.);
/// Resize hit strip on the sidebar's right edge.
pub const SIDEBAR_RESIZE_HIT: Pixels = px(8.);
/// Line shown in the hit strip on hover / focus.
pub const SIDEBAR_RESIZE_LINE: Pixels = px(2.);
/// One arrow-key resize step.
pub const SIDEBAR_RESIZE_STEP: Pixels = px(8.);
/// Selection bar inset from the row's top and bottom edges.
pub const SELECTION_BAR_INSET: Pixels = px(8.);
/// Monogram tile for platforms and projects (same box as `NAV_ICON`).
pub const MONOGRAM: Pixels = px(18.);
/// Connection status dot in the target switcher.
pub const STATUS_DOT: Pixels = px(6.);
/// Widest target switcher trigger; longer labels truncate.
pub const TARGET_SWITCHER_MAX_W: Pixels = px(220.);
/// Smallest drag area left between the title-bar controls.
pub const TITLE_DRAG_MIN_W: Pixels = px(48.);
/// Height of the drag strip under the caption buttons.
pub const CAPTION_STRIP: Pixels = px(8.);
/// Command bar: the overflow ("more") button and an icon-only command.
pub const COMMAND_ICON_W: Pixels = px(32.);
/// Command bar: width the leading element (search, filters) keeps before
/// the commands start to degrade.
pub const COMMAND_LEADING_MIN: Pixels = px(200.);

// `StatTile` and `PlatformIcon` geometry (2.1 UI polish).
/// Smallest width of a `StatTile` inside a wrap / grid work queue.
pub const STAT_TILE_MIN_W: Pixels = px(152.);
/// Fixed width of the `StatTile` loading value skeleton.
pub const STAT_TILE_SKELETON_W: Pixels = px(56.);
/// Fixed height of the `StatTile` loading value skeleton (`Display` 24 * 1.25).
pub const STAT_TILE_SKELETON_H: Pixels = px(30.);
/// Plain `PlatformIcon` sizes.
pub const PLATFORM_ICON_SM: Pixels = px(14.);
pub const PLATFORM_ICON_MD: Pixels = px(16.);
pub const PLATFORM_ICON_LG: Pixels = px(20.);
/// Circular `PlatformIcon` container sizes.
pub const PLATFORM_CIRCLE_SM: Pixels = px(22.);
pub const PLATFORM_CIRCLE_MD: Pixels = px(26.);
pub const PLATFORM_CIRCLE_LG: Pixels = px(32.);
