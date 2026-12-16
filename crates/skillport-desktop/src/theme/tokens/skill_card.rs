//! `SkillCard` geometry. Sources: `DESIGN.md` "Skill List & Cards" (40 px
//! rows, 112 px grid cards at least 260 px wide, 6 px install dots, 16 px
//! platform icons, at most 6 dots / 2 tags) and `desktop-shell-settings.md`
//! (3 px joined selection bar, 8 px outer inset). Column widths are this
//! ticket's choice so the columns line up across rows.

use gpui::{px, Pixels};

/// List row height (`size::LIST_ROW`).
pub const ROW_H: Pixels = px(40.);
/// Grid card height.
pub const GRID_H: Pixels = px(112.);
/// Smallest grid card width; columns auto-fill above it.
pub const GRID_MIN_W: Pixels = px(260.);
/// Gap between grid cards, both axes.
pub const GRID_GAP: Pixels = px(12.);
/// Grid card padding.
pub const GRID_PAD: Pixels = px(12.);
/// One install dot.
pub const DOT: Pixels = px(6.);
/// Gap between install dots.
pub const DOT_GAP: Pixels = px(4.);
/// Platform icon tile in the grid footer.
pub const PLATFORM_ICON: Pixels = px(16.);
/// Selection bar width.
pub const BAR_W: Pixels = px(3.);
/// Selection bar inset from the outer edge of the first / last / single row.
pub const BAR_INSET: Pixels = px(8.);
/// The 1 px row divider a joined bar covers, so contiguous bars touch.
pub const DIVIDER: Pixels = px(1.);
/// Tag column of a list row (two tags + "+N").
pub const TAGS_W: Pixels = px(176.);
/// Install-dot column of a list row (six dots or a count).
pub const DOTS_W: Pixels = px(64.);
/// Status column of a list row.
pub const STATUS_W: Pixels = px(132.);
/// Longest name share of the name + description line, before it truncates.
pub const NAME_MAX_W: Pixels = px(280.);
/// One action slot (an icon button, `size::CONTROL_H`).
pub const ACTION_SLOT: Pixels = px(32.);
/// Gap between action slots.
pub const ACTION_GAP: Pixels = px(4.);
/// Tag chip text cut-off.
pub const TAG_MAX_W: Pixels = px(96.);
