//! The retained Central skills page. Only the current active target's
//! reachable snapshot may reach the list, facets, or page commands.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{
    div, AnyElement, App, AppContext as _, Context, Entity, EventEmitter, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window,
};
use skillport_core::targets::TargetKind;

use super::facet_panel::FacetPanelState;
use super::pages::presentation;
use super::palette::{CentralCommand, CentralPaletteInput, GroupByMode, PaletteAction};
use super::route::Route;
use crate::i18n::{self, keys, keys::central as c, keys::central::v2 as v, t, t_with};
use crate::models::central::{
    library::{Edit, Library},
    CentralListState, CentralModel, Edited,
};
use crate::models::platforms::PlatformModel;
use crate::models::settings::{ListPage, SettingsModel};
use crate::models::target::{Reachability, TargetModel, TargetState};
use crate::perf::{self, PerfPage};
use crate::theme::{
    self,
    tokens::{size, skill_card as geo, spacing},
    typography::{TextRole, TypographyExt as _},
};
use crate::ui::skill_card::{
    CardList, CardListEvent, CentralAction, CentralItem, PlatformRef, Presentation,
};
use crate::ui::{
    self, BulkDock, Button, Dialog, DialogAction, EmptyState, IconButton, IconName, InputEvent,
    InputState, Menu, MenuItem, PageHeader,
};
use crate::views::central::{self, Installed, Projection, Sort, View};

mod bulk_dock;
mod cards;
mod edits;
mod facets;
pub(super) mod manage;
mod toolbar;
pub(super) mod updates;

#[derive(PartialEq, Eq, Debug, Clone, Copy)]
pub(super) enum Gate {
    Pending,
    Checking,
    Offline,
    Live,
}

pub(super) fn gate(state: &TargetState) -> Gate {
    if !state.is_resolved() {
        return Gate::Pending;
    }
    let active = state.active();
    if active.kind != TargetKind::Ssh {
        return Gate::Live;
    }
    match state.reachability() {
        Reachability::Reachable(id) if id == &active.id => Gate::Live,
        Reachability::Unreachable(id) if id == &active.id => Gate::Offline,
        _ => Gate::Checking,
    }
}

pub struct CentralPage {
    intents: Entity<crate::models::import_intent::ImportIntentModel>,
    central: Entity<CentralModel>,
    target: Entity<TargetModel>,
    platforms: Entity<PlatformModel>,
    settings: Entity<SettingsModel>,
    preferences: Entity<super::settings::SettingsPage>,
    observed_sources: Option<(
        Entity<crate::models::settings_data::SkillSourcesModel>,
        Subscription,
    )>,
    language: i18n::Language,
    list: Entity<CardList<CentralItem>>,
    input: Entity<InputState>,
    repo_input: Entity<InputState>,
    library: Option<Arc<Library>>,
    toggling_version: u64,
    view: View,
    results: Projection,
    projecting: Option<Task<()>>,
    width_primed: bool,
    generation: u64,
    current_target: String,
    retrying: bool,
    facet_panel: Entity<FacetPanelState>,
    feedback: ui::ActionFeedback,
    background: updates::background::Background,
    dock: Entity<BulkDock<CentralItem>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Route> for CentralPage {}

#[cfg(test)]
#[test]
fn ssh_needs_a_current_successful_probe_even_when_there_is_a_cached_library() {
    use crate::models::target::local_target;
    let mut state = TargetState::default();
    assert_eq!(gate(&state), Gate::Pending);
    state.apply_list(vec![local_target()]);
    assert_eq!(gate(&state), Gate::Live);
    let mut remote = local_target();
    remote.kind = TargetKind::Wsl;
    remote.id = "wsl".into();
    state.apply_list(vec![remote.clone()]);
    assert_eq!(gate(&state), Gate::Live);
    remote.kind = TargetKind::Ssh;
    remote.id = "ssh".into();
    let (_, serial) = state.apply_list(vec![remote.clone()]).unwrap();
    assert_eq!(gate(&state), Gate::Checking);
    assert!(state.finish_probe("ssh", serial, false));
    assert_eq!(gate(&state), Gate::Offline);
    let (_, retry) = state.apply_list(vec![remote]).unwrap();
    assert!(!state.finish_probe("ssh", serial, true));
    assert_eq!(gate(&state), Gate::Checking);
    assert!(state.finish_probe("ssh", retry, true));
    assert_eq!(gate(&state), Gate::Live);
}

impl CentralPage {
    pub fn new(
        intents: Entity<crate::models::import_intent::ImportIntentModel>,
        central: Entity<CentralModel>,
        target: Entity<TargetModel>,
        platforms: Entity<PlatformModel>,
        preferences: Entity<super::settings::SettingsPage>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = SettingsModel::global(cx);
        let mut view = View::parse("");
        view.presentation = presentation(ListPage::Central, cx);
        let list = cx.new(|cx| {
            CardList::new("central-cards", view.presentation, cx)
                .selectable()
                .actions(|action, enabled| action != CentralAction::Update || enabled)
                .perf_hooks(perf::measures(PerfPage::Central))
        });
        let dock = cx.new(|cx| BulkDock::new(list.clone(), window, cx));
        let facet_panel = cx.new(FacetPanelState::new);
        let input = ui::input_state(t(v::searchPlaceholder), window, cx);
        let repo_input = ui::input_state(t(v::repositorySearchPlaceholder), window, cx);
        let subscriptions = vec![
            cx.observe(&central, |this, _, cx| this.sync(cx)),
            cx.observe(&facet_panel, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &central,
                window,
                |this, _, event: &crate::models::central::updates::Scanned, w, cx| {
                    this.open_scan(event, w, cx);
                },
            ),
            cx.subscribe_in(&central, window, |this, _, event, w, cx| {
                if let Some(toast) = this.background.finished(&this.current_target, event) {
                    toast.push(w, cx);
                }
            }),
            cx.subscribe_in(
                &central,
                window,
                |this, _, request: &crate::models::central::updates::Confirm, w, cx| {
                    if this.current_target == request.target {
                        this.confirm_updates(vec![request.id.clone()], w, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &central,
                window,
                |this, _, request: &crate::models::central::management::OpenInstall, w, cx| {
                    let state = this.target.read(cx).state();
                    if this.current_target == request.target
                        && state.active().id == request.target
                        && state.switching().is_none()
                        && gate(state) == Gate::Live
                    {
                        this.open_manage(
                            CentralAction::InstallTo,
                            Some(request.skill_id.clone().into()),
                            w,
                            cx,
                        );
                    }
                },
            ),
            cx.subscribe_in(
                &central,
                window,
                |this, _, event: &crate::models::central::clear::Cleared, w, cx| {
                    if event.refresh {
                        this.list.update(cx, |list, cx| list.clear_selection(cx));
                        this.clear(w, cx);
                        this.platforms.update(cx, |model, cx| model.reload(cx));
                    }
                },
            ),
            cx.subscribe_in(
                &central,
                window,
                |_, _, event: &crate::models::central::clear::CancelFailed, w, cx| {
                    ui::Toast::error(i18n::format_backend_error(&event.0)).push(w, cx);
                },
            ),
            cx.observe_in(&target, window, |this, _, window, cx| {
                this.target_changed(window, cx)
            }),
            cx.observe(&platforms, |this, _, cx| this.project(false, cx)),
            cx.observe(&preferences, |this, _, cx| {
                this.sync_sources_observer(cx);
                cx.notify();
            }),
            cx.observe_in(&settings, window, |this, _, window, cx| {
                if this.language != i18n::language() {
                    this.language = i18n::language();
                    this.project(false, cx);
                }
                this.input.update(cx, |field, cx| {
                    field.set_placeholder(t(v::searchPlaceholder), window, cx)
                });
                this.repo_input.update(cx, |field, cx| {
                    field.set_placeholder(t(v::repositorySearchPlaceholder), window, cx)
                });
                let p = presentation(ListPage::Central, cx);
                this.list
                    .update(cx, |list, cx| list.set_presentation(p, cx));
                this.view.presentation = p;
                cx.notify();
            }),
            cx.subscribe(&input, |this, input, event, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = input.read(cx).value().to_string();
                    if this.view.q != text {
                        this.view.q = text;
                        this.project(true, cx);
                    }
                }
            }),
            cx.subscribe(&repo_input, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe_in(
                &list,
                window,
                |this, _, event: &CardListEvent<CentralAction>, window, cx| {
                    if let CardListEvent::Action {
                        key,
                        action: CentralAction::Detail,
                    } = event
                    {
                        if this.library.is_some() {
                            crate::views::detail::open_drawer(
                                crate::models::detail::SkillKey::central(key.to_string()),
                                window,
                                cx,
                            );
                        }
                    }
                    if let CardListEvent::Action { key, action } = event {
                        this.open_manage(*action, Some(key.clone()), window, cx);
                    }
                    if let CardListEvent::PlatformToggle { key, platform_id } = event {
                        let target = this.current_target.clone();
                        this.central.update(cx, |model, cx| {
                            model.toggle_platform(
                                key.to_string(),
                                platform_id.to_string(),
                                &target,
                                cx,
                            );
                        });
                    }
                    if let CardListEvent::PresentationChanged(p) = event {
                        this.view.presentation = *p;
                        this.settings.update(cx, |settings, cx| {
                            settings.set_presentation(ListPage::Central, *p, cx)
                        });
                    }
                    cx.notify();
                },
            ),
            cx.subscribe_in(&central, window, |this, _, event: &Edited, window, cx| {
                match &event.0 {
                    Ok(()) => this.feedback.succeed(),
                    Err(error) => ui::report_failure(
                        &mut this.feedback,
                        i18n::format_backend_error(error),
                        window,
                        cx,
                    ),
                }
                cx.notify();
            }),
            cx.subscribe_in(
                &central,
                window,
                |this,
                 _,
                 event: &crate::models::central::management::PlatformToggled,
                 window,
                 cx| {
                    match &event.result {
                        Ok(()) => {
                            this.platforms.update(cx, |model, cx| model.reload(cx));
                        }
                        Err(error) => {
                            ui::Toast::error(i18n::format_backend_error(error)).push(window, cx);
                        }
                    }
                    cx.notify();
                },
            ),
        ];
        let current_target = target.read(cx).state().active().id.clone();
        let mut page = Self {
            intents,
            preferences,
            observed_sources: None,
            central,
            target,
            platforms,
            settings,
            language: i18n::language(),
            list,
            input,
            repo_input,
            library: None,
            toggling_version: 0,
            view,
            results: Projection::default(),
            projecting: None,
            width_primed: false,
            generation: 0,
            current_target,
            retrying: false,
            facet_panel,
            feedback: Default::default(),
            background: Default::default(),
            dock,
            _subscriptions: subscriptions,
        };
        page.sync_sources_observer(cx);
        page.sync(cx);
        page
    }

    fn sync_sources_observer(&mut self, cx: &mut Context<Self>) {
        let current = self.preferences.read(cx).sources.clone();
        let changed = self
            .observed_sources
            .as_ref()
            .is_none_or(|(entity, _)| entity != &current);
        if changed {
            let subscription = cx.observe(&current, |_, _, cx| cx.notify());
            self.observed_sources = Some((current.clone(), subscription));
        }
        if self.library.is_some() {
            current.update(cx, |model, cx| model.ensure_loaded(cx));
        }
    }

    fn target_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.target.read(cx).state();
        let active = state.active().id.clone();
        if self.current_target != active {
            self.list.update(cx, |list, cx| list.clear_selection(cx));
            self.current_target = active;
            self.retrying = false;
            self.facet_panel
                .update(cx, |panel, cx| panel.expand_groups(cx));
            self.feedback.reset();
            self.repo_input
                .update(cx, |field, cx| field.set_value("", window, cx));
            self.view = View::parse("");
            self.view.presentation = presentation(ListPage::Central, cx);
            self.sync_field(window, cx);
        }
        if self.retrying && gate(self.target.read(cx).state()) == Gate::Live {
            self.retrying = false;
            self.central.update(cx, |model, cx| model.reload(cx));
            self.platforms.update(cx, |model, cx| model.reload(cx));
        }
        self.sync(cx);
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let model = self.central.read(cx);
        let target = self.target.read(cx).state();
        let toggling_version = model.toggling_version();
        let active = model
            .library()
            .filter(|library| {
                target.active().id == library.target
                    && gate(target) == Gate::Live
                    && matches!(model.state(), CentralListState::Loaded(_))
            })
            .cloned();
        match (self.library.as_ref(), active) {
            (Some(old), Some(next)) if Arc::ptr_eq(old, &next) => {
                if self.toggling_version != toggling_version {
                    self.toggling_version = toggling_version;
                    self.project(false, cx);
                }
            }
            (_, Some(next)) => {
                self.library = Some(next);
                self.toggling_version = toggling_version;
                self.sync_sources_observer(cx);
                self.project(false, cx);
            }
            (_, None) => {
                self.generation += 1;
                self.library = None;
                self.toggling_version = toggling_version;
                self.projecting = None;
                self.central.update(cx, |m, cx| m.set_projecting(false, cx));
                self.results = Projection::default();
                self.list.update(cx, |list, cx| {
                    list.set_cards(vec![], cx);
                    list.set_loading(true, cx);
                });
            }
        }
        let ready = self.library.is_some();
        self.dock.update(cx, |dock, cx| dock.set_ready(ready, cx));
        cx.notify();
    }

    fn sync_field(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.input.read(cx).value().as_ref() != self.view.q {
            self.input.update(cx, |field, cx| {
                field.set_value(self.view.q.clone(), window, cx)
            });
        }
    }

    fn apply(&mut self, view: View, window: &mut Window, cx: &mut Context<Self>) {
        if self.view.installed != view.installed {
            self.list.update(cx, |list, cx| list.clear_selection(cx));
        }
        if view.presentation != self.view.presentation {
            self.list
                .update(cx, |list, cx| list.set_presentation(view.presentation, cx));
        }
        self.view = view;
        self.sync_field(window, cx);
        self.project(false, cx);
    }

    pub(super) fn open_queue(
        &mut self,
        queue: crate::views::dashboard::Queue,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut view = View::parse(queue.filter());
        view.presentation = self.view.presentation;
        self.list.update(cx, |list, cx| list.clear_selection(cx));
        self.apply(view, window, cx);
    }

    fn no_matches(&self, library: &Library) -> bool {
        !library.rows.is_empty() && self.results.matches.is_empty() && self.projecting.is_none()
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut view = self.view.clone();
        view.q.clear();
        view.tags.clear();
        view.repo = None;
        view.installed = Installed::All;
        self.apply(view, window, cx);
        // Both clear buttons disappear. Keep the next keystroke in the query.
        window.focus(&self.input.read(cx).focus_handle(cx), cx);
    }

    fn project(&mut self, debounce: bool, cx: &mut Context<Self>) {
        let Some(library) = self.library.clone() else {
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        let view = self.view.clone();
        let platform_model = self.platforms.read(cx);
        let platforms: HashMap<_, _> = platform_model
            .agents()
            .iter()
            .map(|a| {
                let platform = PlatformRef::new(a.id.clone(), a.display_name.clone());
                (a.id.clone(), platform)
            })
            .collect();
        let destinations: Vec<_> = crate::views::platform_targets::install_destinations(
            platform_model.agents(),
            platform_model.visibility(),
            &[],
        )
        .into_iter()
        .map(|(id, label)| {
            let name = label.map_or_else(
                || t(keys::platformTargets::universalShortLabel),
                |label| label.to_owned().into(),
            );
            cards::PlatformToggleTarget {
                platform: PlatformRef::new(id.to_owned(), name),
                icon_id: label
                    .is_none()
                    .then(|| crate::views::platform_targets::UNIVERSAL_TARGET_ID.into()),
            }
        })
        .collect();
        let toggling = self.central.read(cx).active_toggles();
        let build = cards::builder(library.clone(), platforms, destinations, toggling);
        let initial = self
            .central
            .update(cx, |model, _| model.take_initial(&library));
        if let Some(first) = initial.filter(|first| !debounce && first.accepts(&view)) {
            self.projecting = None;
            self.results = first.projection;
            let cards = cards::Cards::initial(first.rows, build);
            self.list.update(cx, |list, cx| cards.install(list, cx));
            self.central.update(cx, |m, cx| m.set_projecting(false, cx));
            perf::mark("central-default-installed");
            cx.notify();
            return;
        }
        let sample = debounce
            .then(|| perf::page_search_input(PerfPage::Central))
            .flatten();
        let timer = debounce.then(|| cx.background_executor().timer(super::SEARCH_DEBOUNCE));
        let prepare = cx.background_spawn(async move {
            if let Some(timer) = timer {
                timer.await;
            }
            cards::prepare(&library, &view, build)
        });
        self.central.update(cx, |m, cx| m.set_projecting(true, cx));
        self.projecting = Some(cx.spawn(async move |this, cx| {
            let (results, cards) = prepare.await;
            this.update(cx, |page, cx| {
                if generation != page.generation {
                    return;
                }
                page.results = results;
                page.list.update(cx, |list, cx| cards.install(list, cx));
                page.projecting = None;
                page.central.update(cx, |m, cx| m.set_projecting(false, cx));
                if let Some(sample) = sample {
                    perf::search_results_applied(sample);
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    pub(super) fn search_field(&self) -> &Entity<InputState> {
        &self.input
    }

    pub fn palette_actions(page: &Entity<Self>, cx: &App) -> Vec<PaletteAction> {
        let current = page.read(cx);
        let ready = current.library.is_some();
        let input = CentralPaletteInput {
            can_save_current: current.can_save(cx),
            create_tag_group: ready && !current.central.read(cx).editing(),
            group: ready.then_some(current.view.group),
            clear_central: ready && !current.central.read(cx).mutating(),
        };
        let page = page.downgrade();
        input.bind(move |command, window, cx| {
            page.update(cx, |page, cx| page.command(command, window, cx))
                .ok();
        })
    }

    fn command(&mut self, command: CentralCommand, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            CentralCommand::PreviewClearCentral => self.preview_clear(window, cx),
            CentralCommand::Refresh => {
                let target = self.current_target.clone();
                let rescanned = gate(self.target.read(cx).state()) == Gate::Live
                    && self
                        .platforms
                        .update(cx, |model, cx| model.rescan_for(Some(target), cx));
                if !rescanned {
                    self.central.update(cx, |model, cx| model.reload(cx));
                }
            }
            CentralCommand::GroupBy(mode) => {
                self.view.group = mode;
                self.project(false, cx);
            }
            CentralCommand::SaveCurrentView { default_name } if self.can_save(cx) => self.prompt(
                edits::Prompt::Save(self.view.encode()),
                default_name,
                window,
                cx,
            ),
            CentralCommand::CreateTagGroup => {
                self.prompt(edits::Prompt::Group, t(v::tagGroupsNameDefault), window, cx)
            }
            _ => {}
        }
    }

    fn empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let page = cx.entity().downgrade();
        EmptyState::new("central-empty", t(keys::empty::welcomeTitle))
            .description(t(keys::empty::welcomeDesc))
            .action(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(spacing::SM)
                    .child(
                        Button::new("central-settings", t(keys::empty::goToSettings)).on_click(
                            move |_, _, cx| {
                                page.update(cx, |_, cx| cx.emit(Route::Settings)).ok();
                            },
                        ),
                    )
                    .child(
                        div()
                            .debug_selector(|| "central-check-residue".into())
                            .child(
                                Button::new("residue", t(c::clearAll::emptyStateButton)).on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.preview_clear(window, cx)
                                    }),
                                ),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let page = cx.entity().downgrade();
        let retry = page.clone();
        match gate(self.target.read(cx).state()) {
            Gate::Pending => return self.list.clone().into_any_element(),
            Gate::Checking => {
                return EmptyState::new("central-checking", t(c::sshReachability::checking))
                    .into_any_element()
            }
            Gate::Offline => {
                return EmptyState::new("central-offline", t(c::sshReachability::unreachable))
                    .error(true)
                    .action(
                        div()
                            .flex()
                            .gap(spacing::SM)
                            .child(
                                Button::new("central-retry-ssh", t(c::sshReachability::retry))
                                    .on_click(move |_, _, cx| {
                                        retry
                                            .update(cx, |this, cx| {
                                                this.retrying = true;
                                                this.target.update(cx, |target, cx| {
                                                    target.retry_probe(cx)
                                                });
                                            })
                                            .ok();
                                    }),
                            )
                            .child(
                                Button::new(
                                    "central-ssh-settings",
                                    t(c::sshReachability::openSettings),
                                )
                                .on_click(move |_, _, cx| {
                                    page.update(cx, |_, cx| cx.emit(Route::Settings)).ok();
                                }),
                            ),
                    )
                    .into_any_element()
            }
            Gate::Live => {}
        }
        if let CentralListState::Failed(error) = self.central.read(cx).state() {
            let model = self.central.clone();
            return EmptyState::new(
                "central-error",
                t_with(
                    c::refreshError,
                    &[("error", i18n::format_backend_error(error).as_ref())],
                ),
            )
            .error(true)
            .action(
                Button::new("central-retry", t(keys::common::retry))
                    .on_click(move |_, _, cx| model.update(cx, |model, cx| model.reload(cx))),
            )
            .into_any_element();
        }
        if let Some(library) = &self.library {
            if library.rows.is_empty() {
                return self.empty(cx);
            }
            if self.no_matches(library) {
                return div()
                    .size_full()
                    .debug_selector(|| "central-no-match".into())
                    .child(
                        EmptyState::new("central-filtered", t(v::groupByEmpty)).action(
                            div().debug_selector(|| "central-clear".into()).child(
                                Button::new("central-clear", t(v::selectionClear))
                                    .primary()
                                    .on_click(move |_, window, cx| {
                                        page.update(cx, |this, cx| this.clear(window, cx)).ok();
                                    }),
                            ),
                        ),
                    )
                    .into_any_element();
            }
        }
        self.list.clone().into_any_element()
    }
}

impl Render for CentralPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let progress = self.central.read(cx).progress();
        let open = self.facet_panel.read(cx).is_open(window, cx);
        let mut page = div()
            .flex()
            .flex_col()
            .relative()
            .size_full()
            .child(self.header(open, cx));
        if let Some(error) = self.feedback.error() {
            page = page.child(
                div()
                    .text_role(TextRole::Body)
                    .px(spacing::PAGE)
                    .text_color(tokens.danger)
                    .child(error.clone()),
            );
        }
        let mut body = div().id("central-body").flex().flex_1().min_h_0();
        let mut results = div().flex().flex_col().flex_1().min_w_0().min_h_0();
        if let Some(lib) = &self.library {
            if open {
                body = body.child(self.facets(lib, cx));
            }
            results = results.child(self.toolbar(lib, cx));
        }
        let viewport = div()
            .debug_selector(|| "central-results".into())
            .relative()
            .flex_1()
            .min_h_0()
            .child(self.body(cx))
            .children(self.bulk_dock(cx));
        page.child(body.child(results.child(viewport)))
            .children(progress.map(|(ratio, failed)| {
                div()
                    .id("central-progress")
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h(geo::DIVIDER)
                    .role(Role::ProgressIndicator)
                    .aria_label(t(keys::sidebar::centralSkills))
                    .aria_numeric_value(f64::from(ratio * 100.))
                    .aria_min_numeric_value(0.)
                    .aria_max_numeric_value(100.)
                    .child(div().h_full().w(gpui::relative(ratio)).bg(if failed {
                        tokens.danger
                    } else {
                        tokens.accent
                    }))
            }))
    }
}
