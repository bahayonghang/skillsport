//! Typed errors for the settings and scan-directory domain. The generic
//! settings policy codes stay embedded in the Display text (`code: message`)
//! because the IPC legacy mapper reads that prefix.

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error(transparent)]
    Db(#[from] sqlx::Error),

    #[error("Scan directory path cannot be empty")]
    ScanDirectoryPathEmpty,

    /// A credential key that only the dedicated secure-storage commands may
    /// read or write. Holds the trimmed key.
    #[error("Setting '{0}' is managed by secure storage; use the dedicated command instead.")]
    ProtectedKey(String),

    #[error(
        "setting_key_forbidden: This setting cannot be changed through the generic settings API."
    )]
    KeyForbidden,

    #[error("setting_value_invalid: The setting value is invalid.")]
    ValueInvalid,
}
