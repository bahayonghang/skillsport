//! The process-start anchor for perf times.
//!
//! On Windows the anchor is the kernel's process creation time
//! (`GetProcessTimes`), so "cold start" includes loader and runtime set-up
//! before `main`. Elsewhere it is `main` entry.

use std::time::{Duration, Instant};

/// `(anchor, clock name)`; call once, early in `main`.
pub fn process_start() -> (Instant, &'static str) {
    let now = Instant::now();
    match since_process_creation().and_then(|elapsed| now.checked_sub(elapsed)) {
        Some(start) => (start, "process-creation"),
        None => (now, "main-entry"),
    }
}

#[cfg(windows)]
fn since_process_creation() -> Option<Duration> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    fn ticks(time: FILETIME) -> u64 {
        (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
    }

    let empty = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut creation, mut exit, mut kernel, mut user, mut now) =
        (empty, empty, empty, empty, empty);
    // SAFETY: the pseudo handle needs no closing; every out pointer is a live
    // local FILETIME.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: writes one FILETIME into a live local.
    unsafe { GetSystemTimePreciseAsFileTime(&mut now) };
    // FILETIME counts 100 ns intervals.
    let elapsed = ticks(now).checked_sub(ticks(creation))?;
    Some(Duration::from_nanos(elapsed.saturating_mul(100)))
}

#[cfg(not(windows))]
fn since_process_creation() -> Option<Duration> {
    None
}
