//! Command palette, title-bar search trigger and shortcuts sheet geometry
//! (W1-08). Sources: `DESIGN.md` "App Shell" (title-bar trigger 320–480 px
//! wide); the palette width follows 1.x `GlobalSearchDialog` (`sm:max-w-lg`,
//! 512 px) widened for the description column.

use gpui::{px, Pixels};

/// Palette dialog width.
pub const PALETTE_W: Pixels = px(560.);
/// Tallest the result list grows before it scrolls.
pub const RESULTS_MAX_H: Pixels = px(360.);
/// One result row.
pub const ROW_H: Pixels = px(36.);
/// Title-bar trigger width. `DESIGN.md` asks 320–480 px; the trigger takes
/// 480 px when the bar has room and shrinks with the window (the 760 px
/// minimum window cannot fit 320 px next to the target switcher).
pub const TRIGGER_W: Pixels = px(480.);
/// One key cap.
pub const KEYCAP_H: Pixels = px(20.);
pub const KEYCAP_MIN_W: Pixels = px(20.);
/// Gap between key caps of one combo.
pub const KEYCAP_GAP: Pixels = px(2.);
