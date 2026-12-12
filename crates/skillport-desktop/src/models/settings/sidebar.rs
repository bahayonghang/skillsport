//! The 2.0 sidebar layout keys (Interface category in the core policy). 1.x
//! kept its sections and sort in renderer `localStorage`
//! (`sidebar.workspaceSections.v1`), which the 2.0 shell cannot read, so the
//! defaults below are the 1.x defaults (both sections open, sort by name).

use skillport_core::services::settings::policy::{
    parse_sidebar_width, SIDEBAR_COLLAPSED_V2_KEY, SIDEBAR_HIDE_EMPTY_PLATFORMS_V2_KEY,
    SIDEBAR_PLATFORMS_OPEN_V2_KEY, SIDEBAR_PROJECTS_OPEN_V2_KEY, SIDEBAR_PROJECT_SORT_V2_KEY,
    SIDEBAR_WIDTH_MAX, SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_V2_KEY,
};

use crate::views::project_order::ProjectSort;

pub const SIDEBAR_WIDTH_KEY: &str = SIDEBAR_WIDTH_V2_KEY;
pub const SIDEBAR_COLLAPSED_KEY: &str = SIDEBAR_COLLAPSED_V2_KEY;
pub const SIDEBAR_PLATFORMS_OPEN_KEY: &str = SIDEBAR_PLATFORMS_OPEN_V2_KEY;
pub const SIDEBAR_PROJECTS_OPEN_KEY: &str = SIDEBAR_PROJECTS_OPEN_V2_KEY;
pub const SIDEBAR_HIDE_EMPTY_KEY: &str = SIDEBAR_HIDE_EMPTY_PLATFORMS_V2_KEY;
pub const SIDEBAR_PROJECT_SORT_KEY: &str = SIDEBAR_PROJECT_SORT_V2_KEY;

/// The default expanded width (`tokens::size::SIDEBAR_W`).
pub const DEFAULT_SIDEBAR_WIDTH: u16 = 232;

/// A collapsible sidebar section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SidebarSection {
    Platforms,
    Projects,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SidebarPrefs {
    /// Expanded width in px, `200..=320`.
    pub width: u16,
    /// Collapsed to the icon rail by the user (`Ctrl+B`).
    pub collapsed: bool,
    pub platforms_open: bool,
    pub projects_open: bool,
    pub hide_empty_platforms: bool,
    pub project_sort: ProjectSort,
}

impl Default for SidebarPrefs {
    fn default() -> Self {
        Self {
            width: DEFAULT_SIDEBAR_WIDTH,
            collapsed: false,
            platforms_open: true,
            projects_open: true,
            hide_empty_platforms: false,
            project_sort: ProjectSort::Name,
        }
    }
}

impl SidebarPrefs {
    pub const READ_KEYS: [&'static str; 6] = [
        SIDEBAR_WIDTH_KEY,
        SIDEBAR_COLLAPSED_KEY,
        SIDEBAR_PLATFORMS_OPEN_KEY,
        SIDEBAR_PROJECTS_OPEN_KEY,
        SIDEBAR_HIDE_EMPTY_KEY,
        SIDEBAR_PROJECT_SORT_KEY,
    ];

    /// A missing or illegal value gives that key's default only.
    pub fn from_settings<'a>(get: &impl Fn(&str) -> Option<&'a str>) -> Self {
        let defaults = Self::default();
        let flag = |key, default| match get(key) {
            Some("true") => true,
            Some("false") => false,
            _ => default,
        };
        Self {
            width: get(SIDEBAR_WIDTH_KEY)
                .and_then(parse_sidebar_width)
                .unwrap_or(defaults.width),
            collapsed: flag(SIDEBAR_COLLAPSED_KEY, defaults.collapsed),
            platforms_open: flag(SIDEBAR_PLATFORMS_OPEN_KEY, defaults.platforms_open),
            projects_open: flag(SIDEBAR_PROJECTS_OPEN_KEY, defaults.projects_open),
            hide_empty_platforms: flag(SIDEBAR_HIDE_EMPTY_KEY, defaults.hide_empty_platforms),
            project_sort: get(SIDEBAR_PROJECT_SORT_KEY)
                .and_then(ProjectSort::from_setting)
                .unwrap_or(defaults.project_sort),
        }
    }

    pub fn is_open(&self, section: SidebarSection) -> bool {
        match section {
            SidebarSection::Platforms => self.platforms_open,
            SidebarSection::Projects => self.projects_open,
        }
    }
}

/// Clamp a dragged or keyed width into `200..=320`.
pub fn clamp_sidebar_width(width: f32) -> u16 {
    if width.is_nan() {
        return DEFAULT_SIDEBAR_WIDTH;
    }
    let clamped = width
        .round()
        .clamp(f32::from(SIDEBAR_WIDTH_MIN), f32::from(SIDEBAR_WIDTH_MAX));
    // In range by the clamp above.
    clamped as u16
}

pub fn section_key(section: SidebarSection) -> &'static str {
    match section {
        SidebarSection::Platforms => SIDEBAR_PLATFORMS_OPEN_KEY,
        SidebarSection::Projects => SIDEBAR_PROJECTS_OPEN_KEY,
    }
}
