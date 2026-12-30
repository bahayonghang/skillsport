//! Translucent Markdown and GitHub Alert surface derivation on [`Tokens`].
//!
//! Derives every tint from existing [`Tokens`] literals via [`Tint::with_alpha`]
//! and [`Tint::over`] so `src/theme/tokens.rs` remains the sole home of colour
//! literals (`style_guard` `color-literal`). In Mica chains these surfaces let
//! the frosted modal glass show through instead of sealing tables behind an
//! opaque `flyout()`; in opaque chains every surface pre-composites to
//! `alpha == 1.0`.

use super::{Mode, Tint, Tokens};

/// Five GitHub Alert semantic tones supported in `DocumentReader` previews.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MarkdownAlertTone {
    Info,
    Accent,
    Warning,
    Danger,
    Secondary,
}

impl MarkdownAlertTone {
    pub const ALL: [Self; 5] = [
        Self::Info,
        Self::Accent,
        Self::Warning,
        Self::Danger,
        Self::Secondary,
    ];
}

/// Keep every colour literal inside `src/theme/tokens.rs` (`style_guard`).
fn pure_white() -> Tint {
    Tokens::light().on_accent
}

/// Keep every colour literal inside `src/theme/tokens.rs` (`style_guard`).
fn pure_black() -> Tint {
    Tokens::light().scrim()
}

impl Tokens {
    fn markdown_mode(&self) -> Mode {
        if self.is_dark() {
            Mode::Dark
        } else {
            Mode::Light
        }
    }

    fn markdown_over_card(&self, raw: Tint) -> Tint {
        if self.is_opaque_chain() {
            raw.over(self.card_bg)
        } else {
            raw
        }
    }

    /// Translucent table frame surface replacing the opaque library `surface` fill.
    pub fn markdown_table_surface(&self) -> Tint {
        let raw = match self.markdown_mode() {
            Mode::Light => pure_white().with_alpha(0.24),
            Mode::Dark => pure_black().with_alpha(0.16),
        };
        self.markdown_over_card(raw)
    }

    /// Subtle header row tint layered over [`Self::markdown_table_surface`].
    pub fn markdown_table_head_surface(&self) -> Tint {
        let raw = match self.markdown_mode() {
            Mode::Light => pure_black().with_alpha(0.03),
            Mode::Dark => pure_white().with_alpha(0.04),
        };
        if self.is_opaque_chain() {
            raw.over(self.markdown_table_surface())
        } else {
            raw
        }
    }

    /// Translucent fenced code block surface inside modal reading cards.
    pub fn markdown_code_surface(&self) -> Tint {
        let raw = match self.markdown_mode() {
            Mode::Light => pure_black().with_alpha(0.03),
            Mode::Dark => pure_black().with_alpha(0.22),
        };
        self.markdown_over_card(raw)
    }

    /// Lavender-tinted pill background for inline code spans.
    pub fn markdown_inline_code_surface(&self) -> Tint {
        let raw = match self.markdown_mode() {
            Mode::Light => Tokens::light().secondary_wash.with_alpha(0.11),
            Mode::Dark => Tokens::light().secondary.with_alpha(0.18),
        };
        self.markdown_over_card(raw)
    }

    /// Fine lavender border for inline code pills.
    pub fn markdown_inline_code_border(&self) -> Tint {
        let raw = match self.markdown_mode() {
            Mode::Light => Tokens::light().secondary_wash.with_alpha(0.24),
            Mode::Dark => Tokens::dark().secondary.with_alpha(0.26),
        };
        self.markdown_over_card(raw)
    }

    /// Subtle emerald wash for ordinary blockquotes.
    pub fn markdown_blockquote_surface(&self) -> Tint {
        let raw = match self.markdown_mode() {
            Mode::Light => Tokens::light().accent.with_alpha(0.07),
            Mode::Dark => Tokens::dark().accent.with_alpha(0.07),
        };
        self.markdown_over_card(raw)
    }

    /// Low-opacity semantic wash for GitHub Alert callout containers.
    pub fn markdown_alert_surface(&self, tone: MarkdownAlertTone) -> Tint {
        let base = Self::for_mode(self.markdown_mode());
        let raw = match tone {
            MarkdownAlertTone::Info => base.info_wash.with_alpha(0.09),
            MarkdownAlertTone::Accent => base.accent_wash.with_alpha(0.08),
            MarkdownAlertTone::Warning => base.warning_wash.with_alpha(0.10),
            MarkdownAlertTone::Danger => base.danger_wash.with_alpha(0.09),
            MarkdownAlertTone::Secondary => base.secondary_wash.with_alpha(0.09),
        };
        self.markdown_over_card(raw)
    }
}
