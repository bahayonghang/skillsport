//! Shared button and inline-control surface derivation on [`Tokens`].
//!
//! Keeps `Secondary` buttons visibly separated from `card-bg` without forcing a
//! 3:1 `control-edge` input border, makes disabled buttons clearly recede from
//! enabled buttons, and provides `DangerGhost` wash fills while maintaining
//! `alpha == 1.0` on opaque chains and WCAG 2.2 AA contrast across all four
//! theme chains.

use super::{Mode, Tint, Tokens};

impl Tokens {
    fn active_mode(&self) -> Mode {
        if self.is_dark() {
            Mode::Dark
        } else {
            Mode::Light
        }
    }

    /// Hover fill for a `Secondary` button over `control-bg`.
    pub fn control_hover(&self) -> Tint {
        Self::for_mode(self.active_mode())
            .hover
            .over(self.control_bg)
    }

    /// Pressed fill for a `Secondary` button. Light deepens `control-bg`; dark
    /// steps slightly back toward `card-bg` like native Windows 11 controls.
    pub fn control_pressed(&self) -> Tint {
        let mode = self.active_mode();
        let raw_pressed = Self::for_mode(mode).pressed;
        match mode {
            Mode::Light => raw_pressed.over(self.control_bg),
            Mode::Dark => {
                if self.is_opaque_chain() {
                    raw_pressed.over(self.card_bg)
                } else {
                    self.pressed
                }
            }
        }
    }

    /// Subtle 1 px hairline around an enabled `Secondary` button: softer than
    /// the 3:1 `control-edge` used for inputs while remaining distinct from
    /// `card-bg` on both Mica and opaque chains.
    pub fn control_border(&self) -> Tint {
        self.surface_hairline(self.control_bg)
    }

    /// Recessed neutral fill for disabled surface buttons (`Primary`,
    /// `Secondary`, `Destructive`), stepping clearly back from `control-bg`.
    pub fn control_disabled(&self) -> Tint {
        let raw = Self::for_mode(self.active_mode()).control_bg;
        let alpha = if self.is_dark() { 0.02 } else { 0.01 };
        let wash = raw.with_alpha(alpha);
        if self.is_opaque_chain() {
            wash.over(self.card_bg)
        } else {
            wash
        }
    }

    /// Softer 1 px hairline for disabled surface buttons.
    pub fn control_disabled_border(&self) -> Tint {
        let divider = Self::for_mode(self.active_mode()).divider;
        if self.is_opaque_chain() {
            divider.over(self.control_disabled())
        } else {
            divider
        }
    }

    /// Hover wash for [`crate::ui::ButtonVariant::DangerGhost`].
    pub fn danger_ghost_hover(&self) -> Tint {
        let raw = Self::for_mode(self.active_mode()).danger_wash;
        if self.is_opaque_chain() {
            raw.over(self.card_bg)
        } else {
            raw
        }
    }

    /// Pressed wash for [`crate::ui::ButtonVariant::DangerGhost`].
    pub fn danger_ghost_pressed(&self) -> Tint {
        let raw = Self::for_mode(self.active_mode()).danger_wash;
        let alpha = if self.is_dark() { 0.08 } else { 0.15 };
        let wash = raw.with_alpha(alpha);
        if self.is_opaque_chain() {
            wash.over(self.card_bg)
        } else {
            wash
        }
    }
}
