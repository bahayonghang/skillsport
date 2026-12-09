//! Documented Win32 queries behind the material decision.

use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETHIGHCONTRAST};

/// The real OS build from `RtlGetVersion` (not subject to manifest version
/// lies), or `None` when the call fails.
pub fn os_build() -> Option<u32> {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        // SAFETY: OSVERSIONINFOW is a plain C struct of integers and a u16
        // array; the all-zero bit pattern is a valid value for every field.
        ..unsafe { std::mem::zeroed() }
    };
    // SAFETY: `info` is a properly sized, writable OSVERSIONINFOW.
    let status = unsafe { RtlGetVersion(&mut info) };
    (status >= 0).then_some(info.dwBuildNumber)
}

/// `SPI_GETHIGHCONTRAST` with `HCF_HIGHCONTRASTON`; `false` when the query fails.
pub fn high_contrast() -> bool {
    let mut info = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        dwFlags: 0,
        lpszDefaultScheme: std::ptr::null_mut(),
    };
    // SAFETY: `info` is a properly sized, writable HIGHCONTRASTW.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            info.cbSize,
            (&mut info as *mut HIGHCONTRASTW).cast(),
            0,
        )
    };
    ok != 0 && info.dwFlags & HCF_HIGHCONTRASTON != 0
}

/// The user's UI language as a locale name such as `zh-CN` or `en-US`
/// (`GetUserDefaultUILanguage` + `LCIDToLocaleName`); `None` when the
/// conversion fails.
pub fn ui_locale_name() -> Option<String> {
    use windows_sys::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    use windows_sys::Win32::System::SystemServices::LOCALE_NAME_MAX_LENGTH;

    // SAFETY: no arguments; returns the LANGID of the user's UI language.
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    let mut buffer = [0u16; LOCALE_NAME_MAX_LENGTH as usize];
    // SAFETY: a LANGID with SORT_DEFAULT (0) is a valid LCID, and `buffer` is
    // writable for the `cchname` UTF-16 units passed alongside it.
    let written = unsafe {
        LCIDToLocaleName(
            u32::from(lang_id),
            buffer.as_mut_ptr(),
            buffer.len() as i32,
            0,
        )
    };
    // `written` counts the terminating NUL; 0 means failure.
    let len = usize::try_from(written).ok()?.checked_sub(1)?;
    Some(String::from_utf16_lossy(&buffer[..len]))
}
