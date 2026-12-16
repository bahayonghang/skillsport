//! `HKEY_CURRENT_USER` access for the protocol self-check (documented Win32
//! registry API, `REG_SZ` only).

use std::io;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegGetValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
};

use super::{ProtocolRegistration, ProtocolSnapshot};

const URL_PROTOCOL: &str = "URL Protocol";

pub(crate) fn read(registration: &ProtocolRegistration) -> io::Result<ProtocolSnapshot> {
    let key = registration.key_path();
    Ok(ProtocolSnapshot {
        url_protocol: get_string(&key, URL_PROTOCOL)?,
        command: get_string(&format!(r"{key}\shell\open\command"), "")?,
    })
}

/// Write the four installer values (creates missing keys).
pub(crate) fn write(registration: &ProtocolRegistration) -> io::Result<()> {
    let key = registration.key_path();
    set_string(&key, "", &registration.description())?;
    set_string(&key, URL_PROTOCOL, "")?;
    set_string(&format!(r"{key}\DefaultIcon"), "", &registration.icon())?;
    set_string(
        &format!(r"{key}\shell\open\command"),
        "",
        &registration.command(),
    )
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn check(status: u32) -> io::Result<()> {
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}

/// A `REG_SZ` value; `Ok(None)` when the key or value does not exist.
fn get_string(subkey: &str, value: &str) -> io::Result<Option<String>> {
    let subkey = wide(subkey);
    let value = wide(value);
    let mut size = 0u32;
    // SAFETY: both strings are NUL-terminated and outlive the call; a null
    // data pointer asks only for the size.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if status == ERROR_FILE_NOT_FOUND || status == ERROR_PATH_NOT_FOUND {
        return Ok(None);
    }
    check(status)?;
    let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
    // SAFETY: `buffer` holds `size` bytes, as `size` reports.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status == ERROR_FILE_NOT_FOUND || status == ERROR_PATH_NOT_FOUND {
        return Ok(None);
    }
    check(status)?;
    let len = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    Ok(Some(String::from_utf16_lossy(&buffer[..len])))
}

fn set_string(subkey: &str, value: &str, data: &str) -> io::Result<()> {
    let subkey = wide(subkey);
    let value = wide(value);
    let data = wide(data);
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: `subkey` is NUL-terminated; `key` receives an owned handle that
    // is closed below.
    check(unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut key,
            std::ptr::null_mut(),
        )
    })?;
    // SAFETY: `key` is open with KEY_SET_VALUE; `data` is a NUL-terminated
    // UTF-16 buffer and the byte count includes the terminator, as REG_SZ
    // requires.
    let status = unsafe {
        RegSetValueExW(
            key,
            value.as_ptr(),
            0,
            REG_SZ,
            data.as_ptr().cast(),
            (data.len() * 2) as u32,
        )
    };
    // SAFETY: `key` was opened above and is closed exactly once.
    unsafe { RegCloseKey(key) };
    check(status)
}

#[cfg(test)]
pub(crate) use test_support::{delete, delete_value, read_all};

#[cfg(test)]
mod test_support {
    use std::io;

    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND};
    use windows_sys::Win32::System::Registry::{
        RegDeleteKeyValueW, RegDeleteTreeW, HKEY_CURRENT_USER,
    };

    use super::{check, get_string, wide, URL_PROTOCOL};
    use crate::platform::protocol::ProtocolRegistration;

    #[derive(Debug, Default, PartialEq, Eq)]
    pub(crate) struct ProtocolValues {
        pub description: Option<String>,
        pub url_protocol: Option<String>,
        pub icon: Option<String>,
        pub command: Option<String>,
    }

    pub(crate) fn read_all(registration: &ProtocolRegistration) -> io::Result<ProtocolValues> {
        let key = registration.key_path();
        Ok(ProtocolValues {
            description: get_string(&key, "")?,
            url_protocol: get_string(&key, URL_PROTOCOL)?,
            icon: get_string(&format!(r"{key}\DefaultIcon"), "")?,
            command: get_string(&format!(r"{key}\shell\open\command"), "")?,
        })
    }

    /// Delete the whole scheme key. Test scaffolding only: refuses the real
    /// `skillport` scheme.
    pub(crate) fn delete(registration: &ProtocolRegistration) -> io::Result<()> {
        assert_ne!(
            registration.scheme(),
            "skillport",
            "tests never touch the real scheme"
        );
        let key = wide(&registration.key_path());
        // SAFETY: `key` is NUL-terminated and outlives the call.
        let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) };
        if status == ERROR_FILE_NOT_FOUND || status == ERROR_PATH_NOT_FOUND {
            return Ok(());
        }
        check(status)?;
        // RegDeleteTreeW removes the subtree; the key itself goes with it on
        // current Windows, but delete it explicitly in case it remains.
        let key_only = wide(&registration.key_path());
        // SAFETY: as above.
        let status = unsafe {
            windows_sys::Win32::System::Registry::RegDeleteKeyW(
                HKEY_CURRENT_USER,
                key_only.as_ptr(),
            )
        };
        if status == ERROR_FILE_NOT_FOUND || status == ERROR_PATH_NOT_FOUND {
            return Ok(());
        }
        check(status)
    }

    pub(crate) fn delete_value(registration: &ProtocolRegistration, value: &str) -> io::Result<()> {
        assert_ne!(
            registration.scheme(),
            "skillport",
            "tests never touch the real scheme"
        );
        let key = wide(&registration.key_path());
        let value = wide(value);
        // SAFETY: both strings are NUL-terminated and outlive the call.
        check(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr()) })
    }
}
