//! Label, icon and automation id of every fixed navigation entry. Each entry
//! has its own icon (`DESIGN.md`: never reuse one icon for two entries;
//! Obsidian no longer borrows the Central icon).

use gpui::SharedString;

use super::route::{NavGroup, Route};
use crate::i18n::{keys, t};
use crate::ui::{Glyph, IconName};

/// The icon of a fixed entry; `None` for routes that are not sidebar entries.
pub fn route_glyph(route: &Route) -> Option<Glyph> {
    Some(match route {
        Route::Dashboard => IconName::LayoutDashboard.into(),
        Route::Central => Glyph::Blocks,
        Route::Collections => Glyph::Layers,
        Route::Marketplace => Glyph::Store,
        Route::SkillsCli => Glyph::Terminal,
        Route::Obsidian | Route::Vault(_) => Glyph::Gem,
        Route::Rules => IconName::FileText.into(),
        Route::Usage => Glyph::ChartColumn,
        Route::OperationLogs => Glyph::ScrollText,
        Route::Settings => IconName::Settings.into(),
        Route::Platform(_) | Route::Projects | Route::Project(_) | Route::Skill(_) => return None,
    })
}

/// The page title / sidebar label. Platform and project names come from
/// their models, so those routes fall back to the section titles here.
pub fn route_title(route: &Route) -> SharedString {
    match route {
        Route::Dashboard => t(keys::sidebar::dashboard),
        Route::Central => t(keys::sidebar::centralSkills),
        Route::Skill(_) => t(keys::detail::preview),
        Route::Collections => t(keys::sidebar::collections),
        Route::Marketplace => t(keys::marketplace::title),
        Route::SkillsCli => t(keys::sidebar::skillsCli),
        Route::Obsidian | Route::Vault(_) => t(keys::sidebar::obsidian),
        Route::Rules => t(keys::sidebar::rules),
        Route::Usage => t(keys::sidebar::skillUsage),
        Route::OperationLogs => t(keys::logs::title),
        Route::Settings => t(keys::sidebar::settings),
        Route::Platform(_) => t(keys::shell::platforms),
        Route::Projects | Route::Project(_) => t(keys::sidebar::projects),
    }
}

pub fn group_title(group: NavGroup) -> SharedString {
    match group {
        NavGroup::Library => t(keys::shell::groupLibrary),
        NavGroup::Sources => t(keys::shell::groupSources),
        NavGroup::Insights => t(keys::shell::groupInsights),
    }
}

/// UIA `AutomationId` of a fixed entry: `nav-<slug>`.
pub fn automation_id(route: &Route) -> SharedString {
    SharedString::from(format!("nav-{}", route.slug()))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::ui::{semantic_icons, AppAssets, SHELL_GLYPHS};
    use gpui::AssetSource as _;

    fn entries() -> Vec<Route> {
        NavGroup::ALL
            .iter()
            .flat_map(|group| group.routes().iter().cloned())
            .chain([Route::Settings])
            .collect()
    }

    #[test]
    fn every_entry_has_its_own_served_icon() {
        let glyphs: Vec<Glyph> = entries()
            .iter()
            .map(|route| route_glyph(route).expect("fixed entries have icons"))
            .collect();
        let paths: HashSet<_> = glyphs.iter().map(|glyph| glyph.path()).collect();
        assert_eq!(paths.len(), entries().len(), "icons are unique");
        let defaults: HashSet<_> = [
            IconName::LayoutDashboard,
            IconName::FileText,
            IconName::Settings,
        ]
        .into_iter()
        .map(|icon| Glyph::from(icon).path())
        .collect();
        for glyph in glyphs {
            let path = glyph.path();
            assert!(
                defaults.contains(&path) || SHELL_GLYPHS.iter().any(|g| g.path() == path),
                "{path} is not served by AppAssets"
            );
        }
    }

    #[test]
    fn automation_ids_are_unique() {
        let ids: HashSet<_> = entries().iter().map(automation_id).collect();
        assert_eq!(ids.len(), entries().len());
    }

    #[test]
    fn global_sidebar_and_central_smart_view_icons_are_unique_and_served() {
        let mut all_paths = HashSet::new();
        let fixed_entries = entries();
        for route in &fixed_entries {
            let path = route_glyph(route)
                .expect("fixed global route has icon")
                .path();
            assert!(
                matches!(AppAssets.load(path.as_ref()), Ok(Some(_))),
                "global nav glyph {path} is not served"
            );
            assert!(
                all_paths.insert(path.clone()),
                "duplicate icon across global sidebar: {path}"
            );
        }
        for glyph in semantic_icons::CENTRAL_SMART_GLYPHS {
            let path = glyph.path();
            assert!(
                matches!(AppAssets.load(path.as_ref()), Ok(Some(_))),
                "smart view glyph {path} is not served"
            );
            assert!(
                all_paths.insert(path.clone()),
                "cross-region icon collision between global sidebar and Central Smart views: {path}"
            );
        }
        assert_eq!(
            all_paths.len(),
            fixed_entries.len() + semantic_icons::CENTRAL_SMART_GLYPHS.len()
        );
    }
}
