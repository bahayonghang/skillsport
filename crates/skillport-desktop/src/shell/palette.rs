//! The `Ctrl+K` command palette: global search (skills, platforms, projects),
//! "Go to" pages and commands in one modal (1.x `GlobalSearchDialog` +
//! Central `CommandPalette` + `centralPaletteActions`).
//!
//! Search runs on a background thread. Typing is coalesced: at most one
//! search is in flight; keys typed meanwhile collapse into one follow-up
//! search for the latest text, and only the latest query's results are
//! applied. No timer sits in the input path (a timer debounce would spend
//! most of the 50 ms budget on Windows' ~15.6 ms timer granularity).
//!
//! Pages contribute commands through [`PaletteAction`]
//! (`shell/pages.rs::Pages::palette_actions`); the shell adds its own.

mod central;
mod corpus;
pub mod perf_drive;
mod view;

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    actions, App, AppContext as _, Context, Entity, Focusable as _, ScrollHandle, SharedString,
    Subscription, Task, Window,
};

pub use central::{
    central_palette_actions, CentralCommand, CentralPaletteInput, CentralPaletteItem, GroupByMode,
};
pub use corpus::{action_docs, page_docs, platform_docs, project_docs, skill_docs, SkillIndex};

use super::route::Route;
use super::search::{search, Corpus, GroupResult, SearchDoc, SearchGroup, SearchHit};
use crate::i18n::{format_backend_error, keys, t};
use crate::models::central::{CentralListState, CentralModel};
use crate::models::platforms::PlatformModel;
use crate::models::projects::ProjectsModel;
use crate::perf;
use crate::theme::tokens::palette as geo;
use crate::ui::{close_dialog, input_state, Dialog, IconName, InputEvent, InputState};

actions!(palette, [SelectNext, SelectPrev, Run]);

/// The overlay key of the palette dialog.
pub const DIALOG_KEY: &str = "command-palette";

pub type PaletteHandler = Rc<dyn Fn(&mut Window, &mut App)>;
pub type Navigate = Rc<dyn Fn(Route, &mut Window, &mut App)>;

/// One command in the palette's "Actions" group.
#[derive(Clone)]
pub struct PaletteAction {
    /// Unique among the actions shown together (`refresh-central`).
    pub id: SharedString,
    pub label: SharedString,
    /// Extra search terms (1.x cmdk `keywords`).
    pub keywords: Vec<SharedString>,
    pub icon: IconName,
    /// A registry combo shown as key caps (`ctrl-b`).
    pub shortcut: Option<&'static str>,
    /// Runs after the palette has closed and focus has returned.
    pub run: PaletteHandler,
}

impl PaletteAction {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        icon: IconName,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            keywords: Vec::new(),
            icon,
            shortcut: None,
            run: Rc::new(run),
        }
    }

    pub fn keywords(mut self, keywords: impl IntoIterator<Item = SharedString>) -> Self {
        self.keywords = keywords.into_iter().collect();
        self
    }

    pub fn shortcut(mut self, combo: &'static str) -> Self {
        self.shortcut = Some(combo);
        self
    }
}

/// What the shell hands the palette when it opens.
pub struct PaletteInput {
    pub central: Entity<CentralModel>,
    pub skill_index: SkillIndex,
    /// Shell commands first, then the current page's.
    pub actions: Vec<PaletteAction>,
    pub platforms: Entity<PlatformModel>,
    pub projects: Entity<ProjectsModel>,
    pub navigate: Navigate,
}

/// The Central skills source as the palette shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillsStatus {
    Loading,
    Failed(String),
    Ready,
}

pub struct CommandPalette {
    input: Entity<InputState>,
    central: Entity<CentralModel>,
    skill_index: SkillIndex,
    /// Actions and pages are fixed for this opening.
    entries: Arc<[SearchDoc]>,
    collections: Arc<[SearchDoc]>,
    collection_binding: Option<(String, u64)>,
    collection_load: Option<Task<()>>,
    platforms: Arc<[SearchDoc]>,
    projects: Arc<[SearchDoc]>,
    skills: Arc<[SearchDoc]>,
    actions: HashMap<SharedString, PaletteAction>,
    pages: HashMap<SharedString, Route>,
    navigate: Navigate,
    query: String,
    results: Vec<GroupResult>,
    highlight: usize,
    generation: u64,
    perf_generation: u64,
    in_flight: Option<Task<()>>,
    queued: bool,
    pub(super) scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

/// Open the palette in `window` and focus its search field.
pub fn open(input: PaletteInput, window: &mut Window, cx: &mut App) -> Entity<CommandPalette> {
    let palette = cx.new(|cx| CommandPalette::new(input, window, cx));
    Dialog::new(DIALOG_KEY, t(keys::palette::title))
        .width(geo::PALETTE_W)
        .body(palette.clone())
        .open(window, cx);
    let field = palette.read(cx).input.read(cx).focus_handle(cx);
    window.focus(&field, cx);
    palette
}

impl CommandPalette {
    fn new(input: PaletteInput, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = input_state(t(keys::palette::placeholder), window, cx);
        let (page_docs, pages) = page_docs();
        let entries: Arc<[SearchDoc]> = action_docs(&input.actions)
            .into_iter()
            .chain(page_docs)
            .collect();
        let skills = input
            .central
            .read(cx)
            .skills()
            .map(|skills| input.skill_index.docs(skills))
            .unwrap_or_else(|| Arc::from(Vec::new()));
        let subscriptions = vec![
            cx.subscribe(&field, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.on_query_changed(cx);
                }
            }),
            cx.observe(&input.central, |this, _, cx| this.on_central_changed(cx)),
            cx.observe(&input.platforms, |this, source, cx| {
                let docs = platform_entries(source.read(cx));
                if this.platforms.as_ref() != docs {
                    this.platforms = docs.into();
                    this.source_changed(cx);
                }
            }),
            cx.observe(&input.projects, |this, source, cx| {
                let docs = project_docs(source.read(cx).projects());
                if this.projects.as_ref() != docs {
                    this.projects = docs.into();
                    this.source_changed(cx);
                }
            }),
        ];
        let mut palette = Self {
            input: field,
            central: input.central,
            skill_index: input.skill_index,
            entries,
            collections: Arc::default(),
            collection_binding: None,
            collection_load: None,
            platforms: platform_entries(input.platforms.read(cx)).into(),
            projects: project_docs(input.projects.read(cx).projects()).into(),
            skills,
            actions: input
                .actions
                .into_iter()
                .map(|action| (action.id.clone(), action))
                .collect(),
            pages,
            navigate: input.navigate,
            query: String::new(),
            results: Vec::new(),
            highlight: 0,
            generation: 0,
            perf_generation: 0,
            in_flight: None,
            queued: false,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        };
        // Nothing typed yet: each group's first entries, computed in place.
        palette.results = search(&palette.corpus(), "");
        if let Some(shared) = cx.try_global::<super::collections::Shared>() {
            let model = shared.0.clone();
            model.update(cx, |m, cx| m.prepare(cx));
            palette
                ._subscriptions
                .push(cx.observe(&model, |this, model, cx| {
                    this.load_collections(model, cx);
                }));
            palette.load_collections(model, cx);
        }
        palette
    }

    fn load_collections(
        &mut self,
        model: Entity<crate::models::collections::CollectionsModel>,
        cx: &mut Context<Self>,
    ) {
        let next = model.read(cx).live(cx).then(|| model.read(cx).binding());
        if self.collection_binding == next {
            return;
        }
        self.collection_binding = next.clone();
        self.collection_load = None;
        if !self.collections.is_empty() {
            self.collections = Arc::default();
            self.source_changed(cx);
        }
        let Some(binding) = next else { return };
        let task = model.read(cx).palette(cx);
        let docs = cx.background_spawn(async move {
            let rows = task.await.ok()?;
            Some(
                rows.into_iter()
                    .map(|row| {
                        SearchDoc::new(
                            SearchGroup::Collections,
                            row.id,
                            row.name,
                            row.description,
                            &[],
                        )
                    })
                    .collect::<Arc<[_]>>(),
            )
        });
        self.collection_load = Some(cx.spawn(async move |this, cx| {
            let Some(docs) = docs.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if this.collection_binding.as_ref() == Some(&binding) && !docs.is_empty() {
                    this.collections = docs;
                    this.source_changed(cx);
                }
            });
        }));
    }

    fn corpus(&self) -> Corpus {
        Corpus::new(vec![
            self.entries.clone(),
            self.skills.clone(),
            self.collections.clone(),
            self.platforms.clone(),
            self.projects.clone(),
        ])
    }

    pub fn input(&self) -> &Entity<InputState> {
        &self.input
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn results(&self) -> &[GroupResult] {
        &self.results
    }

    /// A search for the current text is still running.
    pub fn is_searching(&self) -> bool {
        self.in_flight.is_some()
    }

    /// Indexed skills (0 until Central has loaded).
    pub fn skill_count(&self) -> usize {
        self.skills.len()
    }

    pub fn skills_status(&self, cx: &App) -> SkillsStatus {
        match self.central.read(cx).state() {
            CentralListState::Loading if self.skills.is_empty() => SkillsStatus::Loading,
            CentralListState::Failed(error) if self.skills.is_empty() => {
                SkillsStatus::Failed(format_backend_error(error).to_string())
            }
            _ => SkillsStatus::Ready,
        }
    }

    pub fn hits(&self) -> impl Iterator<Item = &SearchHit> {
        self.results.iter().flat_map(|group| group.hits.iter())
    }

    pub fn highlighted(&self) -> Option<&SearchHit> {
        if self.is_searching() {
            return None;
        }
        self.hits().nth(self.highlight)
    }

    pub fn highlight_index(&self) -> usize {
        self.highlight
    }

    fn on_query_changed(&mut self, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().to_string();
        if text == self.query {
            return;
        }
        self.query = text;
        // `--perf-report` (W0-07): input -> first frame showing its results.
        self.perf_generation = perf::search_input();
        self.schedule_search(cx);
    }

    // A change in the source invalidates an in-flight result just like a keystroke.
    fn schedule_search(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        cx.notify();
        if self.in_flight.is_some() {
            self.queued = true;
        } else {
            self.start_search(cx);
        }
    }

    fn on_central_changed(&mut self, cx: &mut Context<Self>) {
        let docs = self
            .central
            .read(cx)
            .skills()
            .map(|skills| self.skill_index.docs(skills))
            .unwrap_or_default();
        if !Arc::ptr_eq(&docs, &self.skills) {
            self.skills = docs;
            self.source_changed(cx);
        }
        cx.notify();
    }

    fn source_changed(&mut self, cx: &mut Context<Self>) {
        self.results.clear();
        self.schedule_search(cx);
    }

    fn start_search(&mut self, cx: &mut Context<Self>) {
        let generation = self.generation;
        let perf_generation = self.perf_generation;
        let query = self.query.clone();
        let corpus = self.corpus();
        let work = cx.background_spawn(async move { search(&corpus, &query) });
        self.in_flight = Some(cx.spawn(async move |this, cx| {
            let results = work.await;
            this.update(cx, |palette, cx| {
                palette.finish_search(generation, perf_generation, results, cx)
            })
            .ok();
        }));
    }

    fn finish_search(
        &mut self,
        generation: u64,
        perf_generation: u64,
        results: Vec<GroupResult>,
        cx: &mut Context<Self>,
    ) {
        self.in_flight = None;
        if generation == self.generation {
            self.results = results;
            self.highlight = 0;
            self.scroll.scroll_to_item(0);
            perf::search_results_applied(perf_generation);
            cx.notify();
        }
        if std::mem::take(&mut self.queued) {
            self.start_search(cx);
        }
    }

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self.hits().count();
        if count == 0 {
            return;
        }
        let next = (self.highlight as isize + delta).rem_euclid(count as isize) as usize;
        self.highlight = next;
        self.scroll
            .scroll_to_item(view::child_index(&self.results, next));
        cx.notify();
    }

    pub fn select_next(&mut self, cx: &mut Context<Self>) {
        self.step(1, cx);
    }

    pub fn select_prev(&mut self, cx: &mut Context<Self>) {
        self.step(-1, cx);
    }

    /// Run the entry at `index` (flat over the groups): close, then act.
    pub fn run_index(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_searching() || self.input.read(cx).value() != self.query {
            return;
        }
        let Some(hit) = self.hits().nth(index).cloned() else {
            return;
        };
        let target = match hit.group {
            SearchGroup::Actions => self
                .actions
                .get(&hit.key)
                .map(|a| Target::Run(a.run.clone())),
            SearchGroup::Pages => self.pages.get(&hit.key).cloned().map(Target::Go),
            SearchGroup::Skills => Some(Target::Go(Route::Skill(
                crate::models::detail::SkillKey::central(hit.key.to_string()),
            ))),
            SearchGroup::Platforms => Some(Target::Go(Route::Platform(hit.key.clone()))),
            SearchGroup::Projects => Some(Target::Go(Route::Project(hit.key.clone()))),
            SearchGroup::Collections => {
                let model = cx.global::<super::collections::Shared>().0.clone();
                if !model.read(cx).live(cx)
                    || Some(model.read(cx).binding()) != self.collection_binding
                {
                    return;
                }
                model.update(cx, |m, cx| m.choose_from_search(hit.key.to_string(), cx));
                Some(Target::Go(Route::Collections))
            }
        };
        let Some(target) = target else { return };
        close_dialog(DIALOG_KEY, window, cx);
        match target {
            Target::Run(run) => run(window, cx),
            Target::Go(route) => (self.navigate)(route, window, cx),
        }
    }

    pub fn run_highlighted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run_index(self.highlight, window, cx);
    }

    fn retry_central(&mut self, cx: &mut Context<Self>) {
        self.central.update(cx, |model, cx| model.reload(cx));
    }
}

fn platform_entries(platforms: &PlatformModel) -> Vec<SearchDoc> {
    platform_docs(
        platforms.agents(),
        platforms.visibility(),
        platforms.counts(),
    )
}

enum Target {
    Run(PaletteHandler),
    Go(Route),
}
