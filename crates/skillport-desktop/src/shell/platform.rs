//! Route-scoped platform page. The shared CardList owns focus and selection.
use super::central::{gate, Gate};
use super::facet_panel::FacetPanelState;
use crate::{
    core_state::CoreState,
    i18n::{self, keys, keys::platform as p, t, t_with},
    models::{
        central::CentralModel,
        detail::SkillKey,
        platforms::{catalog::Catalog, PlatformModel, PlatformPhase},
        settings::{ListPage, SettingsModel},
        target::TargetModel,
    },
    perf::{self, PerfPage},
    ui::{
        self,
        skill_card::{
            CardCore, CardList, CardListEvent, PlatformAction, PlatformCard, PlatformRef,
            SourceKind,
        },
        BulkDock, EmptyState, PageHeader,
    },
    views::{
        platform::{writable, Projection, Rows, View},
        platform_targets::{install_destinations, visible_agents, UNIVERSAL_TARGET_ID},
    },
};
use crate::{
    theme::{
        self,
        tokens::{size, spacing},
    },
    ui::{
        skill_card::CardGroup, Button, IconButton, IconName, InputEvent, InputState, Menu, MenuItem,
    },
    views::platform::{Origin, Sort, Tab, Title},
};
use gpui::{
    div, AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Task, Window,
};
use std::sync::Arc;
mod actions;
mod bulk_dock;
mod cleanup;
mod facets;
mod header;
use crate::models::platforms::catalog::{ScanKind, Scanned};
mod toolbar;

#[derive(Clone)]
struct Deps {
    core: CoreState,
    platforms: Entity<PlatformModel>,
    target: Entity<TargetModel>,
    central: Entity<CentralModel>,
    /// Outlives the page, so a manual toggle holds across navigation.
    facet_panel: Entity<FacetPanelState>,
}

pub(super) struct Slot {
    deps: Deps,
    page: Option<Entity<PlatformPage>>,
    /// The target whose groups the facet panel may have folded.
    folded: String,
}

impl Slot {
    pub fn new(
        core: CoreState,
        platforms: Entity<PlatformModel>,
        target: Entity<TargetModel>,
        central: Entity<CentralModel>,
        cx: &mut App,
    ) -> Self {
        Self {
            deps: Deps {
                core,
                platforms,
                target,
                central,
                facet_panel: cx.new(FacetPanelState::new),
            },
            page: None,
            folded: String::new(),
        }
    }
    pub fn search_field(&self, cx: &App) -> Option<Entity<InputState>> {
        self.page.as_ref().map(|page| page.read(cx).input.clone())
    }
    /// Zero once another platform or target is shown, before its page exists.
    pub fn toast_bottom_offset(&self, id: &SharedString, cx: &App) -> gpui::Pixels {
        let active = &self.deps.target.read(cx).state().active().id;
        self.page
            .as_ref()
            .map(|page| page.read(cx))
            .filter(|page| page.id == *id && page.catalog.read(cx).target == *active)
            .map_or(gpui::Pixels::ZERO, |page| {
                page.dock.read(cx).toast_bottom_offset(cx)
            })
    }
    pub fn clear(&mut self) {
        self.page = None;
    }

    pub fn render(&mut self, id: &SharedString, window: &mut Window, cx: &mut App) -> AnyElement {
        let state = self.deps.target.read(cx).state();
        let target = state.active().id.clone();
        if gate(state) != Gate::Live {
            self.page = None;
            return EmptyState::new("platform-unavailable", t(p::notFound)).into_any_element();
        }
        if self.page.as_ref().is_some_and(|page| {
            let page = page.read(cx);
            page.id != *id || page.catalog.read(cx).target != target
        }) {
            self.page = None;
        }
        if self.folded != target {
            self.folded.clone_from(&target);
            self.deps
                .facet_panel
                .update(cx, |panel, cx| panel.expand_groups(cx));
        }
        let m = self.deps.platforms.read(cx);
        let agent = if id.as_ref() == UNIVERSAL_TARGET_ID {
            install_destinations(m.agents(), m.visibility(), &[])
                .into_iter()
                .find(|(_, label)| label.is_none())
                .and_then(|(id, _)| m.agents().iter().find(|a| a.id == id))
        } else {
            visible_agents(m.agents(), m.visibility())
                .into_iter()
                .find(|a| a.id == id.as_ref())
        };
        if let Some(agent) = agent {
            if self
                .page
                .as_ref()
                .is_none_or(|page| page.read(cx).catalog.read(cx).agent != agent.id)
            {
                let agent = agent.clone();
                let catalog = Catalog::create(self.deps.core.clone(), target, agent.id.clone(), cx);
                self.page = Some(cx.new(|cx| {
                    PlatformPage::new(self.deps.clone(), id.clone(), agent, catalog, window, cx)
                }));
            }
        } else if !matches!(m.phase(), PlatformPhase::Loading) {
            self.page = None;
        }
        self.page
            .as_ref()
            .map(|p| p.clone().into_any_element())
            .unwrap_or_else(|| {
                EmptyState::new("platform-missing", t(p::notFound)).into_any_element()
            })
    }
}

struct PlatformPage {
    deps: Deps,
    catalog: Entity<Catalog>,
    agent: skillport_core::services::agents::AgentWithStatus,
    id: SharedString,
    list: Entity<CardList<PlatformCard>>,
    rows: Option<Arc<Rows>>,
    view: View,
    results: Projection,
    projecting: Option<Task<()>>,
    generation: u64,
    input: Entity<InputState>,
    dock: Entity<BulkDock<PlatformCard>>,
    empty_scan: Option<ScanKind>,
}

impl PlatformPage {
    fn new(
        deps: Deps,
        id: SharedString,
        agent: skillport_core::services::agents::AgentWithStatus,
        catalog: Entity<Catalog>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = SettingsModel::global(cx);
        cx.subscribe_in(&catalog, window, |page, _, result: &Scanned, window, cx| {
            page.scanned(result, window, cx)
        })
        .detach();
        let input = ui::input_state(t(p::searchPlaceholder), window, cx);
        cx.subscribe(&input, |this, field, event, cx| {
            if matches!(event, InputEvent::Change) {
                let query = field.read(cx).value().to_string();
                if this.view.query != query {
                    this.view.query = query;
                    this.project(true, cx);
                }
            }
        })
        .detach();
        cx.observe_in(&settings, window, |this, _, w, cx| {
            let p = super::pages::presentation(ListPage::Platform, cx);
            this.list
                .update(cx, |list, cx| list.show_presentation(p, cx));
            this.input.update(cx, |field, cx| {
                field.set_placeholder(t(p::searchPlaceholder), w, cx)
            });
            this.project(false, cx);
        })
        .detach();
        let presentation = super::pages::presentation(ListPage::Platform, cx);
        let list = cx.new(|cx| {
            let mut list = CardList::new("platform-cards", presentation, cx)
                .selectable()
                .perf_hooks(perf::measures(PerfPage::Platform));
            list.set_loading(true, cx);
            list
        });
        let dock = cx.new(|cx| BulkDock::new(list.clone(), window, cx));
        cx.observe(&deps.facet_panel, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&catalog, |page, catalog, cx| {
            cx.notify();
            let Some(rows) = catalog.read(cx).rows.as_ref() else {
                page.rows = None;
                page.projecting = None;
                page.sync_dock(cx);
                page.list
                    .update(cx, |list, cx| list.set_cards(Vec::new(), cx));
                cx.notify();
                return;
            };
            if page.rows.as_ref().is_none_or(|old| !Arc::ptr_eq(old, rows)) {
                page.rows = Some(rows.clone());
                page.empty_scan = None;
                rows.settle(&mut page.view);
                page.project(false, cx);
                page.sync_dock(cx);
            }
        })
        .detach();
        cx.observe(&deps.platforms, |page, platforms, cx| {
            let m = platforms.read(cx);
            if !m.is_refreshing() && matches!(m.phase(), PlatformPhase::Ready) {
                page.catalog.update(cx, |m, cx| m.reload(cx));
            }
            cx.notify();
        })
        .detach();
        cx.subscribe_in(
            &list,
            window,
            |page, _, event: &CardListEvent<PlatformAction>, w, cx| {
                match event {
                    CardListEvent::PresentationChanged(p) => SettingsModel::global(cx)
                        .update(cx, |settings, cx| {
                            settings.set_presentation(ListPage::Platform, *p, cx)
                        }),
                    CardListEvent::Action {
                        key,
                        action: PlatformAction::Detail,
                    } => {
                        if let Some(row) = page.rows.as_ref().and_then(|rows| {
                            rows.items.iter().find(|r| r.skill.row_id == key.as_ref())
                        }) {
                            crate::views::detail::open_platform_drawer(
                                SkillKey::platform(
                                    &row.skill.id,
                                    &page.agent.id,
                                    &row.skill.row_id,
                                ),
                                &page.catalog,
                                w,
                                cx,
                            );
                        }
                    }
                    CardListEvent::Action {
                        key,
                        action: PlatformAction::InstallTo,
                    } => page.manage(Some(key), false, w, cx),
                    CardListEvent::Action {
                        key,
                        action: PlatformAction::Uninstall,
                    } => page.manage(Some(key), true, w, cx),
                    _ => {}
                }
                cx.notify();
            },
        )
        .detach();
        Self {
            deps,
            catalog,
            id,
            agent,
            list,
            rows: None,
            view: View::default(),
            results: Projection::default(),
            projecting: None,
            generation: 0,
            input,
            dock,
            empty_scan: None,
        }
    }

    fn title(&self) -> SharedString {
        if self.id.as_ref() == UNIVERSAL_TARGET_ID {
            t(keys::platformTargets::universalShortLabel)
        } else {
            self.agent.display_name.clone().into()
        }
    }

    fn project(&mut self, debounce: bool, cx: &mut Context<Self>) {
        let Some(rows) = self.rows.clone() else {
            return;
        };
        let view = self.view.clone();
        self.generation += 1;
        let revision = self.generation;
        let platform = PlatformRef::new(self.agent.id.clone(), self.title());
        let sample = debounce
            .then(|| perf::page_search_input(PerfPage::Platform))
            .flatten();
        let timer = debounce.then(|| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(25))
        });
        let prepare = cx.background_spawn(async move {
            if let Some(timer) = timer {
                timer.await;
            }
            let results = rows.project(&view);
            let make_card = |i: &usize| {
                let row = &rows.items[*i];
                let skill = &row.skill;
                let mut card = PlatformCard::new(
                    CardCore::new(skill.row_id.clone(), skill.name.clone()),
                    platform.clone(),
                );
                card.core.description = skill.description.clone().map(Into::into);
                card.link_type = row.link;
                card.install_origin = Some(row.origin);
                card.read_only = !writable(skill);
                card.source_kind = if row.package.is_some() {
                    SourceKind::Plugin
                } else {
                    SourceKind::User
                };
                card.repository = row.repository_label().map(Into::into);
                card.usage_30d = rows.recent.as_ref().map(|recent| {
                    let calls = recent.get(&skill.name).copied().unwrap_or_default();
                    u32::try_from(calls.max(0)).unwrap_or(u32::MAX)
                });
                card.lifetime = results.usage.get(i).copied();
                card
            };
            let mut cards = vec![];
            let mut groups = vec![];
            if view.grouped {
                for group in &results.groups {
                    let label = match &group.title {
                        Title::Label(text) => SharedString::from(text.clone()),
                        Title::Plugin => t(p::group::pluginSource),
                        Title::Local => t(p::group::localSource),
                        Title::Unknown => t(p::group::unknownSource),
                    };
                    groups.push(CardGroup::new(
                        group.key.clone(),
                        label,
                        group.rows.iter().map(make_card).collect(),
                    ));
                }
            } else {
                cards = results.visible.iter().map(make_card).collect();
            }
            (results, cards, groups)
        });
        self.projecting = Some(cx.spawn(async move |this, cx| {
            let (results, cards, groups) = prepare.await;
            this.update(cx, |page, cx| {
                if page.generation != revision {
                    return;
                }
                page.results = results;
                page.list.update(cx, |list, cx| {
                    if groups.is_empty() {
                        list.set_cards(cards, cx)
                    } else {
                        list.set_groups(groups, cx)
                    }
                });
                page.projecting = None;
                if let Some(sample) = sample {
                    perf::search_results_applied(sample);
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}

impl Render for PlatformPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.deps.facet_panel.read(cx).is_open(window, cx);
        let header = self.header(open, cx);
        let body = if let Some(error) = &self.catalog.read(cx).error {
            EmptyState::new("platform-error", i18n::format_backend_error(error))
                .error(true)
                .action(
                    Button::new("platform-retry", t(keys::common::retry)).on_click(
                        cx.listener(|page, _, _, cx| page.catalog.update(cx, |m, cx| m.reload(cx))),
                    ),
                )
                .into_any_element()
        } else if self.rows.is_some()
            && self.projecting.is_none()
            && self.results.visible.is_empty()
        {
            self.empty(cx)
        } else {
            self.list.clone().into_any_element()
        };
        let facets = (open && self.rows.is_some()).then(|| self.facets(cx));
        let results = div()
            .debug_selector(|| "platform-results".into())
            .relative()
            .flex_1()
            .min_h_0()
            .child(body)
            .children(self.bulk_dock(cx));
        let main = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(self.toolbar(cx))
            .child(results);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(div().flex().flex_1().min_h_0().children(facets).child(main))
    }
}
