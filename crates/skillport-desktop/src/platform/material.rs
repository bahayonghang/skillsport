//! Window material decision (DESIGN.md "Theme & Material Settings", spec D3 / D13).
//!
//! GPUI's `set_background_appearance` returns nothing and silently ignores
//! Mica below build 22621, so the app decides the material from conditions it
//! can read and paints the root to match (transparent under Mica, solid
//! `window-bg` when opaque).

use gpui::WindowBackgroundAppearance;

/// First Windows build with `DWMWA_SYSTEMBACKDROP_TYPE` (Windows 11 22H2).
pub const MICA_MIN_BUILD: u32 = 22621;

/// The host the window runs on, as far as the material decision cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostOs {
    /// Windows with the real build number from `RtlGetVersion`, or `None` when
    /// the query failed.
    Windows { build: Option<u32> },
    /// macOS and Linux: 2.0 is always opaque there (spec D5).
    Other,
}

/// The user's backdrop setting. W0 has no settings page yet and always asks
/// for Mica; `Solid` exists so the decision table is complete for W1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackdropPreference {
    #[default]
    Mica,
    Solid,
}

/// Everything the decision reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterialInputs {
    pub os: HostOs,
    /// `SPI_GETHIGHCONTRAST` / `HCF_HIGHCONTRASTON`.
    pub high_contrast: bool,
    /// `UISettings.AdvancedEffectsEnabled`; `None` when not queried.
    pub transparency_effects: Option<bool>,
    pub preference: BackdropPreference,
}

/// The resolved window material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backdrop {
    Mica,
    Opaque,
}

impl Backdrop {
    pub fn window_background(self) -> WindowBackgroundAppearance {
        match self {
            Backdrop::Mica => WindowBackgroundAppearance::MicaBackdrop,
            Backdrop::Opaque => WindowBackgroundAppearance::Opaque,
        }
    }

    /// Whether the root surface must stay transparent so the material shows.
    pub fn root_is_transparent(self) -> bool {
        matches!(self, Backdrop::Mica)
    }
}

/// Forced-opaque order from DESIGN.md: high contrast, then the in-app `solid`
/// choice, then system transparency off, then Windows < 22621 / unknown build,
/// then non-Windows hosts. Anything left gets Mica.
pub fn resolve_backdrop(inputs: MaterialInputs) -> Backdrop {
    if inputs.high_contrast
        || inputs.preference == BackdropPreference::Solid
        || inputs.transparency_effects == Some(false)
    {
        return Backdrop::Opaque;
    }
    match inputs.os {
        HostOs::Windows { build: Some(build) } if build >= MICA_MIN_BUILD => Backdrop::Mica,
        HostOs::Windows { .. } | HostOs::Other => Backdrop::Opaque,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        resolve_backdrop, Backdrop, BackdropPreference, HostOs, MaterialInputs, MICA_MIN_BUILD,
    };
    use gpui::WindowBackgroundAppearance;

    fn win11(build: u32) -> MaterialInputs {
        MaterialInputs {
            os: HostOs::Windows { build: Some(build) },
            high_contrast: false,
            transparency_effects: None,
            preference: BackdropPreference::Mica,
        }
    }

    #[test]
    fn mica_on_windows_11_22621_and_later() {
        assert_eq!(resolve_backdrop(win11(MICA_MIN_BUILD)), Backdrop::Mica);
        assert_eq!(resolve_backdrop(win11(26300)), Backdrop::Mica);
    }

    #[test]
    fn opaque_below_22621_and_on_unknown_builds() {
        assert_eq!(
            resolve_backdrop(win11(MICA_MIN_BUILD - 1)),
            Backdrop::Opaque
        );
        assert_eq!(resolve_backdrop(win11(22000)), Backdrop::Opaque);
        assert_eq!(resolve_backdrop(win11(19045)), Backdrop::Opaque);
        let unknown = MaterialInputs {
            os: HostOs::Windows { build: None },
            ..win11(0)
        };
        assert_eq!(resolve_backdrop(unknown), Backdrop::Opaque);
    }

    #[test]
    fn opaque_on_macos_and_linux() {
        let other = MaterialInputs {
            os: HostOs::Other,
            ..win11(0)
        };
        assert_eq!(resolve_backdrop(other), Backdrop::Opaque);
    }

    #[test]
    fn forced_opaque_overrides_win_over_a_capable_build() {
        let high_contrast = MaterialInputs {
            high_contrast: true,
            ..win11(26300)
        };
        let solid = MaterialInputs {
            preference: BackdropPreference::Solid,
            ..win11(26300)
        };
        let transparency_off = MaterialInputs {
            transparency_effects: Some(false),
            ..win11(26300)
        };
        let transparency_on = MaterialInputs {
            transparency_effects: Some(true),
            ..win11(26300)
        };
        assert_eq!(resolve_backdrop(high_contrast), Backdrop::Opaque);
        assert_eq!(resolve_backdrop(solid), Backdrop::Opaque);
        assert_eq!(resolve_backdrop(transparency_off), Backdrop::Opaque);
        assert_eq!(resolve_backdrop(transparency_on), Backdrop::Mica);
    }

    #[test]
    fn backdrop_maps_to_window_background_and_root_fill() {
        assert_eq!(
            Backdrop::Mica.window_background(),
            WindowBackgroundAppearance::MicaBackdrop
        );
        assert_eq!(
            Backdrop::Opaque.window_background(),
            WindowBackgroundAppearance::Opaque
        );
        assert!(Backdrop::Mica.root_is_transparent());
        assert!(!Backdrop::Opaque.root_is_transparent());
    }
}
