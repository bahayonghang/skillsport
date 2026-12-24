//! Local Projects and Discover share the sidebar model. Mount on first use.
use super::{app_shell::AppShell, facet_panel::FacetPanelState, route::Route};
use crate::{
    i18n::{
        self,
        keys::{self, projects as k},
        t, t_with,
    },
    models::{
        central::CentralModel,
        platforms::PlatformModel,
        projects::{Changed, Finished, Listed, ProjectsModel, ProjectsPhase, Step},
        settings::{ListPage, SettingsModel},
    },
    perf::{self, PerfPage},
    theme::{
        self,
        tokens::{size, spacing},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{
        self,
        skill_card::{CardList, CardListEvent, Presentation, ProjectAction, ProjectCard},
        BulkDock, Button, EmptyState, IconButton, IconName, InputEvent, InputState, PageHeader,
        Toast,
    },
    views::{
        platform_targets::CategoryVisibility,
        projects::{self as view, native, Blank, Chosen, Facet, Lock, Switchboard, View},
    },
};
use gpui::{
    div, AnyElement, App, AppContext as _, Context, Div, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Task, WeakEntity, Window,
};
use skillport_core::services::projects::ProjectDto;
use std::{cell::Cell, collections::HashMap, rc::Rc, sync::Arc, time::Duration};

mod batch;
mod bulk_dock;
mod detail;
mod groups;
mod header;
mod install;
mod install_many;
mod locations;
mod manage;
mod overview;
mod preview;
mod removal;
mod targets;

const DEBOUNCE: Duration = Duration::from_millis(25);

#[derive(Clone)]
struct Deps {
    shell: WeakEntity<AppShell>,
    model: Entity<ProjectsModel>,
    platforms: Entity<PlatformModel>,
    central: Entity<CentralModel>,
}

pub(super) struct Slot {
    deps: Deps,
    page: Option<Entity<Page>>,
}
impl Slot {
    pub fn new(
        shell: WeakEntity<AppShell>,
        model: Entity<ProjectsModel>,
        platforms: Entity<PlatformModel>,
        central: Entity<CentralModel>,
    ) -> Self {
        Self {
            deps: Deps {
                shell,
                model,
                platforms,
                central,
            },
            page: None,
        }
    }
    /// The skill search of an open project.
    pub fn search_field(&self, cx: &App) -> Option<Entity<InputState>> {
        self.page.as_ref().map(|page| page.read(cx).query.clone())
    }
    /// Zero while another project, or none, is open.
    pub fn toast_bottom_offset(&self, id: &SharedString, cx: &App) -> gpui::Pixels {
        let page = self.page.as_ref().map(|page| page.read(cx));
        page.filter(|page| page.id.as_ref() == Some(id))
            .map_or(gpui::Pixels::ZERO, |page| {
                page.dock.read(cx).toast_bottom_offset(cx)
            })
    }
    pub fn render(&mut self, route: &Route, w: &mut Window, cx: &mut App) -> AnyElement {
        let page = self
            .page
            .get_or_insert_with(|| cx.new(|cx| Page::new(self.deps.clone(), w, cx)));
        let id = match route {
            Route::Project(id) => Some(id.clone()),
            _ => None,
        };
        if page.read(cx).id != id {
            page.update(cx, |p, cx| p.show(id, w, cx));
        }
        page.clone().into_any_element()
    }
}

/// What decides which locations are shown, so that the core is asked again
/// only when that changes.
type Shown = (Vec<(String, String, String, bool)>, CategoryVisibility);

struct Page {
    deps: Deps,
    id: Option<SharedString>,
    // The project list.
    search: Entity<InputState>,
    rows: Vec<ProjectDto>,
    sizes: ui::FixedRows,
    scroll: ui::VirtualListScrollHandle,
    // One project.
    query: Entity<InputState>,
    facet_panel: Entity<FacetPanelState>,
    list: Entity<CardList<ProjectCard>>,
    dock: Entity<BulkDock<ProjectCard>>,
    /// The platform filter of each project.
    platform: HashMap<SharedString, SharedString>,
    facets: Vec<Facet>,
    active: usize,
    blank: Option<Blank>,
    /// Central as the cards were last asked for, and what was made of it.
    library: groups::Library,
    catalog: Option<groups::Prepared>,
    /// What the cards on screen were drawn from: a click means what it shows.
    board: Option<Arc<Switchboard>>,
    /// The selected cards by what the dock can do with them.
    chosen: Chosen,
    held: Option<locations::Held>,
    /// What failed of a batch, until the cards show the result.
    failed: Option<Vec<Step>>,
    arrival: Option<locations::Arrival>,
    shown: Shown,
    task: Option<Task<()>>,
    /// The page itself, for when what had the keyboard is not drawn any more.
    focus: FocusHandle,
}

fn meta(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Meta)
        .text_color(theme::tokens(cx).muted)
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(text.into())
}
fn row() -> Div {
    div().flex().items_center().gap(spacing::SM).min_w_0()
}

/// For the body of the dialog keyed `key`: close it, though it is `locked`,
/// once another target's projects are shown, and draw it again with the model.
fn close_with_target<V: 'static>(
    model: &Entity<ProjectsModel>,
    key: &'static str,
    locked: Rc<Cell<bool>>,
    w: &mut Window,
    cx: &mut Context<V>,
) {
    let epoch = model.read(cx).epoch;
    cx.observe_in(model, w, move |_, model, w, cx| {
        if model.read(cx).epoch != epoch {
            locked.set(false);
            ui::close_dialog(key, w, cx);
        }
        cx.notify();
    })
    .detach();
}

/// The project's locations as they can be used now.
fn board(model: &ProjectsModel, id: &str) -> Option<Switchboard> {
    let lock = if model.settling(id) {
        Some(Lock::Scan)
    } else {
        model.writing(id).then_some(Lock::Write)
    };
    let pending = model.pending(id);
    let pending = pending.map(|(skill, dir)| (skill.to_owned(), dir.clone()));
    Some(Switchboard::new(
        model.layout(id)?.clone(),
        lock,
        pending.collect(),
    ))
}

impl Page {
    fn new(deps: Deps, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = SettingsModel::global(cx);
        let presentation = super::pages::presentation(ListPage::Project, cx);
        let list = cx.new(|cx| {
            CardList::new("project-skills", presentation, cx)
                .selectable()
                .remember_folds()
                .perf_hooks(perf::measures(PerfPage::Project))
        });
        let dock = cx.new(|cx| BulkDock::new(list.clone(), w, cx));
        let search = ui::input_state(t(k::searchPlaceholder), w, cx);
        let query = ui::input_state(t(keys::platform::searchPlaceholder), w, cx);
        for field in [&search, &query] {
            cx.subscribe(field, |p, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    p.refresh(true, cx);
                }
            })
            .detach();
        }
        cx.observe_in(&settings, w, |p, _, w, cx| {
            let view = super::pages::presentation(ListPage::Project, cx);
            p.list
                .update(cx, |list, cx| list.show_presentation(view, cx));
            for (field, text) in [
                (&p.search, k::searchPlaceholder),
                (&p.query, keys::platform::searchPlaceholder),
            ] {
                field.update(cx, |s, cx| s.set_placeholder(t(text), w, cx));
            }
            p.refresh(false, cx);
        })
        .detach();
        let facet_panel = cx.new(FacetPanelState::new);
        cx.observe(&facet_panel, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(
            &list,
            w,
            |p, _, event: &CardListEvent<ProjectAction>, w, cx| match event {
                CardListEvent::Action { key, action } => match action {
                    ProjectAction::Detail => p.open_skill(key, w, cx),
                    ProjectAction::Locations => p.locations(key, w, cx),
                    ProjectAction::Remove => p.remove_skill(key, w, cx),
                },
                CardListEvent::PlatformToggle { key, platform_id } => {
                    p.switch(key, platform_id, w, cx)
                }
                CardListEvent::PresentationChanged(mode) => {
                    SettingsModel::global(cx)
                        .update(cx, |m, cx| m.set_presentation(ListPage::Project, *mode, cx));
                    cx.notify();
                }
                CardListEvent::SelectionChanged => {
                    p.sort_chosen(cx);
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe(&deps.model, |p, _, _: &Listed, cx| p.read_skills(cx))
            .detach();
        cx.subscribe_in(&deps.model, w, |p, _, event: &Finished, w, cx| {
            p.report(event, w, cx)
        })
        .detach();
        cx.observe(&deps.model, |p, model, cx| {
            if !model.read(cx).local {
                p.rows.clear();
                p.platform.clear();
                p.catalog = None;
                p.clear_cards(cx);
            }
            p.refresh(false, cx);
        })
        .detach();
        cx.observe(&deps.central, |p, central, cx| {
            let library = groups::Library::of(central.read(cx));
            if !p.library.same(&library) {
                p.library = library;
                if p.id.is_some() {
                    p.refresh(false, cx);
                }
            }
        })
        .detach();
        // The core decides which locations there are from these settings.
        cx.observe(&deps.platforms, |p, platforms, cx| {
            let shown = shown(platforms.read(cx));
            if p.shown != shown {
                p.shown = shown;
                p.read_skills(cx);
            }
        })
        .detach();
        cx.on_focus_lost(w, Self::take_focus).detach();
        let shown = shown(deps.platforms.read(cx));
        let library = groups::Library::of(deps.central.read(cx));
        let mut page = Self {
            deps,
            id: None,
            search,
            rows: vec![],
            sizes: ui::FixedRows::new(size::LIST_ROW),
            scroll: ui::VirtualListScrollHandle::new(),
            query,
            facet_panel,
            list,
            dock,
            platform: HashMap::new(),
            facets: vec![],
            active: 0,
            blank: None,
            library,
            catalog: None,
            board: None,
            chosen: Chosen::default(),
            held: None,
            failed: None,
            arrival: None,
            shown,
            task: None,
            focus: cx.focus_handle(),
        };
        page.refresh(false, cx);
        page
    }
    fn show(&mut self, id: Option<SharedString>, w: &mut Window, cx: &mut Context<Self>) {
        self.id = id;
        self.clear_cards(cx);
        self.query.update(cx, |s, cx| s.set_value("", w, cx));
        self.read_skills(cx);
        self.refresh(false, cx);
    }
    fn read_skills(&self, cx: &mut Context<Self>) {
        if let Some(id) = &self.id {
            self.deps.model.update(cx, |m, cx| m.load_skills(id, cx));
        }
    }
    fn clear_cards(&mut self, cx: &mut Context<Self>) {
        self.facets.clear();
        self.board = None;
        self.blank = None;
        self.held = None;
        self.failed = None;
        self.arrival = None;
        // Not `set_cards`: the folded groups stay folded.
        self.list.update(cx, |list, cx| list.set_groups(vec![], cx));
        self.sort_chosen(cx);
        self.sync_dock(cx);
    }
    /// `typed`: a search changed, so wait for the next key.
    fn refresh(&mut self, typed: bool, cx: &mut Context<Self>) {
        self.task = None;
        self.sync_dock(cx);
        cx.notify();
        if !self.deps.model.read(cx).local {
            return;
        }
        match self.id.clone() {
            Some(id) => self.list_skills(&id, typed, cx),
            None => self.list_projects(typed, cx),
        }
    }
    /// Filter the skills and build their cards off the UI thread.
    fn list_skills(&mut self, id: &SharedString, typed: bool, cx: &mut Context<Self>) {
        let model = self.deps.model.read(cx);
        let Some(board) = board(model, id) else {
            return;
        };
        let summaries = model.summaries(id);
        let (library, catalog) = (self.library.clone(), self.catalog.clone());
        let filter = View {
            platform: self.platform.get(id).cloned(),
            query: self.query.read(cx).value().to_string(),
        };
        let sample = typed
            .then(|| perf::page_search_input(PerfPage::Project))
            .flatten();
        let timer = typed.then(|| cx.background_executor().timer(DEBOUNCE));
        let work = cx.background_spawn(async move {
            if let Some(timer) = timer {
                timer.await;
            }
            let catalog = library.prepare(catalog);
            let central = library.central(catalog.as_ref());
            let shown = view::project(&board, &summaries, &central, &filter);
            (board, catalog, shown)
        });
        self.task = Some(cx.spawn(async move |this, cx| {
            let (board, catalog, shown) = work.await;
            this.update(cx, |p, cx| {
                p.board = Some(Arc::new(board));
                p.facets = shown.facets;
                p.active = shown.active;
                p.blank = shown.blank;
                p.catalog = catalog;
                let groups = p.groups(shown.installed, shown.available, cx);
                p.list.update(cx, |l, cx| l.set_groups(groups, cx));
                p.sort_chosen(cx);
                p.task = None;
                p.sync_dock(cx);
                p.show_failed(cx);
                if let Some(sample) = sample {
                    perf::search_results_applied(sample);
                }
                cx.notify();
            })
            .ok();
        }));
    }
    fn go(&self, route: Route, cx: &mut App) {
        self.deps
            .shell
            .update(cx, |shell, cx| shell.navigate(route, cx))
            .ok();
    }
}

fn shown(platforms: &PlatformModel) -> Shown {
    let agents = platforms.agents().iter();
    let agents = agents.map(|a| {
        (
            a.id.clone(),
            a.display_name.clone(),
            a.category.clone(),
            a.is_enabled,
        )
    });
    (agents.collect(), platforms.visibility())
}

impl Render for Page {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tell_arrival(w, cx);
        self.keep_focus(w, cx);
        self.content(w, cx).track_focus(&self.focus)
    }
}

impl Page {
    fn content(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let m = self.deps.model.read(cx);
        if !m.local {
            return div()
                .size_full()
                .child(EmptyState::new("project-local", t(k::localOnly)));
        }
        match m.phase() {
            ProjectsPhase::Loading => {
                div().child(ui::skeleton_rows("project-list-loading", 6, size::LIST_ROW))
            }
            ProjectsPhase::Failed(e) => div().size_full().child(
                EmptyState::new("project-list-error", i18n::format_backend_error(e))
                    .error(true)
                    .action(Button::new("retry", t(keys::common::refresh)).on_click(
                        cx.listener(|p, _, _, cx| p.deps.model.update(cx, |m, cx| m.reload(cx))),
                    )),
            ),
            ProjectsPhase::Ready => match self.id.clone() {
                Some(id) => self.detail(&id, w, cx),
                None => self.overview(cx),
            },
        }
    }
}
