//! Gallery-only stopgap until #95 syncs DWM with the in-app theme: Windows
//! tints Mica (and the caption) from `DWMWA_USE_IMMERSIVE_DARK_MODE`, which
//! GPUI sets from the *system* mode. The gallery's theme toggle writes it for
//! its own window so a light / dark × Mica capture does not need the system
//! setting changed.

use gpui::Window;

use crate::theme::tokens::Mode;

#[cfg(windows)]
pub fn match_mode(window: &Window, mode: Mode) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};

    let Ok(RawWindowHandle::Win32(handle)) =
        HasWindowHandle::window_handle(window).map(|handle| handle.as_raw())
    else {
        return;
    };
    let dark: i32 = i32::from(mode == Mode::Dark);
    // SAFETY: the HWND is this process's live top-level window, taken from
    // GPUI on the UI thread; the attribute is a 4-byte BOOL.
    let result = unsafe {
        DwmSetWindowAttribute(
            handle.hwnd.get() as HWND,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            std::ptr::from_ref(&dark).cast(),
            std::mem::size_of::<i32>() as u32,
        )
    };
    if result != 0 {
        tracing::warn!(
            code = "gallery_dwm_dark_mode_failed",
            hresult = result,
            "Could not set the gallery window's DWM dark mode"
        );
    }
}

#[cfg(not(windows))]
pub fn match_mode(_: &Window, _: Mode) {}
