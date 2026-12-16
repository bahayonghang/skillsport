//! `skillport://` protocol self-check (spec D31, §6.3 item 5).
//!
//! The installer writes `HKCU\Software\Classes\skillport` (vendored NSIS
//! template, `packaging/windows/nsis/installer.nsi`). At start-up the shell
//! checks that registration and repairs it with the same four values when it
//! is missing, incomplete, or points at an executable that no longer exists.
//! A registration that points at another *existing* executable (an installed
//! copy while a development build runs, or the other way round) is left alone
//! so no build hijacks another installation's links.
//!
//! macOS (`Info.plist` `CFBundleURLTypes`) and Linux (`.desktop` `MimeType`)
//! register the scheme at packaging time; there is nothing to repair at run
//! time on those platforms.

use std::path::{Path, PathBuf};

/// One scheme registration: where it lives and what it should contain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolRegistration {
    scheme: String,
    identifier: String,
    exe: PathBuf,
}

impl ProtocolRegistration {
    pub fn new(scheme: &str, identifier: &str, exe: PathBuf) -> Self {
        Self {
            scheme: scheme.to_string(),
            identifier: identifier.to_string(),
            exe: strip_verbatim(exe),
        }
    }

    /// A smoke or development launch with isolated data must never claim
    /// the production URL scheme, even when it is missing or stale.
    pub fn for_startup(
        scheme: &str,
        identifier: &str,
        data_dir_override: Option<&Path>,
    ) -> std::io::Result<Option<Self>> {
        if data_dir_override.is_some() {
            return Ok(None);
        }
        Ok(Some(Self::new(
            scheme,
            identifier,
            std::env::current_exe()?,
        )))
    }

    pub fn scheme(&self) -> &str {
        &self.scheme
    }

    /// Path below `HKEY_CURRENT_USER`.
    pub fn key_path(&self) -> String {
        format!(r"Software\Classes\{}", self.scheme)
    }

    /// Default value of the scheme key (installer: `URL:${BUNDLEID} protocol`).
    pub fn description(&self) -> String {
        format!("URL:{} protocol", self.identifier)
    }

    /// `DefaultIcon` default value.
    pub fn icon(&self) -> String {
        format!("\"{}\",0", self.exe.display())
    }

    /// `shell\open\command` default value.
    pub fn command(&self) -> String {
        format!("\"{}\" \"%1\"", self.exe.display())
    }
}

/// The values the self-check reads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProtocolSnapshot {
    pub url_protocol: Option<String>,
    pub command: Option<String>,
}

/// What the self-check found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolStatus {
    /// The command opens this executable.
    Registered,
    /// No open command.
    Missing,
    /// The open command is right but `URL Protocol` is missing, so Windows
    /// does not treat the key as a URL handler.
    Incomplete,
    /// The open command names an executable that does not exist (or cannot be
    /// parsed).
    Stale,
    /// The open command names another executable that exists.
    OwnedElsewhere,
}

impl ProtocolStatus {
    pub fn needs_repair(self) -> bool {
        matches!(self, Self::Missing | Self::Incomplete | Self::Stale)
    }
}

/// What [`ensure_registered`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepairOutcome {
    Unchanged(ProtocolStatus),
    Repaired(ProtocolStatus),
    /// Nothing to check on this platform.
    Unsupported,
}

/// Pure decision over a snapshot; `exists` is the file-system probe.
pub fn assess(
    registration: &ProtocolRegistration,
    current: &ProtocolSnapshot,
    exists: impl Fn(&Path) -> bool,
) -> ProtocolStatus {
    let Some(command) = current.command.as_deref() else {
        return ProtocolStatus::Missing;
    };
    if command.eq_ignore_ascii_case(&registration.command()) {
        return if current.url_protocol.is_some() {
            ProtocolStatus::Registered
        } else {
            ProtocolStatus::Incomplete
        };
    }
    match command_executable(command) {
        Some(other) if exists(&other) => ProtocolStatus::OwnedElsewhere,
        _ => ProtocolStatus::Stale,
    }
}

/// Check the registration and repair it when [`ProtocolStatus::needs_repair`].
#[cfg(windows)]
pub fn ensure_registered(registration: &ProtocolRegistration) -> std::io::Result<RepairOutcome> {
    let current = registry::read(registration)?;
    let status = assess(registration, &current, Path::exists);
    if !status.needs_repair() {
        return Ok(RepairOutcome::Unchanged(status));
    }
    registry::write(registration)?;
    Ok(RepairOutcome::Repaired(status))
}

#[cfg(not(windows))]
pub fn ensure_registered(_registration: &ProtocolRegistration) -> std::io::Result<RepairOutcome> {
    Ok(RepairOutcome::Unsupported)
}

/// `"C:\path\app.exe" "%1"` -> `C:\path\app.exe`.
fn command_executable(command: &str) -> Option<PathBuf> {
    let rest = command.trim_start().strip_prefix('"')?;
    let (exe, _) = rest.split_once('"')?;
    (!exe.is_empty()).then(|| PathBuf::from(exe))
}

/// `current_exe` can return a `\\?\` verbatim path; the installer writes the
/// plain form, and Explorer passes the command line through `CreateProcess`.
fn strip_verbatim(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(plain) if !plain.starts_with("UNC\\") => PathBuf::from(plain),
        _ => path,
    }
}

#[cfg(windows)]
pub(crate) mod registry;

#[cfg(test)]
mod tests;
