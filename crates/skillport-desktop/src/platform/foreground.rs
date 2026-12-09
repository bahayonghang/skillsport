//! Raise the primary window when a second launch forwards to it (spec §4.5:
//! `force_windows_foreground` moved over from the 1.x shell unchanged).

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId,
    IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
};

/// Called by the second launch (which the user started, so it owns the
/// foreground) to let the primary take the foreground. Best effort.
pub fn allow_foreground(primary_pid: u32) {
    // SAFETY: plain Win32 call with a process id; failure only means the
    // primary falls back to `force_foreground`.
    unsafe { AllowSetForegroundWindow(primary_pid) };
}

/// Restore and bring `window` to the foreground. Returns whether it ended up
/// as the foreground window.
///
/// Windows normally rejects focus stealing across input queues. Temporarily
/// attach to the foreground queue so a user-initiated URI activation can
/// restore the already-running primary window (1.x behaviour).
///
/// `window` is the raw `HWND` value (as 1.x passed it), so callers need no
/// pointer type.
pub fn force_foreground(window: isize) -> bool {
    let window = window as HWND;
    if window.is_null() {
        return false;
    }
    // SAFETY: `window` is a live top-level HWND owned by this process (taken
    // from the GPUI window on the UI thread); every call below tolerates a
    // window that was destroyed meanwhile by returning failure.
    unsafe {
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        let foreground = GetForegroundWindow();
        let foreground_thread = GetWindowThreadProcessId(foreground, std::ptr::null_mut());
        let current_thread = GetCurrentThreadId();
        let attached = foreground_thread != 0
            && foreground_thread != current_thread
            && AttachThreadInput(current_thread, foreground_thread, 1) != 0;
        let brought_to_top = BringWindowToTop(window) != 0;
        let focused = SetForegroundWindow(window) != 0;
        SetFocus(window);
        if attached {
            AttachThreadInput(current_thread, foreground_thread, 0);
        }
        brought_to_top && focused && GetForegroundWindow() == window
    }
}
