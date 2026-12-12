//! DWM writes and the `WM_SETTINGCHANGE` hook for one window (Windows only).
//!
//! - [`set_dark_mode`] writes `DWMWA_USE_IMMERSIVE_DARK_MODE`. GPUI writes the
//!   *OS* mode at window creation and after every `ImmersiveColorSet` change,
//!   so an app with a fixed theme must write its own mode back (DESIGN.md
//!   "明暗同步": before the first frame, after each system appearance
//!   callback, on each activation, on each settings change).
//! - [`set_backdrop_none`] writes `DWMSBT_NONE`. GPUI's `Opaque` arm does not
//!   reset `DWMWA_SYSTEMBACKDROP_TYPE`, so a runtime Mica -> opaque switch
//!   would keep reading back `2`; the app writes `NONE` so the read-back
//!   matches the decision (the client area is opaque either way because the
//!   root paints solid `window-bg`).
//! - [`watch_setting_changes`] subclasses the window so every
//!   `WM_SETTINGCHANGE` (high contrast, animation, transparency, colours)
//!   reaches the app; GPUI consumes the message without telling the app.

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DwmSetWindowAttribute, DWMSBT_NONE, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_NCDESTROY, WM_SETTINGCHANGE};

/// Subclass id for [`watch_setting_changes`] (any constant unique per proc).
const SETTINGS_SUBCLASS_ID: usize = 1_397_773_619; // "SPW3" as a big-endian u32

fn as_hwnd(raw: isize) -> Option<HWND> {
    let hwnd = raw as HWND;
    (!hwnd.is_null()).then_some(hwnd)
}

fn write_i32(hwnd: HWND, attribute: i32, value: i32) -> bool {
    // SAFETY: `hwnd` is a live window of this process; the attribute takes a
    // 4-byte BOOL / DWM_SYSTEMBACKDROP_TYPE and `value` lives for the call.
    let hr = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            attribute as u32,
            (&value as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        )
    };
    hr >= 0
}

fn read_i32(hwnd: HWND, attribute: i32) -> Option<i32> {
    let mut value: i32 = 0;
    // SAFETY: as in `write_i32`, with a writable 4-byte out value.
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            attribute as u32,
            (&mut value as *mut i32).cast(),
            std::mem::size_of::<i32>() as u32,
        )
    };
    (hr >= 0).then_some(value)
}

/// Write `DWMWA_USE_IMMERSIVE_DARK_MODE`. Returns whether DWM accepted it.
pub fn set_dark_mode(raw_hwnd: isize, dark: bool) -> bool {
    as_hwnd(raw_hwnd)
        .is_some_and(|hwnd| write_i32(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, dark.into()))
}

/// Write `DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_NONE` (build >= 22621 only;
/// earlier builds reject the attribute, which is harmless).
pub fn set_backdrop_none(raw_hwnd: isize) -> bool {
    as_hwnd(raw_hwnd).is_some_and(|hwnd| write_i32(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE))
}

/// Read back `(DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE)` for
/// diagnostics and the debug read-back log.
pub fn read_back(raw_hwnd: isize) -> (Option<i32>, Option<i32>) {
    match as_hwnd(raw_hwnd) {
        Some(hwnd) => (
            read_i32(hwnd, DWMWA_SYSTEMBACKDROP_TYPE),
            read_i32(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE),
        ),
        None => (None, None),
    }
}

/// Call `on_change` (on the UI thread, inside the window procedure) for every
/// `WM_SETTINGCHANGE` the window receives, before GPUI handles it. The hook
/// removes itself on `WM_NCDESTROY`. Returns whether it was installed.
///
/// `on_change` must not re-enter GPUI; send a message instead.
pub fn watch_setting_changes(raw_hwnd: isize, on_change: Box<dyn Fn()>) -> bool {
    let Some(hwnd) = as_hwnd(raw_hwnd) else {
        return false;
    };
    // Double box: a thin pointer fits in the `usize` reference data.
    let data = Box::into_raw(Box::new(on_change));
    // SAFETY: called on the thread that owns `hwnd`; `data` stays valid until
    // the subclass proc frees it on WM_NCDESTROY (or below on failure).
    let installed = unsafe {
        SetWindowSubclass(
            hwnd,
            Some(settings_subclass),
            SETTINGS_SUBCLASS_ID,
            data as usize,
        )
    } != 0;
    if !installed {
        // SAFETY: not handed to Windows, so still exclusively ours.
        drop(unsafe { Box::from_raw(data) });
    }
    installed
}

unsafe extern "system" fn settings_subclass(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    let callback = data as *mut Box<dyn Fn()>;
    match message {
        WM_SETTINGCHANGE => {
            // SAFETY: `data` is the live box installed by
            // `watch_setting_changes`; freed only on WM_NCDESTROY below.
            unsafe { (*callback)() };
        }
        WM_NCDESTROY => {
            // SAFETY: last message for this window; remove the hook, then
            // free the box exactly once.
            unsafe {
                RemoveWindowSubclass(hwnd, Some(settings_subclass), id);
                drop(Box::from_raw(callback));
            }
        }
        _ => {}
    }
    // SAFETY: forwards to the next procedure in the chain (GPUI's).
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}
