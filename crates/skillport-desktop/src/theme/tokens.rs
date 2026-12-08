//! The only module with colour literals (DESIGN.md "Do's and Don'ts").
//!
//! W0 carries the subset of DESIGN.md roles the walking skeleton paints. The
//! full 17-role + extension token set, the `opaque()` chain and the four-chain
//! contrast gate land with the W1 token ticket.

use gpui::{rgb, rgba, Hsla, Rgba};

/// Light or dark token values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens {
    /// Opaque reference ground and the root fill when the window is opaque.
    pub window_bg: Hsla,
    pub content_bg: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
    pub border: Hsla,
    pub divider: Hsla,
    pub ink: Hsla,
    pub muted: Hsla,
    pub accent_text: Hsla,
    pub danger: Hsla,
    /// Opaque flyout surface for menus and tooltips: `card-bg` pre-composited
    /// onto `window-bg`, so nothing behind a flyout shows through.
    pub flyout: Hsla,
}

fn over(top: Rgba, ground: Rgba) -> Hsla {
    let alpha = top.a;
    Rgba {
        r: top.r * alpha + ground.r * (1.0 - alpha),
        g: top.g * alpha + ground.g * (1.0 - alpha),
        b: top.b * alpha + ground.b * (1.0 - alpha),
        a: 1.0,
    }
    .into()
}

impl Tokens {
    pub fn for_mode(mode: Mode) -> Self {
        match mode {
            Mode::Light => Self::light(),
            Mode::Dark => Self::dark(),
        }
    }

    pub fn light() -> Self {
        let window_bg = rgb(0xF3F3F3);
        Self {
            window_bg: window_bg.into(),
            content_bg: rgba(0xFFFFFF80).into(),
            hover: rgba(0x0000000A).into(),
            pressed: rgba(0x00000014).into(),
            border: rgba(0x00000014).into(),
            divider: rgba(0x0000000F).into(),
            ink: rgb(0x1A1A1A).into(),
            muted: rgb(0x595959).into(),
            accent_text: rgb(0x0B5C3C).into(),
            danger: rgb(0xB91C1C).into(),
            flyout: over(rgba(0xFFFFFFBF), window_bg),
        }
    }

    pub fn dark() -> Self {
        let window_bg = rgb(0x202020);
        Self {
            window_bg: window_bg.into(),
            content_bg: rgba(0xFFFFFF0A).into(),
            hover: rgba(0xFFFFFF14).into(),
            pressed: rgba(0xFFFFFF0D).into(),
            border: rgba(0xFFFFFF17).into(),
            divider: rgba(0xFFFFFF12).into(),
            ink: rgb(0xF3F3F3).into(),
            muted: rgb(0xB4B4B4).into(),
            accent_text: rgb(0x78E1B4).into(),
            danger: rgb(0xFF99A4).into(),
            flyout: over(rgba(0xFFFFFF12), window_bg),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Mode, Tokens};

    #[test]
    fn opaque_surfaces_are_fully_opaque_in_both_modes() {
        for mode in [Mode::Light, Mode::Dark] {
            let tokens = Tokens::for_mode(mode);
            assert_eq!(tokens.window_bg.a, 1.0, "{mode:?} window-bg");
            assert_eq!(tokens.flyout.a, 1.0, "{mode:?} flyout");
        }
    }

    #[test]
    fn flyout_is_card_bg_composited_onto_window_bg() {
        // card-bg rgba(255,255,255,0.75) over #F3F3F3 is about #FCFCFC.
        let light = gpui::Rgba::from(Tokens::light().flyout);
        assert!((light.r - 0.988).abs() < 0.01, "light flyout {light:?}");
        // card-bg-dark rgba(255,255,255,0.07) over #202020 is about #2F2F2F.
        let dark = gpui::Rgba::from(Tokens::dark().flyout);
        assert!((dark.r - 0.184).abs() < 0.01, "dark flyout {dark:?}");
    }
}
