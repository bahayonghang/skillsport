//! Window material decision R1 (DESIGN.md "Theme & Material Settings", spec
//! D3 / D13).
//!
//! GPUI's `set_background_appearance` returns nothing and silently ignores
//! Mica below build 22621, so the app decides the material from conditions it
//! can read and paints the root to match (transparent under Mica / Mica Alt,
//! solid `window-bg` when opaque).
//!
//! SkillPort has no "explicit allow transparency" switch: `mica` and
//! `mica_alt` always follow the system transparency setting, so system
//! transparency off forces opaque for both.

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

impl HostOs {
    /// Whether the host can show Mica / Mica Alt at all. The Settings page
    /// shows the Mica options only when this holds (DESIGN.md).
    pub fn supports_mica(self) -> bool {
        matches!(self, HostOs::Windows { build: Some(build) } if build >= MICA_MIN_BUILD)
    }
}

/// The user's `backdrop` setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackdropPreference {
    #[default]
    Mica,
    MicaAlt,
    Solid,
}

impl BackdropPreference {
    /// Settings key (spec §6.2).
    pub const SETTING_KEY: &'static str = "backdrop";
    /// The 1.x key, read only (`mica` -> `mica`, `off` -> `solid`).
    pub const LEGACY_SETTING_KEY: &'static str = "window_material_v1";

    /// Parse a stored `backdrop` value; `None` for anything unknown.
    pub fn from_setting(value: &str) -> Option<Self> {
        match value {
            "mica" => Some(Self::Mica),
            "mica_alt" => Some(Self::MicaAlt),
            "solid" => Some(Self::Solid),
            _ => None,
        }
    }

    /// Map a stored 1.x `window_material_v1` value; `None` for anything else.
    pub fn from_legacy_window_material(value: &str) -> Option<Self> {
        match value {
            "mica" => Some(Self::Mica),
            "off" => Some(Self::Solid),
            _ => None,
        }
    }

    pub fn as_setting(self) -> &'static str {
        match self {
            Self::Mica => "mica",
            Self::MicaAlt => "mica_alt",
            Self::Solid => "solid",
        }
    }
}

/// Everything the decision reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterialInputs {
    pub os: HostOs,
    /// `SPI_GETHIGHCONTRAST` / `HCF_HIGHCONTRASTON`.
    pub high_contrast: bool,
    /// `UISettings.AdvancedEffectsEnabled`; `None` when the query failed or
    /// does not exist (treated as on: Windows decides what it shows).
    pub transparency_effects: Option<bool>,
    pub preference: BackdropPreference,
}

/// The resolved window material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backdrop {
    Mica,
    MicaAlt,
    Opaque,
}

impl Backdrop {
    pub fn window_background(self) -> WindowBackgroundAppearance {
        match self {
            Backdrop::Mica => WindowBackgroundAppearance::MicaBackdrop,
            Backdrop::MicaAlt => WindowBackgroundAppearance::MicaAltBackdrop,
            Backdrop::Opaque => WindowBackgroundAppearance::Opaque,
        }
    }

    /// Whether the root surface must stay transparent so the material shows.
    /// Also selects the translucent token set (otherwise `opaque()`).
    pub fn root_is_transparent(self) -> bool {
        matches!(self, Backdrop::Mica | Backdrop::MicaAlt)
    }
}

/// Why R1 forced the window opaque, in priority order (first match wins).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpaqueReason {
    HighContrast,
    InAppSolid,
    TransparencyOff,
    /// Windows below 22621, Windows 10, or an unknown build.
    UnsupportedBuild,
    /// macOS / Linux.
    NonWindows,
}

/// The R1 result: the material and, when opaque, the first rule that forced it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Material {
    pub backdrop: Backdrop,
    pub opaque_reason: Option<OpaqueReason>,
}

/// R1, DESIGN.md forced-opaque order: high contrast, then the in-app `solid`
/// choice, then system transparency off, then Windows < 22621 / unknown build,
/// then non-Windows hosts. Anything left gets the chosen Mica / Mica Alt.
pub fn resolve_material(inputs: MaterialInputs) -> Material {
    let reason = if inputs.high_contrast {
        Some(OpaqueReason::HighContrast)
    } else if inputs.preference == BackdropPreference::Solid {
        Some(OpaqueReason::InAppSolid)
    } else if inputs.transparency_effects == Some(false) {
        Some(OpaqueReason::TransparencyOff)
    } else {
        match inputs.os {
            os if os.supports_mica() => None,
            HostOs::Windows { .. } => Some(OpaqueReason::UnsupportedBuild),
            HostOs::Other => Some(OpaqueReason::NonWindows),
        }
    };
    let backdrop = match (reason, inputs.preference) {
        (Some(_), _) | (None, BackdropPreference::Solid) => Backdrop::Opaque,
        (None, BackdropPreference::Mica) => Backdrop::Mica,
        (None, BackdropPreference::MicaAlt) => Backdrop::MicaAlt,
    };
    Material {
        backdrop,
        opaque_reason: reason,
    }
}

/// [`resolve_material`] without the reason.
pub fn resolve_backdrop(inputs: MaterialInputs) -> Backdrop {
    resolve_material(inputs).backdrop
}

#[cfg(test)]
#[path = "material_tests.rs"]
mod tests;
