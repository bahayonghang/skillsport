//! Host queries and the window material decision.

#[cfg(windows)]
pub mod foreground;
pub mod launch_args;
pub mod material;
pub mod protocol;
pub mod single_instance;
#[cfg(windows)]
mod windows;

use material::{BackdropPreference, HostOs, MaterialInputs};

/// Restore and raise `window` for a second launch or a platform URL: GPUI's
/// own activation, then (Windows) the 1.x `force_windows_foreground` fallback.
pub fn raise_window(window: &gpui::Window) {
    window.activate_window();
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let raised = match HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()) {
            Ok(RawWindowHandle::Win32(handle)) => foreground::force_foreground(handle.hwnd.get()),
            _ => false,
        };
        if !raised {
            tracing::warn!(
                code = "main_window_foreground_failed",
                "Could not bring the main window to the foreground"
            );
        }
    }
}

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

/// The user's UI language as a BCP 47 / POSIX locale tag (`zh-CN`,
/// `en_US.UTF-8`), or `None` when the host does not say. `i18n` maps it to a
/// supported language.
#[cfg(windows)]
pub fn ui_locale_tag() -> Option<String> {
    windows::ui_locale_name()
}

/// POSIX precedence for the message language: `LC_ALL`, `LC_MESSAGES`, `LANG`.
#[cfg(not(windows))]
pub fn ui_locale_tag() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
}
