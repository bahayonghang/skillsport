//! `SkillCard` geometry. Sources: `DESIGN.md` "Skill List & Cards" (40 px
//! rows, >= 320 px grid cards up to 4 columns with 20 px gap and 16 px padding,
//! 6 px install dots, 16 px platform icons, at most 6 dots / 2 tags) and
//! `desktop-shell-settings.md` (3 px joined selection bar, 8 px outer inset).

use gpui::{px, Pixels};

use crate::theme::typography::FontScale;

/// List row height (`size::LIST_ROW`).
pub const ROW_H: Pixels = px(40.);
/// Grid card height at 100% font scale (216-240 px target range).
pub const GRID_H: Pixels = px(224.);
/// Non-text vertical chrome inside a grid card (padding, gaps, footer, buttons).
const GRID_FIXED_H: f32 = 124.;
/// Text-driven vertical portion scaled proportionally with `FontScale`.
const GRID_SCALED_H: f32 = 100.;
/// Smallest grid card width; columns auto-fill above it.
pub const GRID_MIN_W: Pixels = px(320.);
/// Maximum grid columns even on ultra-wide viewports.
pub const GRID_MAX_COLS: usize = 4;
/// Gap between grid cards, both axes.
pub const GRID_GAP: Pixels = px(20.);
/// Grid card padding.
pub const GRID_PAD: Pixels = px(16.);
/// Grid card height adjusted for `scale` (80%-150%) so text never clips at 150%.
pub fn grid_height(scale: FontScale) -> Pixels {
    px((GRID_FIXED_H + GRID_SCALED_H * scale.factor()).round())
}
/// Repository source color dot in the grid footer.
pub const REPO_DOT: Pixels = px(8.);
/// Minimum height of the grid card footer band (divider + top padding + icons).
pub const GRID_FOOTER_MIN_H: Pixels = px(32.);
/// Room the source keeps in a grid footer that also shows usage figures.
pub const FOOTER_SOURCE_MIN_W: Pixels = px(72.);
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
/// Recent-calls column of a list row ("123 次 · 近 30 天").
pub const RECENT_W: Pixels = px(112.);
/// All-time rank column of a list row ("#123 · 12345").
pub const RANK_W: Pixels = px(88.);
/// Room a list row keeps for its name before optional columns may take any.
pub const IDENTITY_MIN_W: Pixels = px(200.);
/// Status chip max width scaled with `FontScale` so labels do not prematurely truncate at 150%.
pub fn status_max_w(scale: FontScale) -> Pixels {
    px((f32::from(STATUS_W) * scale.factor()).round())
}
/// Longest name share of the name + description line, before it truncates.
pub const NAME_MAX_W: Pixels = px(280.);
/// One action slot (an icon button, `size::CONTROL_H`).
pub const ACTION_SLOT: Pixels = px(32.);
/// Gap between action slots.
pub const ACTION_GAP: Pixels = px(4.);
/// Tag chip text cut-off.
pub const TAG_MAX_W: Pixels = px(96.);
/// Tag chip max width scaled with `FontScale`.
pub fn tag_max_w(scale: FontScale) -> Pixels {
    px((f32::from(TAG_MAX_W) * scale.factor()).round())
}

/// A platform switch that has to wait for a running scan or write.
pub const WAITING_TOGGLE_OPACITY: f32 = 0.5;
