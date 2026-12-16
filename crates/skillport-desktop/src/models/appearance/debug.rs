//! Debug-build-only appearance controls, so every theme x material state and
//! the simulated system switches can be exercised (and screenshotted) at
//! runtime without a Settings page and without changing Windows settings.
//! Release builds do not compile this module.
//!
//! | Keys | Effect |
//! | --- | --- |
//! | `ctrl-alt-shift-t` | theme: system -> light -> dark |
//! | `ctrl-alt-shift-b` | backdrop: mica -> mica_alt -> solid |
//! | `ctrl-alt-shift-x` | simulate the opposite of the real transparency effects / back to real |
//! | `ctrl-alt-shift-h` | simulate the opposite of the real high contrast / back to real |
//! | `ctrl-alt-shift-m` | simulate the opposite of the real animation effects / back to real |
//! | `ctrl-alt-shift-s` | simulate a system light/dark flip (GPUI's DWM overwrite included) |
//!
//! After every window sync the DWM read-back is printed to stderr as
//! `[appearance] moment=.. backdrop_type=.. immersive_dark=..`.

use gpui::{App, Context, KeyBinding};

use super::{AppearanceModel, SyncMoment, ThemePreference};
use crate::platform::material::BackdropPreference;
use crate::platform::{self, WindowCommand};
use crate::theme::tokens::Mode;

gpui::actions!(
    skillport_debug,
    [
        CycleTheme,
        CycleBackdrop,
        ToggleTransparencyOff,
        ToggleHighContrast,
        ToggleReducedMotion,
        SimulateSystemFlip,
    ]
);

/// Bind the debug keys and their global handlers.
pub fn install(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-alt-shift-t", CycleTheme, None),
        KeyBinding::new("ctrl-alt-shift-b", CycleBackdrop, None),
        KeyBinding::new("ctrl-alt-shift-x", ToggleTransparencyOff, None),
        KeyBinding::new("ctrl-alt-shift-h", ToggleHighContrast, None),
        KeyBinding::new("ctrl-alt-shift-m", ToggleReducedMotion, None),
        KeyBinding::new("ctrl-alt-shift-s", SimulateSystemFlip, None),
    ]);
    cx.on_action(|_: &CycleTheme, cx| {
        update(cx, |model, cx| {
            let next = match model.stored().theme {
                ThemePreference::System => ThemePreference::Light,
                ThemePreference::Light => ThemePreference::Dark,
                ThemePreference::Dark => ThemePreference::System,
            };
            model.set_theme(next, cx);
        })
    });
    cx.on_action(|_: &CycleBackdrop, cx| {
        update(cx, |model, cx| {
            let next = match model.stored().backdrop {
                BackdropPreference::Mica => BackdropPreference::MicaAlt,
                BackdropPreference::MicaAlt => BackdropPreference::Solid,
                BackdropPreference::Solid => BackdropPreference::Mica,
            };
            model.set_backdrop(next, cx);
        })
    });
    cx.on_action(|_: &ToggleTransparencyOff, cx| {
        update(cx, |model, cx| {
            let mut overrides = model.overrides();
            let real = model.system().transparency_effects.unwrap_or(true);
            overrides.transparency_effects = flip(overrides.transparency_effects, real);
            model.set_overrides(overrides, cx);
        })
    });
    cx.on_action(|_: &ToggleHighContrast, cx| {
        update(cx, |model, cx| {
            let mut overrides = model.overrides();
            let real = model.system().high_contrast;
            overrides.high_contrast = flip(overrides.high_contrast, real);
            model.set_overrides(overrides, cx);
        })
    });
    cx.on_action(|_: &ToggleReducedMotion, cx| {
        update(cx, |model, cx| {
            let mut overrides = model.overrides();
            let real = model.system().client_area_animation.unwrap_or(true);
            overrides.client_area_animation = flip(overrides.client_area_animation, real);
            model.set_overrides(overrides, cx);
        })
    });
    cx.on_action(|_: &SimulateSystemFlip, cx| {
        // The key event holds the window; overwrite its DWM value after the
        // dispatch returns, as GPUI's WM_SETTINGCHANGE handler would.
        cx.spawn(async move |cx| {
            cx.update(|cx| update(cx, |model, cx| model.debug_simulate_system_flip(cx)))
        })
        .detach();
    });
}

/// No override -> the opposite of the current (real) value; an override ->
/// back to the real value.
fn flip(current: Option<bool>, effective: bool) -> Option<bool> {
    match current {
        Some(_) => None,
        None => Some(!effective),
    }
}

fn update(cx: &mut App, f: impl FnOnce(&mut AppearanceModel, &mut Context<AppearanceModel>)) {
    let model = AppearanceModel::global(cx);
    model.update(cx, f);
    let (stored, resolved, system) = model.read_with(cx, |model, _| {
        (model.stored(), model.resolved(), model.system())
    });
    eprintln!(
        "[appearance] stored={stored:?} resolved={resolved:?} system={system:?} reduce_motion={}",
        cx.reduce_motion()
    );
}

impl AppearanceModel {
    /// What a real OS light/dark switch does: GPUI writes the *system* mode to
    /// every window's DWM attribute, then the app's appearance callback runs.
    fn debug_simulate_system_flip(&mut self, cx: &mut Context<Self>) {
        let flipped = match self.system_mode {
            Mode::Light => Mode::Dark,
            Mode::Dark => Mode::Light,
        };
        let overwrite = WindowCommand {
            dark: flipped == Mode::Dark,
            background: None,
        };
        for bound in &self.windows {
            let _ = bound.handle.update(cx, |_, window, _| {
                platform::apply_window_command(window, overwrite);
                let (backdrop_type, immersive_dark) = platform::dwm_read_back(window);
                eprintln!(
                    "[appearance] after the simulated OS write: backdrop_type={backdrop_type:?} immersive_dark={immersive_dark:?}"
                );
            });
        }
        eprintln!(
            "[appearance] simulated system flip to {flipped:?} (DWM overwritten with the OS mode)"
        );
        self.system_mode_changed(flipped, cx);
    }
}

/// Print a window's DWM read-back after a sync.
pub(super) fn log_read_back(window: &gpui::Window, moment: SyncMoment, command: WindowCommand) {
    let (backdrop_type, immersive_dark) = platform::dwm_read_back(window);
    eprintln!(
        "[appearance] moment={moment:?} wanted_dark={} background={:?} backdrop_type={backdrop_type:?} immersive_dark={immersive_dark:?}",
        command.dark, command.background
    );
}
