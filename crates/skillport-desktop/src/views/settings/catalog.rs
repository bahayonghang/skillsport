//! Settings tabs and the searchable entry catalog (`#192`).
//!
//! Section container / breadcrumb ownership (`Entry::section`) is decoupled from
//! collapsible expander ownership (`Entry::collapsible` / `expander::all()`), so
//! removing a collapsible shell in one section never requires editing a shared
//! central expander array or losing breadcrumbs/anchors, and never writes stale
//! keys to `settings_sections_collapsed_v2`.

use crate::i18n::{keys, Key};

/// One top-level Settings tab (consolidated from the 6 legacy 1.x/2.0 pages).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    GeneralAppearance,
    SkillsPlatforms,
    ConnectionsIntegrations,
}

impl Category {
    /// Top tab bar order.
    pub const ALL: [Category; 3] = [
        Category::GeneralAppearance,
        Category::SkillsPlatforms,
        Category::ConnectionsIntegrations,
    ];

    /// Default tab when no subpath/section/hash matches.
    pub const DEFAULT: Category = Category::GeneralAppearance;

    /// Canonical 2.8 tab id (`/settings/<id>`).
    pub fn id(self) -> &'static str {
        match self {
            Category::GeneralAppearance => "general",
            Category::SkillsPlatforms => "skills-platforms",
            Category::ConnectionsIntegrations => "connections-integrations",
        }
    }

    /// Exact canonical tab id; `None` otherwise.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|category| category.id() == id)
    }

    /// Lossless mapping from any 1.x/2.0 legacy category page id to its 2.8 tab.
    pub fn from_legacy_id(id: &str) -> Option<Self> {
        match id {
            "appearance" | "about" => Some(Category::GeneralAppearance),
            "skill-sources" | "platforms" => Some(Category::SkillsPlatforms),
            "connections" | "integrations" => Some(Category::ConnectionsIntegrations),
            _ => None,
        }
    }

    pub fn title(self) -> Key {
        match self {
            Category::GeneralAppearance => keys::settings::pages::generalAppearance::title,
            Category::SkillsPlatforms => keys::settings::pages::skillsPlatforms::title,
            Category::ConnectionsIntegrations => {
                keys::settings::pages::connectionsIntegrations::title
            }
        }
    }

    pub fn description(self) -> Key {
        match self {
            Category::GeneralAppearance => keys::settings::pages::generalAppearance::description,
            Category::SkillsPlatforms => keys::settings::pages::skillsPlatforms::description,
            Category::ConnectionsIntegrations => {
                keys::settings::pages::connectionsIntegrations::description
            }
        }
    }

    /// A canonical or 1.x/2.0 section id / anchor (`?section=` / `#...`, with or
    /// without the `-section` suffix) mapped losslessly to its 2.8 tab.
    pub fn from_legacy_section(id: &str) -> Option<Self> {
        let id = id.trim();
        let id = id.strip_prefix('#').unwrap_or(id);
        let id = id.strip_suffix("-section").unwrap_or(id);
        match id {
            "general" | "appearance" | "about" => Some(Category::GeneralAppearance),
            "skills-platforms"
            | "skill-sources"
            | "scan-directories"
            | "central-update-check-mode"
            | "platforms"
            | "custom-platforms"
            | "platform-visibility" => Some(Category::SkillsPlatforms),
            "connections-integrations"
            | "connections"
            | "remote-targets"
            | "integrations"
            | "github-pat"
            | "ai"
            | "ai-provider" => Some(Category::ConnectionsIntegrations),
            _ => None,
        }
    }

    /// Resolve a settings link: an explicit `/settings/<id>` sub-path (canonical
    /// or legacy 1.x/2.0) wins, then `?section=`, then `#hash`, else default.
    pub fn resolve(subpath: &str, section: Option<&str>, hash: Option<&str>) -> Self {
        let subpath = subpath
            .trim_start_matches('/')
            .trim_start_matches("settings")
            .trim_start_matches('/')
            .split('/')
            .next()
            .unwrap_or_default()
            .trim();
        Self::from_id(subpath)
            .or_else(|| Self::from_legacy_id(subpath))
            .or_else(|| section.and_then(Self::from_legacy_section))
            .or_else(|| hash.and_then(Self::from_legacy_section))
            .unwrap_or(Self::DEFAULT)
    }
}

/// One searchable place on the page: a standalone card, a section container
/// (collapsible expander or static section header), or a row inside a section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// Stable id: the debug selector `setting-{id}` and the search target.
    pub id: &'static str,
    pub category: Category,
    /// Owning section container id (used for search breadcrumbs & grouping),
    /// regardless of whether that section is currently collapsible.
    pub section: Option<&'static str>,
    /// Whether this entry is a collapsible expander persisted in
    /// `settings_sections_collapsed_v2`.
    pub collapsible: bool,
    pub title: Key,
    pub description: Option<Key>,
    /// Canonical setting keys and synonyms the search also matches.
    pub keywords: &'static [&'static str],
}

const fn card(
    id: &'static str,
    category: Category,
    title: Key,
    description: Option<Key>,
    keywords: &'static [&'static str],
) -> Entry {
    Entry {
        id,
        category,
        section: None,
        collapsible: false,
        title,
        description,
        keywords,
    }
}

const fn expander_card(
    id: &'static str,
    category: Category,
    title: Key,
    description: Option<Key>,
    keywords: &'static [&'static str],
) -> Entry {
    Entry {
        id,
        category,
        section: None,
        collapsible: true,
        title,
        description,
        keywords,
    }
}

/// Static (non-collapsible) section container header. Preserves search anchors
/// and child breadcrumbs without writing to `settings_sections_collapsed_v2`.
const fn section_card(
    id: &'static str,
    category: Category,
    title: Key,
    description: Option<Key>,
    keywords: &'static [&'static str],
) -> Entry {
    Entry {
        id,
        category,
        section: None,
        collapsible: false,
        title,
        description,
        keywords,
    }
}

const fn row(
    id: &'static str,
    category: Category,
    section: &'static str,
    title: Key,
    description: Option<Key>,
    keywords: &'static [&'static str],
) -> Entry {
    Entry {
        id,
        category,
        section: Some(section),
        collapsible: false,
        title,
        description,
        keywords,
    }
}

use keys::settingsPage::about as ab;
use keys::settingsPage::appearance as ap;
use Category::{ConnectionsIntegrations, GeneralAppearance, SkillsPlatforms};

/// Stable section container ids (breadcrumbs, anchors, and legacy collapsed keys).
pub mod section {
    pub const MATERIAL: &str = "appearance-material";
    pub const TYPOGRAPHY: &str = "appearance-typography";
    pub const REMOTE_TARGETS: &str = "remote-targets";
    pub const PLATFORMS: &str = "platforms";
    pub const CUSTOM_PLATFORMS: &str = "custom-platforms";
    pub const PLATFORM_VISIBILITY: &str = "platform-visibility";
    pub const GITHUB_PAT: &str = "github-pat";
    pub const AI_PROVIDER: &str = "ai-provider";
    pub const SCAN_DIRECTORIES: &str = "scan-directories";
    pub const ABOUT: &str = "about";
}

/// Collapsible expander helpers derived dynamically from `ENTRIES`
/// (`Entry::collapsible == true`), decoupled from static section ownership.
pub mod expander {
    pub use super::section::*;

    /// Every section id that currently owns a collapsible expander shell.
    pub fn all() -> impl Iterator<Item = &'static str> {
        super::ENTRIES
            .iter()
            .filter(|entry| entry.collapsible)
            .map(|entry| entry.id)
    }

    /// Whether `id` is currently a collapsible expander (persisted in
    /// `settings_sections_collapsed_v2`).
    pub fn is_collapsible(id: &str) -> bool {
        super::entry(id).is_some_and(super::Entry::is_expander)
    }
}

use section as sec;

static ENTRIES: &[Entry] = &[
    // General & Appearance
    card(
        "theme",
        GeneralAppearance,
        ap::themeTitle,
        Some(ap::themeDesc),
        &["theme", "theme_v2", "dark mode", "light mode"],
    ),
    card(
        sec::MATERIAL,
        GeneralAppearance,
        ap::materialTitle,
        Some(ap::materialDesc),
        &[
            "backdrop",
            "backdrop-status",
            "mica",
            "mica_alt",
            "solid",
            "window_material_v1",
            "high contrast",
            "transparency",
            "材质",
            "高对比度",
            "透明",
        ],
    ),
    card(
        "language",
        GeneralAppearance,
        ap::languageTitle,
        Some(ap::languageDesc),
        &["ui_language_v2", "language", "中文", "english"],
    ),
    card(
        "font-scale",
        GeneralAppearance,
        ap::scaleTitle,
        Some(ap::scaleDesc),
        &["font_scale_v1", "zoom", "font size"],
    ),
    expander_card(
        sec::TYPOGRAPHY,
        GeneralAppearance,
        ap::typographyTitle,
        Some(ap::typographyDesc),
        &["font"],
    ),
    row(
        "font-family",
        GeneralAppearance,
        sec::TYPOGRAPHY,
        ap::fontFamily,
        Some(ap::fontFamilyDesc),
        &["ui_font_v3", "ui_font_custom_v3", "font family"],
    ),
    row(
        "font-fallback",
        GeneralAppearance,
        sec::TYPOGRAPHY,
        ap::fallbackFamily,
        Some(ap::fallbackFamilyDesc),
        &["ui_font_fallback_v3", "ui_font_fallback_custom_v3"],
    ),
    section_card(
        sec::ABOUT,
        GeneralAppearance,
        ab::title,
        Some(ab::desc),
        &["about"],
    ),
    row(
        "about-version",
        GeneralAppearance,
        sec::ABOUT,
        ab::version,
        None,
        &["version"],
    ),
    row(
        "about-data-dir",
        GeneralAppearance,
        sec::ABOUT,
        ab::dataDir,
        Some(ab::dataDirDesc),
        &["database", "db.sqlite", ".skillsmanage"],
    ),
    row(
        "about-repository",
        GeneralAppearance,
        sec::ABOUT,
        ab::repository,
        Some(ab::repositoryDesc),
        &["github", "source"],
    ),
    row(
        "about-updates",
        GeneralAppearance,
        sec::ABOUT,
        ab::updates,
        Some(ab::updatesDesc),
        &["update", "updater", "release"],
    ),
    row(
        "about-onboarding",
        GeneralAppearance,
        sec::ABOUT,
        ab::onboarding,
        Some(ab::onboardingDesc),
        &["onboarding", "welcome", "introduction"],
    ),
    // Skills & Platforms
    card(
        "central-update-check-mode",
        SkillsPlatforms,
        keys::settings::centralUpdateCheckModeTitle,
        Some(keys::settings::centralUpdateCheckModeDesc),
        &["central_update_check_mode_v1", "update check"],
    ),
    expander_card(
        sec::SCAN_DIRECTORIES,
        SkillsPlatforms,
        keys::settings::scanDirs,
        Some(keys::settings::scanDirsDesc),
        &["scan", "directory", "folder"],
    ),
    row(
        "scan-add",
        SkillsPlatforms,
        sec::SCAN_DIRECTORIES,
        keys::settings::addDirectory,
        None,
        &["add directory", "project folder"],
    ),
    section_card(
        sec::PLATFORMS,
        SkillsPlatforms,
        keys::settings::pages::platforms::title,
        Some(keys::settings::pages::platforms::description),
        &["platforms", "platform", "agent"],
    ),
    Entry {
        id: sec::CUSTOM_PLATFORMS,
        category: SkillsPlatforms,
        section: Some(sec::PLATFORMS),
        collapsible: true,
        title: keys::settings::customPlatforms,
        description: Some(keys::settings::customPlatformsDesc),
        keywords: &["platform", "agent"],
    },
    row(
        "platform-add",
        SkillsPlatforms,
        sec::CUSTOM_PLATFORMS,
        keys::settings::addPlatform,
        None,
        &["custom platform", "skills directory"],
    ),
    Entry {
        id: sec::PLATFORM_VISIBILITY,
        category: SkillsPlatforms,
        section: Some(sec::PLATFORMS),
        collapsible: true,
        title: keys::settings::platformVisibility,
        description: Some(keys::settings::platformVisibilityDesc),
        keywords: &["platform_category_visibility", "hide", "show"],
    },
    row(
        "platform-filter",
        SkillsPlatforms,
        sec::PLATFORM_VISIBILITY,
        keys::settings::platformSearchLabel,
        None,
        &["universal", "coding", "lobster"],
    ),
    // Connections & Integrations
    section_card(
        sec::REMOTE_TARGETS,
        ConnectionsIntegrations,
        keys::targets::title,
        Some(keys::targets::description),
        &["ssh", "wsl", "target", "remote"],
    ),
    row(
        "target-ssh",
        ConnectionsIntegrations,
        sec::REMOTE_TARGETS,
        keys::targets::addSshTitle,
        Some(keys::targets::addSshDescription),
        &["ssh", "password", "key", "port"],
    ),
    row(
        "target-wsl",
        ConnectionsIntegrations,
        sec::REMOTE_TARGETS,
        keys::targets::addWslTitle,
        Some(keys::targets::addWslDescription),
        &["wsl", "distribution"],
    ),
    row(
        "target-sync",
        ConnectionsIntegrations,
        sec::REMOTE_TARGETS,
        keys::settings::localRemoteSync::title,
        Some(keys::settings::localRemoteSync::boundary),
        &["sync", "snapshot"],
    ),
    expander_card(
        sec::GITHUB_PAT,
        ConnectionsIntegrations,
        keys::settings::githubPatTitle,
        Some(keys::settings::githubPatDesc),
        &["github", "pat", "token"],
    ),
    row(
        "github-token",
        ConnectionsIntegrations,
        sec::GITHUB_PAT,
        keys::settings::githubPatLabel,
        None,
        &["github_pat", "access token"],
    ),
    expander_card(
        sec::AI_PROVIDER,
        ConnectionsIntegrations,
        keys::settings::aiProviderTitle,
        Some(keys::settings::aiProviderDesc),
        &["ai", "api key", "model", "provider"],
    ),
    row(
        "ai-select",
        ConnectionsIntegrations,
        sec::AI_PROVIDER,
        keys::settings::aiProviderLabel,
        None,
        &["ai_provider"],
    ),
    row(
        "ai-region",
        ConnectionsIntegrations,
        sec::AI_PROVIDER,
        keys::settings::aiRegionLabel,
        None,
        &["ai_region"],
    ),
    row(
        "ai-key",
        ConnectionsIntegrations,
        sec::AI_PROVIDER,
        keys::settings::aiApiKeyLabel,
        None,
        &["ai_api_key"],
    ),
    row(
        "ai-model",
        ConnectionsIntegrations,
        sec::AI_PROVIDER,
        keys::settings::aiModelLabel,
        None,
        &["ai_model"],
    ),
    row(
        "ai-url",
        ConnectionsIntegrations,
        sec::AI_PROVIDER,
        keys::settings::aiApiUrlLabel,
        None,
        &["ai_api_url", "ai_custom_base_url"],
    ),
    row(
        "ai-protocol",
        ConnectionsIntegrations,
        sec::AI_PROVIDER,
        keys::settings::aiProtocolLabel,
        None,
        &["ai_protocol"],
    ),
    row(
        "ai-pace",
        ConnectionsIntegrations,
        sec::AI_PROVIDER,
        keys::settings::aiTagRateTitle,
        Some(keys::settings::aiTagRateDesc),
        &[
            "ai_tag_interval_ms",
            "ai_tag_concurrency",
            "ai_tag_stop_on_rate_limit",
        ],
    ),
];

/// Normalize legacy material row IDs onto the flattened single card.
pub fn canonical_id(id: &str) -> &str {
    match id {
        "backdrop" | "backdrop-status" => sec::MATERIAL,
        other => other,
    }
}

/// Every entry, in page order.
pub fn entries() -> &'static [Entry] {
    ENTRIES
}

/// The entry with `id` (resolving legacy aliases via [`canonical_id`]).
pub fn entry(id: &str) -> Option<&'static Entry> {
    let id = canonical_id(id);
    ENTRIES.iter().find(|entry| entry.id == id)
}

impl Entry {
    /// Whether this entry is a collapsible expander header (persisted in
    /// `settings_sections_collapsed_v2`).
    pub fn is_expander(&self) -> bool {
        self.collapsible
    }

    /// Owning section entry for search breadcrumbs, whether collapsible or not.
    pub fn owning_section(&self) -> Option<&'static Entry> {
        self.section.and_then(entry)
    }

    /// Owning collapsible expander id to expand on search jump, or `None` when
    /// the entry is standalone or belongs to a non-collapsible section.
    pub fn collapsible_owner(&self) -> Option<&'static str> {
        self.section
            .filter(|id| entry(id).is_some_and(Entry::is_expander))
    }
}

impl Category {
    /// The collapsible expander ids on this category's tab, in order.
    pub fn expanders(self) -> impl Iterator<Item = &'static str> {
        ENTRIES
            .iter()
            .filter(move |entry| entry.category == self && entry.is_expander())
            .map(|entry| entry.id)
    }
}
