//! The sidebar (`DESIGN.md` "Sidebar" 信息架构): Library / Sources / Insights
//! groups, the collapsible Platforms and Projects sections, Settings pinned
//! at the bottom. Drawn by [`AppShell`]; the state lives in the models and
//! in `SettingsModel::sidebar`.

use gpui::{
    AnyElement, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _,
};

use super::app_shell::AppShell;
use super::ballast::{resolve_ballast, BallastInput, BallastTarget};
use super::layout::{scroll_layout, SidebarMode, SidebarScrollLayout};
use super::nav_entries::{automation_id, group_title, route_icon, route_title};
use super::route::{NavGroup, Route};
use crate::i18n::{format_backend_error, keys, t, t_with};
use crate::models::platforms::{PlatformModel, PlatformPhase};
use crate::models::projects::ProjectsPhase;
use crate::models::settings::{SettingsModel, SidebarSection};
use crate::models::target::Reachability;
use crate::theme;
use crate::theme::tokens::{size, spacing, Tint};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{
    semantic_icons, BallastBar, GroupLabel, IconName, KubaiIcon, MenuItem, NavIcon, NavRow,
    SectionHeader, Skeleton,
};
use crate::views::platform_targets::{monogram, sidebar_targets, PlatformTarget};
use crate::views::project_order::{sort_projects, ProjectSort};

/// Normalize passive inventory counts before passing them to [`NavRow`]:
/// `Some(0)` becomes `None` so neither the expanded count column nor the 52 px
/// rail tooltip / accessible name renders a noisy zero (e.g. `Collections (0)`).
pub(crate) fn visible_inventory_count(count: Option<usize>) -> Option<usize> {
    count.filter(|&n| n > 0)
}

/// 1 px divider separating fixed Zone 2 primary nav from dynamic Zone 3 lists.
fn zone_divider(color: Tint) -> AnyElement {
    gpui::div()
        .id("sidebar-zone-divider")
        .debug_selector(|| "sidebar-zone-divider".into())
        .w_full()
        .h(size::HAIRLINE)
        .flex_shrink_0()
        .bg(color)
        .into_any_element()
}

/// Locked bidirectional sort icon for the Projects section trigger.
pub(crate) fn projects_sort_icon() -> KubaiIcon {
    semantic_icons::PROJECTS_SORT
}

fn group_selector(group: NavGroup) -> &'static str {
    match group {
        NavGroup::Library => "sidebar-group-library",
        NavGroup::Sources => "sidebar-group-sources",
        NavGroup::Insights => "sidebar-group-insights",
    }
}

/// Skeleton rows while a section loads for the first time.
const SKELETON_ROWS: usize = 3;

fn skeleton_block(id: &'static str) -> AnyElement {
    gpui::div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .flex_col()
        .gap(spacing::XS)
        .px(spacing::ROW_X)
        .children((0..SKELETON_ROWS).map(|_| Skeleton::new(size::NAV_ROW).w(gpui::relative(1.))))
        .into_any_element()
}

fn note(id: SharedString, text: SharedString, cx: &gpui::App) -> AnyElement {
    let selector = id.to_string();
    gpui::div()
        .id(id)
        .debug_selector(move || selector)
        .px(spacing::ROW_X)
        .py(spacing::XS)
        .text_role(TextRole::Meta)
        .text_color(theme::tokens(cx).muted)
        .child(text)
        .into_any_element()
}

fn section_toggle_label(open: bool, name: &SharedString) -> SharedString {
    let key = if open {
        keys::sidebar::collapseSection
    } else {
        keys::sidebar::expandSection
    };
    t_with(key, &[("name", name.as_ref())])
}

impl AppShell {
    fn nav_row(
        &self,
        route: Route,
        rail: bool,
        count: Option<usize>,
        cx: &mut Context<Self>,
    ) -> NavRow {
        let selected = self.history.current() == &route
            || matches!(
                (self.history.current(), &route),
                (Route::Vault(_), Route::Obsidian)
            );
        let icon = match route_icon(&route) {
            Some(icon) => NavIcon::Kubai(icon),
            None => NavIcon::Glyph(IconName::Folder.into()),
        };
        let shell = cx.entity();
        let target = route.clone();
        NavRow::new(
            SharedString::from(format!("nav-row-{}", route.slug())),
            route_title(&route),
            icon,
        )
        .automation_id(automation_id(&route))
        .count(visible_inventory_count(count))
        .selected(selected)
        .rail(rail)
        .on_click(move |_, _, cx| shell.update(cx, |shell, cx| shell.navigate(target.clone(), cx)))
    }

    /// Central / Collections counts, shown only while the active target's
    /// data is live (1.x `sshLibraryIsLive`).
    fn library_counts_live(&self, cx: &gpui::App) -> bool {
        let state = self.target.read(cx).state();
        state.is_resolved()
            && !matches!(state.reachability(), Reachability::Unreachable(id) | Reachability::Checking(id) if *id == state.active().id)
    }

    fn render_groups(&self, rail: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let live = self.library_counts_live(cx);
        let platforms = self.platforms.read(cx);
        let central = live.then(|| platforms.central_count()).flatten();
        let collections = live.then(|| platforms.collection_count()).flatten();
        NavGroup::ALL
            .iter()
            .map(|&group| {
                let rows: Vec<AnyElement> = group
                    .routes()
                    .iter()
                    .map(|route| {
                        let count = match route {
                            Route::Central => central,
                            Route::Collections => collections,
                            _ => None,
                        };
                        self.nav_row(route.clone(), rail, count, cx)
                            .into_any_element()
                    })
                    .collect();
                let selector = group_selector(group);
                gpui::div()
                    .debug_selector(move || selector.into())
                    .flex()
                    .flex_col()
                    .gap(spacing::XS)
                    .when_not(rail, |div| div.child(GroupLabel::new(group_title(group))))
                    .children(rows)
                    .into_any_element()
            })
            .collect()
    }

    fn platform_row(
        &self,
        target: PlatformTarget,
        rail: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = target
            .name
            .clone()
            .map(SharedString::from)
            .unwrap_or_else(|| t(keys::platformTargets::universalShortLabel));
        let route = Route::Platform(SharedString::from(target.id.clone()));
        let selected = self.history.current() == &route;
        let shell = cx.entity();
        let id = SharedString::from(format!("platform-{}", target.id));
        NavRow::new(
            id.clone(),
            name.clone(),
            NavIcon::Platform(target.id.into()),
        )
        .automation_id(id)
        .count(visible_inventory_count(target.count))
        .selected(selected)
        .rail(rail)
        .on_click(move |_, _, cx| shell.update(cx, |shell, cx| shell.navigate(route.clone(), cx)))
        .into_any_element()
    }

    fn platforms_menu(
        platforms: &Entity<PlatformModel>,
        settings: &Entity<SettingsModel>,
        hide: bool,
    ) -> AnyElement {
        let (settings, platforms) = (settings.clone(), platforms.clone());
        let label = t(keys::shell::platformOptions);
        let menu = SectionHeader::glyph_menu(
            "platforms-menu",
            "platforms-options",
            KubaiIcon::MoreHorizontal,
            label,
            vec![
                MenuItem::new(
                    "platforms-hide-empty",
                    t(keys::shell::hideEmptyPlatforms),
                    move |_, cx| {
                        settings.update(cx, |settings, cx| {
                            settings.set_hide_empty_platforms(!hide, cx)
                        })
                    },
                )
                .checked(hide),
                MenuItem::new(
                    "platforms-rescan",
                    t(keys::shell::rescanPlatforms),
                    move |_, cx| platforms.update(cx, |model, cx| model.rescan(cx)),
                )
                .icon(IconName::RefreshCw),
            ],
        );
        gpui::div()
            .debug_selector(|| "platforms-options".into())
            .child(menu)
            .into_any_element()
    }

    fn render_platforms(&self, rail: bool, cx: &mut Context<Self>) -> AnyElement {
        let prefs = *self.settings.read(cx).sidebar();
        let open = prefs.platforms_open;
        let name = t(keys::shell::platforms);
        let platforms = self.platforms.read(cx);
        let phase = platforms.phase().clone();
        let refreshing = phase == PlatformPhase::Ready && platforms.is_refreshing();
        let targets = sidebar_targets(
            platforms.agents(),
            platforms.visibility(),
            platforms.counts(),
            prefs.hide_empty_platforms,
        );
        let settings = self.settings.clone();
        let mut section = gpui::div()
            .id("sidebar-platforms")
            .debug_selector(|| "sidebar-platforms".into())
            .role(Role::Group)
            .aria_label(name.clone())
            .flex()
            .flex_col()
            .gap(spacing::XS);
        if !rail {
            section = section.child(
                SectionHeader::new(
                    "platforms-toggle",
                    name.clone(),
                    section_toggle_label(open, &name),
                    open,
                )
                .automation_id("platforms-toggle")
                .busy(refreshing)
                .on_toggle(move |_, _, cx| {
                    settings.update(cx, |settings, cx| {
                        settings.set_sidebar_section_open(SidebarSection::Platforms, !open, cx)
                    })
                })
                .trailing(Self::platforms_menu(
                    &self.platforms,
                    &self.settings,
                    prefs.hide_empty_platforms,
                )),
            );
        }
        if !open {
            return section.into_any_element();
        }
        let body: Vec<AnyElement> = match phase {
            PlatformPhase::Loading => vec![skeleton_block("platforms-loading")],
            PlatformPhase::Failed(error) if !rail => {
                vec![note(
                    "platforms-error".into(),
                    format_backend_error(&error),
                    cx,
                )]
            }
            PlatformPhase::Failed(_) => Vec::new(),
            PlatformPhase::Ready if targets.is_empty() && !rail => {
                vec![note(
                    "platforms-empty".into(),
                    t(keys::sidebar::noPlatforms),
                    cx,
                )]
            }
            PlatformPhase::Ready => targets
                .into_iter()
                .map(|target| self.platform_row(target, rail, cx))
                .collect(),
        };
        section.children(body).into_any_element()
    }

    fn projects_menu(settings: &Entity<SettingsModel>, current: ProjectSort) -> AnyElement {
        let label = t(keys::sidebar::projectSortLabel);
        let items = ProjectSort::ALL
            .iter()
            .map(|&sort| {
                let settings = settings.clone();
                let text = match sort {
                    ProjectSort::Name => t(keys::sidebar::projectSortName),
                    ProjectSort::SkillCount => t(keys::sidebar::projectSortSkillCount),
                    ProjectSort::Recent => t(keys::sidebar::projectSortRecent),
                };
                MenuItem::new(
                    SharedString::from(format!("projects-sort-{}", sort.as_setting())),
                    text,
                    move |_, cx| {
                        settings.update(cx, |settings, cx| settings.set_project_sort(sort, cx))
                    },
                )
                .checked(sort == current)
            })
            .collect();
        let menu = SectionHeader::glyph_menu(
            "projects-menu",
            "projects-sort",
            projects_sort_icon(),
            label,
            items,
        );
        gpui::div()
            .debug_selector(|| "projects-sort".into())
            .child(menu)
            .into_any_element()
    }

    fn render_projects(&self, rail: bool, cx: &mut Context<Self>) -> AnyElement {
        let prefs = *self.settings.read(cx).sidebar();
        let open = prefs.projects_open;
        let name = t(keys::sidebar::projects);
        let model = self.projects.read(cx);
        let phase = model.phase().clone();
        let projects = sort_projects(model.projects(), prefs.project_sort);
        let scanning: Vec<bool> = projects.iter().map(|p| model.is_scanning(&p.id)).collect();
        let settings = self.settings.clone();
        let mut section = gpui::div()
            .id("sidebar-projects")
            .debug_selector(|| "sidebar-projects".into())
            .role(Role::Group)
            .aria_label(name.clone())
            .flex()
            .flex_col()
            .gap(spacing::XS);
        if !rail {
            let shell = cx.entity();
            section = section.child(
                SectionHeader::new(
                    "projects-toggle",
                    name.clone(),
                    section_toggle_label(open, &name),
                    open,
                )
                .automation_id("projects-toggle")
                .on_title(automation_id(&Route::Projects), move |_, _, cx| {
                    shell.update(cx, |shell, cx| shell.navigate(Route::Projects, cx))
                })
                .busy(scanning.iter().any(|s| *s))
                .on_toggle(move |_, _, cx| {
                    settings.update(cx, |settings, cx| {
                        settings.set_sidebar_section_open(SidebarSection::Projects, !open, cx)
                    })
                })
                .trailing(Self::projects_menu(&self.settings, prefs.project_sort)),
            );
        }
        if !open {
            return section.into_any_element();
        }
        if phase == ProjectsPhase::Loading {
            return section
                .child(skeleton_block("projects-loading"))
                .into_any_element();
        }
        let pinned = t(keys::projects::pinned);
        let rows: Vec<AnyElement> = projects
            .into_iter()
            .zip(scanning)
            .map(|(project, scanning)| {
                let route = Route::Project(SharedString::from(project.id.clone()));
                let selected = self.history.current() == &route;
                let shell = cx.entity();
                let id = SharedString::from(format!("project-{}", project.id));
                let mut row = NavRow::new(
                    id.clone(),
                    project.name.clone(),
                    NavIcon::Monogram(monogram(&project.name).into()),
                )
                .automation_id(id)
                .count(visible_inventory_count(Some(project.skill_count as usize)))
                .pending(scanning)
                .selected(selected)
                .rail(rail)
                .on_click(move |_, _, cx| {
                    shell.update(cx, |shell, cx| shell.navigate(route.clone(), cx))
                });
                if project.pinned {
                    row = row.marker(semantic_icons::PIN, pinned.clone());
                }
                row.into_any_element()
            })
            .collect();
        section.children(rows).into_any_element()
    }

    fn render_ballast(&self, rail: bool, cx: &mut Context<Self>) -> AnyElement {
        let projects = self.projects.read(cx);
        let scanning: Vec<(&str, &str)> = projects
            .projects()
            .iter()
            .filter(|project| projects.is_scanning(&project.id))
            .map(|project| (project.id.as_str(), project.name.as_str()))
            .collect();
        let view = resolve_ballast(BallastInput {
            app_version: env!("CARGO_PKG_VERSION"),
            update: self.updates.read(cx).state(),
            target: self.target.read(cx).state(),
            scanning_projects: &scanning,
            platforms_refreshing: self.platforms.read(cx).is_refreshing(),
        });
        let target = view.target;
        let shell = cx.entity();
        BallastBar::new(
            "sidebar-ballast",
            view.tone,
            view.indicator,
            view.primary,
            view.detail,
            view.accessible,
        )
        .automation_id("sidebar-ballast")
        .rail(rail)
        .on_click(move |_, window, cx| match target.clone() {
            BallastTarget::Route(route) => {
                shell.update(cx, |shell, cx| shell.navigate(route, cx));
            }
            BallastTarget::SettingsAnchor(entry_id) => {
                shell.update(cx, |shell, cx| {
                    shell.open_settings(entry_id, window, cx);
                });
            }
        })
        .into_any_element()
    }

    pub(super) fn render_sidebar(
        &self,
        mode: SidebarMode,
        width: Pixels,
        window_height: Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme::tokens(cx);
        let rail = mode == SidebarMode::Rail;
        let groups = self.render_groups(rail, cx);
        let platforms = self.render_platforms(rail, cx);
        let projects = self.render_projects(rail, cx);
        let ballast = self.render_ballast(rail, cx);
        let settings = self.nav_row(Route::Settings, rail, None, cx);
        let vertical_layout = scroll_layout(window_height, mode, TextRole::Meta.scaled_size());
        let mut root = gpui::div()
            .id("sidebar")
            .debug_selector(|| "sidebar".into())
            .accessibility_id("sidebar")
            .role(Role::Navigation)
            .aria_label(t(keys::sidebar::mainNav))
            .flex()
            .flex_col()
            .flex_shrink_0()
            .h_full()
            .w(width);
        root = match vertical_layout {
            SidebarScrollLayout::SplitZones => root
                .child(
                    gpui::div()
                        .id("sidebar-primary")
                        .debug_selector(|| "sidebar-primary".into())
                        .flex()
                        .flex_col()
                        .flex_shrink_0()
                        .when_rail(rail)
                        .gap(spacing::GROUP_GAP)
                        .pt(spacing::SM)
                        .pb(spacing::MD)
                        .children(groups),
                )
                .child(zone_divider(tokens.divider))
                .child(
                    gpui::div()
                        .id("sidebar-context")
                        .debug_selector(|| "sidebar-context".into())
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .when_rail(rail)
                        .gap(spacing::GROUP_GAP)
                        .pt(spacing::MD)
                        .pb(spacing::SM)
                        .child(platforms)
                        .child(projects),
                ),
            SidebarScrollLayout::CombinedScroll => root.child(
                gpui::div()
                    .id("sidebar-scroll")
                    .debug_selector(|| "sidebar-scroll".into())
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        gpui::div()
                            .flex()
                            .flex_col()
                            .when_rail(rail)
                            .gap(spacing::GROUP_GAP)
                            .pt(spacing::SM)
                            .pb(spacing::MD)
                            .children(groups),
                    )
                    .child(zone_divider(tokens.divider))
                    .child(
                        gpui::div()
                            .flex()
                            .flex_col()
                            .when_rail(rail)
                            .gap(spacing::GROUP_GAP)
                            .pt(spacing::MD)
                            .pb(spacing::SM)
                            .child(platforms)
                            .child(projects),
                    ),
            ),
        };
        root.child(
            gpui::div()
                .id("sidebar-footer")
                .debug_selector(|| "sidebar-footer".into())
                .flex()
                .flex_col()
                .flex_shrink_0()
                .gap(spacing::SM)
                .border_t_1()
                .border_color(tokens.divider)
                .when_rail(rail)
                .py(spacing::SM)
                .child(ballast)
                .child(settings),
        )
        .into_any_element()
    }
}

/// Small layout helpers for the two sidebar modes.
trait SidebarStyle: gpui::Styled + Sized {
    /// Rail: centre the 32 px rows; expanded: 8 px side padding.
    fn when_rail(self, rail: bool) -> Self {
        if rail {
            self.items_center()
        } else {
            self.px(spacing::SM)
        }
    }

    fn when_not(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if condition {
            self
        } else {
            f(self)
        }
    }
}

impl<T: gpui::Styled> SidebarStyle for T {}

#[cfg(test)]
mod tests {
    use gpui::{AssetSource as _, SharedString};

    use super::{projects_sort_icon, visible_inventory_count};
    use crate::ui::{nav_row_accessible_label, semantic_icons, AppAssets, KubaiIcon, KubaiVariant};

    #[test]
    fn projects_sort_and_platforms_options_icons_are_locked_and_served() {
        assert_eq!(projects_sort_icon(), semantic_icons::PROJECTS_SORT);
        assert_eq!(projects_sort_icon(), KubaiIcon::ArrowUpDown);
        assert!(matches!(
            AppAssets.load(projects_sort_icon().path(KubaiVariant::Outline)),
            Ok(Some(_))
        ));
        assert!(matches!(
            AppAssets.load(KubaiIcon::MoreHorizontal.path(KubaiVariant::Outline)),
            Ok(Some(_))
        ));
    }

    #[test]
    fn passive_zero_counts_are_suppressed_before_nav_row_in_expanded_and_rail_modes() {
        let collections = SharedString::from("Collections");
        assert_eq!(visible_inventory_count(Some(0)), None);
        assert_eq!(visible_inventory_count(None), None);
        assert_eq!(visible_inventory_count(Some(1)), Some(1));
        assert_eq!(visible_inventory_count(Some(12)), Some(12));

        assert_eq!(
            nav_row_accessible_label(&collections, visible_inventory_count(Some(0)), true),
            "Collections"
        );
        assert_eq!(
            nav_row_accessible_label(&collections, visible_inventory_count(Some(0)), false),
            "Collections"
        );
        assert_eq!(
            nav_row_accessible_label(&collections, visible_inventory_count(None), true),
            "Collections"
        );
        assert_eq!(
            nav_row_accessible_label(&collections, visible_inventory_count(Some(5)), true),
            "Collections (5)"
        );
    }
}
