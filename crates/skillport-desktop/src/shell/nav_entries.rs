//! Label, icon and automation id of every fixed navigation entry. Each entry
//! has its own icon (`DESIGN.md`: never reuse one icon for two entries;
//! Obsidian no longer borrows the Central icon).

use gpui::SharedString;

use super::route::{NavGroup, Route};
use crate::i18n::{keys, t};
use crate::ui::KubaiIcon;

/// The Kubai `line` icon of a fixed entry; `None` for routes that are not sidebar entries.
pub fn route_icon(route: &Route) -> Option<KubaiIcon> {
    Some(match route {
        Route::Dashboard => KubaiIcon::LayoutDashboard,
        Route::Central => KubaiIcon::Blocks,
        Route::Collections => KubaiIcon::Layers,
        Route::Marketplace => KubaiIcon::Store,
        Route::SkillsCli => KubaiIcon::Terminal,
        Route::Obsidian | Route::Vault(_) => KubaiIcon::Gem,
        Route::Rules => KubaiIcon::FileText,
        Route::Usage => KubaiIcon::ChartColumn,
        Route::SkillAudit => KubaiIcon::Stethoscope,
        Route::OperationLogs => KubaiIcon::Scroll,
        Route::Settings => KubaiIcon::Settings,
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
        Route::SkillAudit => t(keys::nav::skillAudit),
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
    use crate::ui::{semantic_icons, AppAssets, KubaiVariant};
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
        let icons: Vec<KubaiIcon> = entries()
            .iter()
            .map(|route| route_icon(route).expect("fixed entries have kubai icons"))
            .collect();
        let unique: HashSet<_> = icons.iter().copied().collect();
        assert_eq!(unique.len(), entries().len(), "kubai icons are unique");
        for icon in icons {
            for variant in [KubaiVariant::Outline, KubaiVariant::LineDuo] {
                let path = icon.path(variant);
                assert!(
                    matches!(AppAssets.load(path), Ok(Some(_))),
                    "{path} is not served by AppAssets"
                );
            }
        }
    }

    #[test]
    fn automation_ids_are_unique() {
        let ids: HashSet<_> = entries().iter().map(automation_id).collect();
        assert_eq!(ids.len(), entries().len());
    }

    #[test]
    fn global_sidebar_and_central_smart_view_icons_are_unique_and_served() {
        let mut all_icons = HashSet::new();
        let fixed_entries = entries();
        for route in &fixed_entries {
            let icon = route_icon(route).expect("fixed global route has kubai icon");
            for variant in [KubaiVariant::Outline, KubaiVariant::LineDuo] {
                let path = icon.path(variant);
                assert!(
                    matches!(AppAssets.load(path), Ok(Some(_))),
                    "global nav kubai icon {path} is not served"
                );
            }
            assert!(
                all_icons.insert(icon),
                "duplicate icon across global sidebar: {icon:?}"
            );
        }
        for icon in semantic_icons::CENTRAL_SMART_ICONS {
            let path = icon.path(KubaiVariant::Outline);
            assert!(
                matches!(AppAssets.load(path), Ok(Some(_))),
                "smart view kubai icon {path} is not served"
            );
            assert!(
                all_icons.insert(icon),
                "cross-region icon collision between global sidebar and Central Smart views: {icon:?}"
            );
        }
        assert_eq!(
            all_icons.len(),
            fixed_entries.len() + semantic_icons::CENTRAL_SMART_ICONS.len()
        );
    }
}
