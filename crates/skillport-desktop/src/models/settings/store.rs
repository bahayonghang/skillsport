//! Stored interface and font preferences: the four 2.0 interface keys the
//! 1.1.4 bridge writes (spec §6.2), the 1.x font keys read in place
//! (`ui_font_v3` family, `font_scale_v1`) and the 2.0-only sidebar layout
//! keys (`sidebar.rs`, `presentation.rs`, `onboarding_completed_v2`). Read
//! and written only through `skillport_core::operations::settings`. `theme_v2` belongs to
//! `AppearanceModel` and is not read here.

use std::collections::{BTreeMap, HashMap};

use gpui::SharedString;
use skillport_core::operations;
use skillport_core::services::settings::policy::{
    is_settings_section_id, SECTIONS_COLLAPSED_MAX_ENTRIES, SECTIONS_COLLAPSED_MAX_SERIALIZED,
};

use super::presentation::{ListPresentations, SKILL_LIST_PRESENTATION_KEY};
use super::sidebar::SidebarPrefs;
use crate::core_state::CoreState;
use crate::i18n::Language;
use crate::models::appearance::StoreFuture;
use crate::theme::typography::{FontPreference, FontScale, SOURCE_HAN_SERIF};

pub const UI_LANGUAGE_KEY: &str = "ui_language_v2";
pub const FACETS_PINNED_KEY: &str = "central_sidebar_pinned_v2";
pub const LOGS_DENSITY_KEY: &str = "logs_density_v2";
pub const SECTIONS_COLLAPSED_KEY: &str = "settings_sections_collapsed_v2";
pub const UI_FONT_KEY: &str = "ui_font_v3";
pub const UI_FONT_CUSTOM_KEY: &str = "ui_font_custom_v3";
pub const UI_FONT_FALLBACK_KEY: &str = "ui_font_fallback_v3";
pub const UI_FONT_FALLBACK_CUSTOM_KEY: &str = "ui_font_fallback_custom_v3";
/// The first-run onboarding was finished or skipped (W1-09, 2.0 only).
pub const ONBOARDING_COMPLETED_KEY: &str = "onboarding_completed_v2";
/// Same bound as the core policy for the `*_custom_v3` keys.
const CUSTOM_FAMILY_MAX_BYTES: usize = 256;

/// `logs_density_v2` (W2-15).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LogsDensity {
    #[default]
    Comfortable,
    Compact,
}

impl LogsDensity {
    pub fn from_setting(value: &str) -> Option<Self> {
        match value {
            "comfortable" => Some(Self::Comfortable),
            "compact" => Some(Self::Compact),
            _ => None,
        }
    }

    pub fn as_setting(self) -> &'static str {
        match self {
            Self::Comfortable => "comfortable",
            Self::Compact => "compact",
        }
    }
}

/// Retired section ids tolerated when reading historical settings but never
/// written back on save (flattened into static cards in spec 2.9 / v2.1.0).
const RETIRED_COLLAPSED_KEYS: &[&str] = &["appearance-material"];

/// `settings_sections_collapsed_v2`: which Settings sections are collapsed.
/// Absent ids are expanded (the 2.0 default); unknown 1.x ids are kept so a
/// rollback still sees them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SectionsCollapsed(BTreeMap<String, bool>);

impl SectionsCollapsed {
    /// Lenient read: a value that is not a bounded JSON object means "all
    /// expanded"; entries with a bad id or a non-boolean flag are dropped
    /// (the 1.1.4 bridge does the same on its side).
    pub fn from_setting(value: &str) -> Self {
        if value.len() > SECTIONS_COLLAPSED_MAX_SERIALIZED {
            return Self::default();
        }
        let Ok(object) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(value)
        else {
            return Self::default();
        };
        if object.len() > SECTIONS_COLLAPSED_MAX_ENTRIES {
            return Self::default();
        }
        Self(
            object
                .into_iter()
                .filter(|(id, _)| is_settings_section_id(id))
                .filter_map(|(id, flag)| flag.as_bool().map(|collapsed| (id, collapsed)))
                .collect(),
        )
    }

    pub fn is_collapsed(&self, id: &str) -> bool {
        self.0.get(id).copied().unwrap_or(false)
    }

    pub fn is_empty(&self) -> bool {
        self.0.values().all(|collapsed| !collapsed)
    }

    /// The value with `id` set, or `None` when `id` is not a valid section id
    /// or the result would break the policy bounds. Expanded and retired ids
    /// are dropped: absent already means expanded.
    pub fn with(&self, id: &str, collapsed: bool) -> Option<Self> {
        if !is_settings_section_id(id) {
            return None;
        }
        let mut next = self.0.clone();
        next.retain(|key, flag| *flag && !RETIRED_COLLAPSED_KEYS.contains(&key.as_str()));
        if collapsed && !RETIRED_COLLAPSED_KEYS.contains(&id) {
            next.insert(id.to_string(), true);
        } else {
            next.remove(id);
        }
        let next = Self(next);
        (next.0.len() <= SECTIONS_COLLAPSED_MAX_ENTRIES
            && next.to_setting().len() <= SECTIONS_COLLAPSED_MAX_SERIALIZED)
            .then_some(next)
    }

    pub fn to_setting(&self) -> String {
        serde_json::to_string(&self.0).unwrap_or_else(|_| "{}".to_string())
    }
}

/// A user-typed font family name, as the `*_custom_v3` keys store it:
/// trimmed, non-empty, at most 256 bytes, no control characters.
pub fn custom_family(name: &str) -> Option<SharedString> {
    let name = name.trim();
    (!name.is_empty()
        && name.len() <= CUSTOM_FAMILY_MAX_BYTES
        && !name.chars().any(char::is_control))
    .then(|| SharedString::from(name.to_string()))
}

/// `ui_font_v3` + `ui_font_custom_v3`: the 1.x presets (`geist`, `inter`,
/// `jetbrains`, `serif`) and `system` map to the system chain (2.0 bundles no
/// fonts, spec §6.2); `custom` with a usable name selects that family.
fn primary_family(preset: Option<&str>, custom: Option<&str>) -> Option<SharedString> {
    match preset? {
        "custom" => custom.and_then(custom_family),
        _ => None,
    }
}

/// `ui_font_fallback_v3` + `ui_font_fallback_custom_v3`. `sourceHanSerif`
/// keeps naming the system-installed face it named in 1.x.
fn fallback_family(preset: Option<&str>, custom: Option<&str>) -> Option<SharedString> {
    match preset? {
        "custom" => custom.and_then(custom_family),
        "sourceHanSerif" => Some(SharedString::new_static(SOURCE_HAN_SERIF)),
        _ => None,
    }
}

/// Everything [`super::SettingsModel`] persists, parsed with the 2.0 defaults.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StoredSettings {
    /// `None`: follow the system language (key absent or invalid).
    pub language: Option<Language>,
    pub facets_pinned: bool,
    pub logs_density: LogsDensity,
    pub sections_collapsed: SectionsCollapsed,
    pub font: FontPreference,
    pub sidebar: SidebarPrefs,
    pub presentations: ListPresentations,
    pub onboarding_completed: bool,
}

impl StoredSettings {
    /// Every key the model reads, in one `get_settings` call.
    pub const READ_KEYS: [&'static str; 17] = [
        UI_LANGUAGE_KEY,
        FACETS_PINNED_KEY,
        LOGS_DENSITY_KEY,
        SECTIONS_COLLAPSED_KEY,
        UI_FONT_KEY,
        UI_FONT_CUSTOM_KEY,
        UI_FONT_FALLBACK_KEY,
        UI_FONT_FALLBACK_CUSTOM_KEY,
        FontScale::SETTING_KEY,
        SidebarPrefs::READ_KEYS[0],
        SidebarPrefs::READ_KEYS[1],
        SidebarPrefs::READ_KEYS[2],
        SidebarPrefs::READ_KEYS[3],
        SidebarPrefs::READ_KEYS[4],
        SidebarPrefs::READ_KEYS[5],
        SKILL_LIST_PRESENTATION_KEY,
        ONBOARDING_COMPLETED_KEY,
    ];

    /// Parse stored values; a missing or illegal value gives the spec §6.2
    /// default for that key only.
    pub fn from_settings<'a>(get: impl Fn(&str) -> Option<&'a str>) -> Self {
        Self {
            language: get(UI_LANGUAGE_KEY).and_then(Language::from_code),
            facets_pinned: get(FACETS_PINNED_KEY) == Some("true"),
            logs_density: get(LOGS_DENSITY_KEY)
                .and_then(LogsDensity::from_setting)
                .unwrap_or_default(),
            sections_collapsed: get(SECTIONS_COLLAPSED_KEY)
                .map(SectionsCollapsed::from_setting)
                .unwrap_or_default(),
            font: FontPreference {
                family: primary_family(get(UI_FONT_KEY), get(UI_FONT_CUSTOM_KEY)),
                fallback: fallback_family(
                    get(UI_FONT_FALLBACK_KEY),
                    get(UI_FONT_FALLBACK_CUSTOM_KEY),
                ),
                scale: get(FontScale::SETTING_KEY)
                    .and_then(FontScale::from_setting)
                    .unwrap_or_default(),
            },
            sidebar: SidebarPrefs::from_settings(&get),
            presentations: get(SKILL_LIST_PRESENTATION_KEY)
                .map(ListPresentations::from_setting)
                .unwrap_or_default(),
            onboarding_completed: get(ONBOARDING_COMPLETED_KEY) == Some("true"),
        }
    }
}

/// One write: `(key, value)` pairs stored together.
pub type SettingWrites = Vec<(&'static str, String)>;

/// Where the preferences live. Futures run on the core runtime.
pub trait SettingsStore: Send + Sync + 'static {
    /// The stored values of [`StoredSettings::READ_KEYS`]; absent keys are
    /// left out.
    fn load(&self) -> StoreFuture<HashMap<String, String>>;
    fn save(&self, writes: SettingWrites) -> StoreFuture<()>;
}

/// The production store: `operations::settings::{get_settings, set_setting,
/// set_settings}` on the shared core state (policy-validated, Operation Log
/// on write).
pub struct CoreSettingsStore {
    core: CoreState,
}

impl CoreSettingsStore {
    pub fn new(core: CoreState) -> Self {
        Self { core }
    }
}

impl SettingsStore for CoreSettingsStore {
    fn load(&self) -> StoreFuture<HashMap<String, String>> {
        let core = self.core.clone();
        Box::pin(async move {
            let state = core.get().await?;
            let keys = StoredSettings::READ_KEYS.map(String::from).to_vec();
            let values = operations::settings::get_settings(&state, keys)
                .await
                .map_err(|error| error.message)?;
            Ok(values
                .into_iter()
                .filter_map(|(key, value)| value.map(|value| (key, value)))
                .collect())
        })
    }

    fn save(&self, writes: SettingWrites) -> StoreFuture<()> {
        let core = self.core.clone();
        Box::pin(async move {
            let state = core.get().await?;
            let result = match <[_; 1]>::try_from(writes) {
                Ok([(key, value)]) => {
                    operations::settings::set_setting(&state, key.to_owned(), value).await
                }
                Err(writes) => {
                    let values = writes
                        .into_iter()
                        .map(|(key, value)| (key.to_owned(), value))
                        .collect();
                    operations::settings::set_settings(&state, values).await
                }
            };
            result.map_err(|error| error.message)
        })
    }
}
