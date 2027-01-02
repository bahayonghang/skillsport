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

    /// Derived `(bg, hover, active, border)` for a soft tinted semantic button
    /// (`AccentSoft` / `WarningSoft` / `DangerSoft`).
    ///
    /// Keeps every interactive state within the already AA-verified semantic
    /// wash ceiling (`raw_wash`) so foreground text stays `>= 4.5:1` even on
    /// worst-case modal surfaces (`modal/black`, `modal/white`, glass clamp),
    /// while pre-compositing onto `card_bg` in opaque chains (`alpha == 1.0`).
    pub fn soft_button_surfaces(&self, raw_wash: Tint, fg: Tint) -> (Tint, Tint, Tint, Tint) {
        let base_alpha = raw_wash.alpha();
        let (rest_a, hover_a, active_a) = if self.is_dark() {
            // Dark mode: hover lifts up to the verified wash ceiling; press
            // steps slightly down like native Windows 11 dark controls.
            (base_alpha * 0.72, base_alpha, base_alpha * 0.52)
        } else {
            // Light mode: rest -> hover -> press deepens smoothly up to the
            // verified wash ceiling so fg contrast never drops below 4.5:1.
            (base_alpha * 0.62, base_alpha * 0.84, base_alpha)
        };
        let resolve = |tint: Tint| {
            if self.is_opaque_chain() {
                tint.over(self.card_bg)
            } else {
                tint
            }
        };
        let bg = resolve(raw_wash.with_alpha(rest_a));
        let hover = resolve(raw_wash.with_alpha(hover_a));
        let active = resolve(raw_wash.with_alpha(active_a));
        let border = resolve(fg.with_alpha(0.24));
        (bg, hover, active, border)
    }
}
