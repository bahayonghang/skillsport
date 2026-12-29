//! Derived surface and foreground palette for the Zone 4 sidebar Ballast
//! status bar (`DESIGN.md` "Sidebar").
//!
//! Built strictly from existing [`Tokens`] roles via [`Tint::with_alpha`] and
//! [`Tint::over`] (no hex literals outside `tokens.rs`). Keeps at most one
//! translucent layer over `window-bg` in Mica chains, pre-composites every
//! surface and border to `alpha == 1.0` in opaque chains, and clears WCAG 2.2
//! AA contrast across all four theme chains.

use super::{Mode, Tint, Tokens};

/// Semantic urgency tier of the Zone 4 sidebar Ballast status bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BallastTone {
    /// Resting idle state (version + active target ready).
    Neutral,
    /// Actionable app update (`Available`, `Downloading`, `HandedOff`).
    Accent,
    /// Background workspace activity (project scan, platform refresh).
    Info,
    /// Transitional target check or switch.
    Warning,
    /// Unreachable active target.
    Danger,
}

impl BallastTone {
    pub const ALL: [Self; 5] = [
        Self::Neutral,
        Self::Accent,
        Self::Info,
        Self::Warning,
        Self::Danger,
    ];
}

/// Resolved surface, interaction washes, border and foreground tints for one
/// [`BallastTone`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BallastPalette {
    pub bg: Tint,
    pub hover: Tint,
    pub active: Tint,
    pub border: Tint,
    pub primary_fg: Tint,
    pub detail_fg: Tint,
    pub indicator_fg: Tint,
}

impl Tokens {
    /// Resolved Zone 4 Ballast status bar palette resting over `window-bg`.
    pub fn ballast_palette(&self, tone: BallastTone) -> BallastPalette {
        let mode = if self.is_dark() {
            Mode::Dark
        } else {
            Mode::Light
        };
        let raw = Self::for_mode(mode);
        let opaque = self.is_opaque_chain();
        let raw_hover = raw.hover;
        // Light semantic washes stay lighter on press so danger/info text
        // preserves >= 4.5:1 AA contrast over window-bg on all four chains.
        let raw_pressed = match (mode, tone) {
            (Mode::Light, BallastTone::Neutral) | (Mode::Dark, _) => raw.pressed,
            (Mode::Light, _) => raw.hover.with_alpha(0.05),
        };

        let (raw_bg, border_base, primary_fg, detail_fg, indicator_fg) = match tone {
            BallastTone::Neutral => (raw.tile_bg, raw.border, self.ink, self.muted, self.accent),
            BallastTone::Accent => (
                raw.accent_wash,
                self.accent_text.with_alpha(0.24),
                self.accent_text,
                self.ink,
                self.accent_text,
            ),
            BallastTone::Info => (
                raw.info_wash,
                self.info_text.with_alpha(0.24),
                self.info_text,
                self.ink,
                self.info_text,
            ),
            BallastTone::Warning => (
                raw.warning_wash,
                self.warning_text.with_alpha(0.24),
                self.warning_text,
                self.ink,
                self.warning_text,
            ),
            BallastTone::Danger => (
                raw.danger_wash,
                self.danger.with_alpha(0.24),
                self.danger,
                self.ink,
                self.danger,
            ),
        };

        let bg = if opaque {
            raw_bg.over(self.window_bg)
        } else {
            raw_bg
        };
        let hover = raw_hover.over(bg);
        let active = raw_pressed.over(bg);
        let border = if opaque {
            border_base.over(self.window_bg)
        } else {
            border_base
        };

        BallastPalette {
            bg,
            hover,
            active,
            border,
            primary_fg,
            detail_fg,
            indicator_fg,
        }
    }
}
