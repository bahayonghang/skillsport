//! Categories and the searchable entry catalog.
//!
//! Ids are stable: expander ids are the keys of
//! `settings_sections_collapsed_v2`, and the 1.x ones keep their 1.x
//! kebab-case spelling (`github-pat`, `ai-provider`, ...) so a rollback keeps
//! the collapsed state (spec §6.2).

use crate::i18n::{keys, Key};

/// One category of the left rail (1.x `SettingsPageId`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Appearance,
    Connections,
    Platforms,
    Integrations,
    SkillSources,
    About,
}

impl Category {
    /// Rail order (1.x `SETTINGS_PAGES`).
    pub const ALL: [Category; 6] = [
        Category::Appearance,
        Category::Connections,
        Category::Platforms,
        Category::Integrations,
        Category::SkillSources,
        Category::About,
    ];

    /// 1.x `DEFAULT_SETTINGS_PAGE_ID`.
    pub const DEFAULT: Category = Category::Appearance;

    /// The 1.x page id (`/settings/<id>`).
    pub fn id(self) -> &'static str {
        match self {
            Category::Appearance => "appearance",
            Category::Connections => "connections",
            Category::Platforms => "platforms",
            Category::Integrations => "integrations",
            Category::SkillSources => "skill-sources",
            Category::About => "about",
        }
    }

    /// Exact 1.x page id; `None` otherwise (1.x `isSettingsPageId`).
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|category| category.id() == id)
    }

    pub fn title(self) -> Key {
        match self {
            Category::Appearance => keys::settings::pages::appearance::title,
            Category::Connections => keys::settings::pages::connections::title,
            Category::Platforms => keys::settings::pages::platforms::title,
            Category::Integrations => keys::settings::pages::integrations::title,
            Category::SkillSources => keys::settings::pages::skillSources::title,
            Category::About => keys::settings::pages::about::title,
        }
    }

    pub fn description(self) -> Key {
        match self {
            Category::Appearance => keys::settings::pages::appearance::description,
            Category::Connections => keys::settings::pages::connections::description,
            Category::Platforms => keys::settings::pages::platforms::description,
            Category::Integrations => keys::settings::pages::integrations::description,
            Category::SkillSources => keys::settings::pages::skillSources::description,
            Category::About => keys::settings::pages::about::description,
        }
    }

    /// A 1.x section id or anchor (`?section=` / `#...`, with or without the
    /// `-section` suffix) mapped to its category (1.x `LEGACY_SECTION_TO_PAGE`).
    pub fn from_legacy_section(id: &str) -> Option<Self> {
        let id = id.trim();
        let id = id.strip_prefix('#').unwrap_or(id);
        let id = id.strip_suffix("-section").unwrap_or(id);
        match id {
            "appearance" => Some(Category::Appearance),
            "remote-targets" => Some(Category::Connections),
            "custom-platforms" | "platform-visibility" | "platforms" => Some(Category::Platforms),
            "github-pat" | "ai" | "ai-provider" => Some(Category::Integrations),
            "scan-directories" | "central-update-check-mode" | "skill-sources" => {
                Some(Category::SkillSources)
            }
            "about" => Some(Category::About),
            _ => None,
        }
    }

    /// 1.x `resolveSettingsPageId`: a `/settings/<id>` sub-path wins, then a
    /// legacy `section` value, then a legacy hash; otherwise the default.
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
            .or_else(|| section.and_then(Self::from_legacy_section))
            .or_else(|| hash.and_then(Self::from_legacy_section))
            .unwrap_or(Self::DEFAULT)
    }
}

/// One searchable place on the page: a standalone card, an expander header
/// (`expander == None`, `id` is the expander id) or a row inside an expander.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// Stable id: the debug selector `setting-{id}` and the search target.
    pub id: &'static str,
    pub category: Category,
    /// The owning expander, for rows inside one.
    pub expander: Option<&'static str>,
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
        expander: None,
        title,
        description,
        keywords,
    }
}

const fn row(
    id: &'static str,
    category: Category,
    expander: &'static str,
    title: Key,
    description: Option<Key>,
    keywords: &'static [&'static str],
) -> Entry {
    Entry {
        id,
        category,
        expander: Some(expander),
        title,
        description,
        keywords,
    }
}

use keys::settingsPage::about as ab;
use keys::settingsPage::appearance as ap;
use Category::{About, Appearance, Connections, Integrations, Platforms, SkillSources};

/// Expander ids (the `settings_sections_collapsed_v2` keys).
pub mod expander {
    pub const MATERIAL: &str = "appearance-material";
    pub const TYPOGRAPHY: &str = "appearance-typography";
    pub const REMOTE_TARGETS: &str = "remote-targets";
    pub const CUSTOM_PLATFORMS: &str = "custom-platforms";
    pub const PLATFORM_VISIBILITY: &str = "platform-visibility";
    pub const GITHUB_PAT: &str = "github-pat";
    pub const AI_PROVIDER: &str = "ai-provider";
    pub const SCAN_DIRECTORIES: &str = "scan-directories";
    pub const ABOUT: &str = "about";

    pub const ALL: [&str; 9] = [
        MATERIAL,
        TYPOGRAPHY,
        REMOTE_TARGETS,
        CUSTOM_PLATFORMS,
        PLATFORM_VISIBILITY,
        GITHUB_PAT,
        AI_PROVIDER,
        SCAN_DIRECTORIES,
        ABOUT,
    ];
}

use expander as ex;

static ENTRIES: &[Entry] = &[
    // Appearance
    card(
        "theme",
        Appearance,
        ap::themeTitle,
        Some(ap::themeDesc),
        &["theme", "theme_v2", "dark mode", "light mode"],
    ),
    card(
        ex::MATERIAL,
        Appearance,
        ap::materialTitle,
        Some(ap::materialDesc),
        &["backdrop"],
    ),
    row(
        "backdrop",
        Appearance,
        ex::MATERIAL,
        ap::materialChoice,
        Some(ap::materialChoiceDesc),
        &[
            "backdrop",
            "mica",
            "mica_alt",
            "solid",
            "window_material_v1",
        ],
    ),
    row(
        "backdrop-status",
        Appearance,
        ex::MATERIAL,
        ap::materialStatus,
        None,
        &["high contrast", "transparency"],
    ),
    card(
        "language",
        Appearance,
        ap::languageTitle,
        Some(ap::languageDesc),
        &["ui_language_v2", "language", "中文", "english"],
    ),
    card(
        "font-scale",
        Appearance,
        ap::scaleTitle,
        Some(ap::scaleDesc),
        &["font_scale_v1", "zoom", "font size"],
    ),
    card(
        ex::TYPOGRAPHY,
        Appearance,
        ap::typographyTitle,
        Some(ap::typographyDesc),
        &["font"],
    ),
    row(
        "font-family",
        Appearance,
        ex::TYPOGRAPHY,
        ap::fontFamily,
        Some(ap::fontFamilyDesc),
        &["ui_font_v3", "ui_font_custom_v3", "font family"],
    ),
    row(
        "font-fallback",
        Appearance,
        ex::TYPOGRAPHY,
        ap::fallbackFamily,
        Some(ap::fallbackFamilyDesc),
        &["ui_font_fallback_v3", "ui_font_fallback_custom_v3"],
    ),
    // Connections
    card(
        ex::REMOTE_TARGETS,
        Connections,
        keys::targets::title,
        Some(keys::targets::description),
        &["ssh", "wsl", "target", "remote"],
    ),
    row(
        "target-ssh",
        Connections,
        ex::REMOTE_TARGETS,
        keys::targets::addSshTitle,
        Some(keys::targets::addSshDescription),
        &["ssh", "password", "key", "port"],
    ),
    row(
        "target-wsl",
        Connections,
        ex::REMOTE_TARGETS,
        keys::targets::addWslTitle,
        Some(keys::targets::addWslDescription),
        &["wsl", "distribution"],
    ),
    row(
        "target-sync",
        Connections,
        ex::REMOTE_TARGETS,
        keys::settings::localRemoteSync::title,
        Some(keys::settings::localRemoteSync::boundary),
        &["sync", "snapshot"],
    ),
    // Platforms
    card(
        ex::CUSTOM_PLATFORMS,
        Platforms,
        keys::settings::customPlatforms,
        Some(keys::settings::customPlatformsDesc),
        &["platform", "agent"],
    ),
    row(
        "platform-add",
        Platforms,
        ex::CUSTOM_PLATFORMS,
        keys::settings::addPlatform,
        None,
        &["custom platform", "skills directory"],
    ),
    card(
        ex::PLATFORM_VISIBILITY,
        Platforms,
        keys::settings::platformVisibility,
        Some(keys::settings::platformVisibilityDesc),
        &["platform_category_visibility", "hide", "show"],
    ),
    row(
        "platform-filter",
        Platforms,
        ex::PLATFORM_VISIBILITY,
        keys::settings::platformSearchLabel,
        None,
        &["universal", "coding", "lobster"],
    ),
    // Integrations
    card(
        ex::GITHUB_PAT,
        Integrations,
        keys::settings::githubPatTitle,
        Some(keys::settings::githubPatDesc),
        &["github", "pat", "token"],
    ),
    row(
        "github-token",
        Integrations,
        ex::GITHUB_PAT,
        keys::settings::githubPatLabel,
        None,
        &["github_pat", "access token"],
    ),
    card(
        ex::AI_PROVIDER,
        Integrations,
        keys::settings::aiProviderTitle,
        Some(keys::settings::aiProviderDesc),
        &["ai", "api key", "model", "provider"],
    ),
    row(
        "ai-select",
        Integrations,
        ex::AI_PROVIDER,
        keys::settings::aiProviderLabel,
        None,
        &["ai_provider"],
    ),
    row(
        "ai-region",
        Integrations,
        ex::AI_PROVIDER,
        keys::settings::aiRegionLabel,
        None,
        &["ai_region"],
    ),
    row(
        "ai-key",
        Integrations,
        ex::AI_PROVIDER,
        keys::settings::aiApiKeyLabel,
        None,
        &["ai_api_key"],
    ),
    row(
        "ai-model",
        Integrations,
        ex::AI_PROVIDER,
        keys::settings::aiModelLabel,
        None,
        &["ai_model"],
    ),
    row(
        "ai-url",
        Integrations,
        ex::AI_PROVIDER,
        keys::settings::aiApiUrlLabel,
        None,
        &["ai_api_url", "ai_custom_base_url"],
    ),
    row(
        "ai-protocol",
        Integrations,
        ex::AI_PROVIDER,
        keys::settings::aiProtocolLabel,
        None,
        &["ai_protocol"],
    ),
    row(
        "ai-pace",
        Integrations,
        ex::AI_PROVIDER,
        keys::settings::aiTagRateTitle,
        Some(keys::settings::aiTagRateDesc),
        &[
            "ai_tag_interval_ms",
            "ai_tag_concurrency",
            "ai_tag_stop_on_rate_limit",
        ],
    ),
    // Skill sources
    card(
        "central-update-check-mode",
        SkillSources,
        keys::settings::centralUpdateCheckModeTitle,
        Some(keys::settings::centralUpdateCheckModeDesc),
        &["central_update_check_mode_v1", "update check"],
    ),
    card(
        ex::SCAN_DIRECTORIES,
        SkillSources,
        keys::settings::scanDirs,
        Some(keys::settings::scanDirsDesc),
        &["scan", "directory", "folder"],
    ),
    row(
        "scan-add",
        SkillSources,
        ex::SCAN_DIRECTORIES,
        keys::settings::addDirectory,
        None,
        &["add directory", "project folder"],
    ),
    // About
    card(ex::ABOUT, About, ab::title, Some(ab::desc), &["about"]),
    row(
        "about-version",
        About,
        ex::ABOUT,
        ab::version,
        None,
        &["version"],
    ),
    row(
        "about-data-dir",
        About,
        ex::ABOUT,
        ab::dataDir,
        Some(ab::dataDirDesc),
        &["database", "db.sqlite", ".skillsmanage"],
    ),
    row(
        "about-repository",
        About,
        ex::ABOUT,
        ab::repository,
        Some(ab::repositoryDesc),
        &["github", "source"],
    ),
    row(
        "about-updates",
        About,
        ex::ABOUT,
        ab::updates,
        Some(ab::updatesDesc),
        &["update", "updater", "release"],
    ),
    row(
        "about-onboarding",
        About,
        ex::ABOUT,
        ab::onboarding,
        Some(ab::onboardingDesc),
        &["onboarding", "welcome", "introduction"],
    ),
];

/// Every entry, in page order.
pub fn entries() -> &'static [Entry] {
    ENTRIES
}

/// The entry with `id`.
pub fn entry(id: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|entry| entry.id == id)
}

impl Entry {
    /// An expander header (its id is a `settings_sections_collapsed_v2` key).
    pub fn is_expander(&self) -> bool {
        expander::ALL.contains(&self.id)
    }
}

impl Category {
    /// The expander ids on this category's page, in order.
    pub fn expanders(self) -> impl Iterator<Item = &'static str> {
        ENTRIES
            .iter()
            .filter(move |entry| entry.category == self && entry.is_expander())
            .map(|entry| entry.id)
    }
}
