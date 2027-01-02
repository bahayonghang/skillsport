//! Page entities are retained across navigation.

pub use super::central::CentralPage;
use super::dashboard::DashboardPage;
use super::palette::PaletteAction;
use super::route::Route;
use super::settings::{SettingsPage, SettingsPageDeps};
use crate::models::settings::{ListPage, SettingsModel};
use crate::models::{central::CentralModel, platforms::PlatformModel, target::TargetModel};
use crate::perf::{self, CardsLayout, PerfPage};
use crate::ui::{skill_card::Presentation, InputState};
use gpui::{AnyElement, App, AppContext as _, Entity, IntoElement, Window};

/// The layout of a page's list: the stored one, unless `--perf-cards` overrides
/// the page this run measures.
pub(super) fn presentation(page: ListPage, cx: &App) -> Presentation {
    let measured = match page {
        ListPage::Central => Some(PerfPage::Central),
        ListPage::Platform => Some(PerfPage::Platform),
        ListPage::Project => Some(PerfPage::Project),
        _ => None,
    };
    match measured
        .filter(|page| perf::measures(*page))
        .and_then(|_| perf::cards())
    {
        Some(CardsLayout::Grid) => Presentation::Grid,
        Some(CardsLayout::List) => Presentation::List,
        None => SettingsModel::global(cx).read(cx).presentation(page),
    }
}

/// The page views the shell keeps alive.
pub struct Pages {
    pub(super) usage: Entity<super::usage::Page>,
    skill_audit: Entity<super::skill_audit::Page>,
    logs: super::logs::Slot,
    obsidian: super::obsidian::Slot,
    rules: super::rules::Slot,
    pub(super) marketplace: super::marketplace::Slot,
    collections: Entity<super::collections::Page>,
    skills_cli: super::skills_cli::Slot,
    platform: super::platform::Slot,
    projects: super::projects::Slot,
    pub central: Entity<CentralPage>,
    pub(super) dashboard: Entity<DashboardPage>,
    pub settings: Entity<SettingsPage>,
    detail: Option<(
        crate::models::detail::SkillKey,
        Entity<crate::views::detail::SkillDetailView>,
    )>,
}

impl Pages {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        marketplace: super::marketplace::Slot,
        intents: Entity<crate::models::import_intent::ImportIntentModel>,
        projects: super::projects::Slot,
        usage: Entity<crate::models::usage::UsageModel>,
        skill_audit: Entity<crate::models::skill_audit::SkillAuditModel>,
        obsidian: super::obsidian::Slot,
        rules: Entity<crate::models::rules::RulesModel>,
        skills_cli: Entity<crate::models::skills_cli::SkillsCliModel>,
        dashboard: Entity<crate::models::dashboard::DashboardModel>,
        central: Entity<CentralModel>,
        target: Entity<TargetModel>,
        platforms: Entity<PlatformModel>,
        settings: SettingsPageDeps,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let core = settings.core.clone();
        let settings = cx.new(|cx| SettingsPage::new(settings, cx));
        let collections = cx.new(|cx| {
            crate::models::collections::CollectionsModel::new(
                core.clone(),
                target.clone(),
                platforms.clone(),
                central.clone(),
                cx,
            )
        });
        cx.set_global(super::collections::Shared(collections.clone()));
        let central_page = cx.new(|cx| {
            CentralPage::new(
                intents,
                central.clone(),
                target.clone(),
                platforms.clone(),
                settings.clone(),
                window,
                cx,
            )
        });
        Self {
            collections: cx.new(|cx| {
                super::collections::Page::new(collections, central_page.clone(), window, cx)
            }),
            projects,
            usage: cx.new(|cx| super::usage::Page::new(usage, target.clone(), window, cx)),
            skill_audit: cx
                .new(|cx| super::skill_audit::Page::new(skill_audit, target.clone(), window, cx)),
            logs: super::logs::Slot::new(core.clone(), target.clone()),
            obsidian,
            rules: super::rules::Slot::new(rules, target.clone()),
            marketplace,
            skills_cli: super::skills_cli::Slot::new(skills_cli, target.clone()),
            platform: super::platform::Slot::new(
                core,
                platforms.clone(),
                target.clone(),
                central.clone(),
                cx,
            ),
            dashboard: cx.new(|cx| {
                DashboardPage::new(dashboard, &central, target.clone(), platforms.clone(), cx)
            }),
            central: central_page,
            settings,
            detail: None,
        }
    }

    /// The palette commands of the page shown for `route` (W1-08). A W2 page
    /// adds an arm returning its own [`PaletteAction`]s.
    pub fn palette_actions(&self, route: &Route, cx: &App) -> Vec<PaletteAction> {
        match route {
            Route::Central => CentralPage::palette_actions(&self.central, cx),
            Route::SkillsCli => self.skills_cli.actions(cx),
            _ => Vec::new(),
        }
    }

    /// The search field of the page shown for `route`, which `--perf-page
    /// --perf-search` types into. A page with its own search adds an arm.
    pub(super) fn search_field(&self, route: &Route, cx: &App) -> Option<Entity<InputState>> {
        match route {
            Route::Central => Some(self.central.read(cx).search_field().clone()),
            Route::Platform(_) => self.platform.search_field(cx),
            Route::Project(_) => self.projects.search_field(cx),
            _ => None,
        }
    }

    /// Render the page for the current route.
    pub fn render(
        &mut self,
        route: &Route,
        window: &mut Window,
        content_width: gpui::Pixels,
        cx: &mut App,
    ) -> AnyElement {
        self.logs.show(
            matches!(route, Route::OperationLogs),
            content_width,
            window,
            cx,
        );
        self.collections.update(cx, |page, cx| {
            page.show(matches!(route, Route::Collections), cx)
        });
        self.usage.update(cx, |page, cx| {
            page.layout(matches!(route, Route::Usage), content_width, cx)
        });
        self.skill_audit.update(cx, |page, cx| {
            page.layout(matches!(route, Route::SkillAudit), content_width, cx)
        });
        let visible = matches!(route, Route::Dashboard);
        self.dashboard
            .update(cx, |page, cx| page.layout(visible, content_width, cx));
        let dock_offset = match route {
            Route::Central => self.central.read(cx).toast_bottom_offset(cx),
            Route::Platform(id) => self.platform.toast_bottom_offset(id, cx),
            Route::Project(id) => self.projects.toast_bottom_offset(id, cx),
            Route::SkillAudit => self.skill_audit.read(cx).toast_bottom_offset(cx),
            _ => gpui::Pixels::ZERO,
        };
        crate::ui::set_toast_bottom_offset(dock_offset, window, cx);
        // A detail model is scoped to its observation, unlike the long-lived list.
        if !matches!(route, Route::Skill(key) if self.detail.as_ref().is_some_and(|(active, _)| active == key))
        {
            self.detail = None;
        }
        if !matches!(route, Route::Platform(_)) {
            self.platform.clear();
        }
        match route {
            Route::Usage => self.usage.clone().into_any_element(),
            Route::SkillAudit => self.skill_audit.clone().into_any_element(),
            Route::Collections => self.collections.clone().into_any_element(),
            Route::Projects | Route::Project(_) => self.projects.render(route, window, cx),
            Route::Platform(id) => self.platform.render(id, window, cx),
            Route::Obsidian | Route::Vault(_) => self.obsidian.render(route, window, cx),
            Route::Rules => self.rules.render(window, content_width, cx),
            Route::Marketplace => self.marketplace.render(window, cx),
            Route::SkillsCli => self.skills_cli.render(window, cx),
            Route::OperationLogs => self.logs.render(),
            Route::Dashboard => self.dashboard.clone().into_any_element(),
            Route::Skill(key) => self
                .detail
                .get_or_insert_with(|| {
                    (
                        key.clone(),
                        crate::views::detail::SkillDetailView::history(key.clone(), window, cx),
                    )
                })
                .1
                .clone()
                .into_any_element(),
            Route::Central => {
                self.central
                    .update(cx, |page, cx| page.prime_width(content_width, window, cx));
                self.central.clone().into_any_element()
            }
            Route::Settings => self.settings.clone().into_any_element(),
        }
    }
}
