//! Host queries and the window material decision.

pub mod material;
#[cfg(windows)]
mod windows;

use material::{BackdropPreference, HostOs, MaterialInputs};

/// Debug-only override of the OS build so the opaque fallback can be exercised
/// on a Mica-capable host. Release builds ignore it.
pub const DEBUG_OS_BUILD_ENV: &str = "SKILLPORT_DEBUG_OS_BUILD";

/// Read the material inputs from the host.
///
/// W0 does not query `UISettings.AdvancedEffectsEnabled` (WinRT) yet; the
/// appearance model in W1 adds it together with the in-app `backdrop` setting.
pub fn material_inputs() -> MaterialInputs {
    MaterialInputs {
        os: host_os(),
        high_contrast: high_contrast(),
        transparency_effects: None,
        preference: BackdropPreference::Mica,
    }
}

#[cfg(windows)]
fn host_os() -> HostOs {
    let debug_override = cfg!(debug_assertions)
        .then(|| {
            std::env::var(DEBUG_OS_BUILD_ENV)
                .ok()?
                .trim()
                .parse::<u32>()
                .ok()
        })
        .flatten();
    HostOs::Windows {
        build: debug_override.or_else(windows::os_build),
    }
}

#[cfg(not(windows))]
fn host_os() -> HostOs {
    HostOs::Other
}

#[cfg(windows)]
fn high_contrast() -> bool {
    windows::high_contrast()
}

#[cfg(not(windows))]
fn high_contrast() -> bool {
    false
}
