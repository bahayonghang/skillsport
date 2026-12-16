//! Stored appearance preferences: `theme_v2`, `backdrop`, and the read-only
//! 1.x `window_material_v1` fallback, read and written only through
//! `skillport_core::operations::settings`.

use std::future::Future;
use std::pin::Pin;

use skillport_core::operations;

use crate::core_state::CoreState;
use crate::platform::material::BackdropPreference;
use crate::theme::tokens::Mode;

/// The user's `theme_v2` setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemePreference {
    /// Follow the Windows app mode (the 2.0 default when the key is absent).
    #[default]
    System,
    Light,
    Dark,
}

impl ThemePreference {
    pub const SETTING_KEY: &'static str = "theme_v2";

    /// Parse a stored value; `None` for anything else (`black` is 2.1).
    pub fn from_setting(value: &str) -> Option<Self> {
        match value {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }

    pub fn as_setting(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// The effective mode given the system's mode.
    pub fn resolve(self, system: Mode) -> Mode {
        match self {
            Self::System => system,
            Self::Light => Mode::Light,
            Self::Dark => Mode::Dark,
        }
    }
}

/// The two persisted choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StoredAppearance {
    pub theme: ThemePreference,
    pub backdrop: BackdropPreference,
}

impl StoredAppearance {
    /// Every key the model reads, in one `get_settings` call.
    pub const READ_KEYS: [&'static str; 3] = [
        ThemePreference::SETTING_KEY,
        BackdropPreference::SETTING_KEY,
        BackdropPreference::LEGACY_SETTING_KEY,
    ];

    /// Missing or unknown values fall back to the 2.0 defaults (`system`,
    /// `mica`). A valid `backdrop` wins; otherwise a valid 1.x
    /// `window_material_v1` is mapped (`mica` -> `mica`, `off` -> `solid`).
    /// The legacy key is never written (spec §6.2: rollback to 1.x).
    pub fn from_settings(
        theme_v2: Option<&str>,
        backdrop: Option<&str>,
        window_material_v1: Option<&str>,
    ) -> Self {
        let theme = theme_v2
            .and_then(ThemePreference::from_setting)
            .unwrap_or_default();
        let backdrop = backdrop
            .and_then(BackdropPreference::from_setting)
            .or_else(|| {
                window_material_v1.and_then(BackdropPreference::from_legacy_window_material)
            })
            .unwrap_or_default();
        Self { theme, backdrop }
    }
}

pub type StoreFuture<T> = Pin<Box<dyn Future<Output = Result<T, String>> + Send>>;

/// Where the preferences live. Futures run on the core runtime.
pub trait AppearanceStore: Send + Sync + 'static {
    fn load(&self) -> StoreFuture<StoredAppearance>;
    fn save(&self, key: &'static str, value: &'static str) -> StoreFuture<()>;
}

/// The production store: `operations::settings::{get_settings, set_setting}`
/// on the shared core state (policy-validated, Operation Log on write).
pub struct CoreAppearanceStore {
    core: CoreState,
}

impl CoreAppearanceStore {
    pub fn new(core: CoreState) -> Self {
        Self { core }
    }
}

impl AppearanceStore for CoreAppearanceStore {
    fn load(&self) -> StoreFuture<StoredAppearance> {
        let core = self.core.clone();
        Box::pin(async move {
            let state = core.get().await?;
            let keys = StoredAppearance::READ_KEYS.map(String::from).to_vec();
            let values = operations::settings::get_settings(&state, keys)
                .await
                .map_err(|error| error.message)?;
            let value = |key: &str| values.get(key).cloned().flatten();
            let [theme, backdrop, legacy] = StoredAppearance::READ_KEYS.map(value);
            Ok(StoredAppearance::from_settings(
                theme.as_deref(),
                backdrop.as_deref(),
                legacy.as_deref(),
            ))
        })
    }

    fn save(&self, key: &'static str, value: &'static str) -> StoreFuture<()> {
        let core = self.core.clone();
        Box::pin(async move {
            let state = core.get().await?;
            operations::settings::set_setting(&state, key.to_owned(), value.to_owned())
                .await
                .map_err(|error| error.message)
        })
    }
}
