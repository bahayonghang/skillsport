//! Host queries, the window material decision and per-window DWM sync.

#[cfg(windows)]
mod dwm;
pub mod fonts;
#[cfg(windows)]
pub mod foreground;
pub mod launch_args;
pub mod material;
pub mod protocol;
#[cfg(windows)]
pub(crate) mod scene;
pub mod single_instance;
#[cfg(windows)]
mod windows;

use material::{Backdrop, BackdropPreference, HostOs, MaterialInputs};

pub(crate) fn application() -> gpui::Application {
    #[cfg(windows)]
    return scene::application();
    #[cfg(not(windows))]
    gpui_kit::application()
}

/// Restore and raise `window` for a second launch or a platform URL: GPUI's
/// own activation, then (Windows) the 1.x `force_windows_foreground` fallback.
pub fn raise_window(window: &gpui::Window) {
    window.activate_window();
    #[cfg(windows)]
    {
        let raised = raw_hwnd(window).is_some_and(foreground::force_foreground);
        if !raised {
            tracing::warn!(
                code = "main_window_foreground_failed",
                "Could not bring the main window to the foreground"
            );
        }
    }
}

/// Debug-only overrides of the system queries, so every R1 row and reduced
/// motion can be exercised without changing Windows settings. Release builds
/// ignore them. Values: a build number, or `0` / `1`.
pub const DEBUG_OS_BUILD_ENV: &str = "SKILLPORT_DEBUG_OS_BUILD";
pub const DEBUG_HIGH_CONTRAST_ENV: &str = "SKILLPORT_DEBUG_HIGH_CONTRAST";
pub const DEBUG_TRANSPARENCY_ENV: &str = "SKILLPORT_DEBUG_TRANSPARENCY";
pub const DEBUG_CLIENT_AREA_ANIMATION_ENV: &str = "SKILLPORT_DEBUG_CLIENT_AREA_ANIMATION";

/// What the host says about the settings appearance depends on. Read at
/// start-up and again on every window activation and `WM_SETTINGCHANGE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemSettings {
    pub os: HostOs,
    /// `SPI_GETHIGHCONTRAST` / `HCF_HIGHCONTRASTON`.
    pub high_contrast: bool,
    /// `UISettings.AdvancedEffectsEnabled`; `None` when unknown.
    pub transparency_effects: Option<bool>,
    /// `SPI_GETCLIENTAREAANIMATION`; `None` when unknown (animations stay on).
    pub client_area_animation: Option<bool>,
}

impl SystemSettings {
    /// A capable Windows 11 host with every effect on; the baseline tests and
    /// overrides start from.
    pub const WINDOWS_11_DEFAULTS: SystemSettings = SystemSettings {
        os: HostOs::Windows { build: Some(26300) },
        high_contrast: false,
        transparency_effects: Some(true),
        client_area_animation: Some(true),
    };

    /// Animations jump to their end state (DESIGN.md "Motion").
    pub fn reduce_motion(&self) -> bool {
        self.client_area_animation == Some(false)
    }

    pub fn material_inputs(&self, preference: BackdropPreference) -> MaterialInputs {
        MaterialInputs {
            os: self.os,
            high_contrast: self.high_contrast,
            transparency_effects: self.transparency_effects,
            preference,
        }
    }
}

/// Simulated system values layered over the real queries (debug builds).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SystemOverrides {
    pub os_build: Option<u32>,
    pub high_contrast: Option<bool>,
    pub transparency_effects: Option<bool>,
    pub client_area_animation: Option<bool>,
}

impl SystemOverrides {
    /// The `SKILLPORT_DEBUG_*` variables in debug builds; empty in release.
    pub fn from_env() -> Self {
        if !cfg!(debug_assertions) {
            return Self::default();
        }
        let read = |name: &str| std::env::var(name).ok().map(|v| v.trim().to_owned());
        let flag = |name: &str| match read(name).as_deref() {
            Some("1") => Some(true),
            Some("0") => Some(false),
            _ => None,
        };
        Self {
            os_build: read(DEBUG_OS_BUILD_ENV).and_then(|v| v.parse().ok()),
            high_contrast: flag(DEBUG_HIGH_CONTRAST_ENV),
            transparency_effects: flag(DEBUG_TRANSPARENCY_ENV),
            client_area_animation: flag(DEBUG_CLIENT_AREA_ANIMATION_ENV),
        }
    }

    pub fn apply(self, mut settings: SystemSettings) -> SystemSettings {
        if let (Some(build), HostOs::Windows { .. }) = (self.os_build, settings.os) {
            settings.os = HostOs::Windows { build: Some(build) };
        }
        if let Some(on) = self.high_contrast {
            settings.high_contrast = on;
        }
        if let Some(on) = self.transparency_effects {
            settings.transparency_effects = Some(on);
        }
        if let Some(on) = self.client_area_animation {
            settings.client_area_animation = Some(on);
        }
        settings
    }
}

/// Query the host (no overrides).
pub fn system_settings() -> SystemSettings {
    #[cfg(windows)]
    {
        SystemSettings {
            os: HostOs::Windows {
                build: windows::os_build(),
            },
            high_contrast: windows::high_contrast(),
            transparency_effects: windows::transparency_effects(),
            client_area_animation: windows::client_area_animation(),
        }
    }
    #[cfg(not(windows))]
    {
        SystemSettings {
            os: HostOs::Other,
            high_contrast: false,
            transparency_effects: None,
            client_area_animation: None,
        }
    }
}

/// What one window must show: its DWM light/dark value and, when the
/// material changed, the new background.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowCommand {
    pub dark: bool,
    pub background: Option<Backdrop>,
}

#[cfg(windows)]
fn raw_hwnd(window: &gpui::Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => Some(handle.hwnd.get()),
        _ => None,
    }
}

/// Apply `command` to a real window: `set_background_appearance` (plus
/// `DWMSBT_NONE` when going opaque on Windows), then the immersive dark-mode
/// attribute. Windows without a Win32 handle (tests) only get the GPUI call.
pub fn apply_window_command(window: &gpui::Window, command: WindowCommand) {
    if let Some(backdrop) = command.background {
        window.set_background_appearance(backdrop.window_background());
    }
    #[cfg(windows)]
    if let Some(hwnd) = raw_hwnd(window) {
        if command.background == Some(Backdrop::Opaque) {
            dwm::set_backdrop_none(hwnd);
        }
        dwm::set_dark_mode(hwnd, command.dark);
    }
}

/// Run `on_change` for every `WM_SETTINGCHANGE` the window receives (Windows;
/// a no-op elsewhere). `on_change` runs inside the window procedure and must
/// only send a message.
pub fn watch_setting_changes(window: &gpui::Window, on_change: Box<dyn Fn()>) -> bool {
    #[cfg(windows)]
    {
        raw_hwnd(window).is_some_and(|hwnd| dwm::watch_setting_changes(hwnd, on_change))
    }
    #[cfg(not(windows))]
    {
        let _ = (window, on_change);
        false
    }
}

/// `(DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE)` as DWM reports
/// them; `(None, None)` off Windows.
pub fn dwm_read_back(window: &gpui::Window) -> (Option<i32>, Option<i32>) {
    #[cfg(windows)]
    {
        raw_hwnd(window).map_or((None, None), dwm::read_back)
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        (None, None)
    }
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
