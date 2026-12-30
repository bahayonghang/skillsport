//! The Settings page (`#192`, `#202`): a 56 px `PageHeader` with an inline live
//! search field (stacking cleanly when narrow), a 44 px wrapping 3-tab
//! `Segmented::tabs` strip (`General & Appearance`, `Skills & Platforms`,
//! `Connections & Integrations`), and a scrolling detail column sharing a
//! unified centered `1120 px` outer frame (`1072 px` card inner width) inside a
//! full-width scroll viewport (`>= 1080 px` enables balanced multi-column
//! layouts).
//!
//! - Categories and searchable entries come from `views::settings` (with
//!   section container ownership decoupled from collapsible expander ownership).
//! - Collapsible expander state is `settings_sections_collapsed_v2` (default: open).
//! - A search result (click or `Enter`) switches tabs, opens the owning
//!   collapsible expander (if any), centres the row, and starts the full
//!   [`HIGHLIGHT`] timer once the target actually mounts and settles.
//! - `Ctrl+F` / `/` focuses the inline search box; `Esc` clears it and restores
//!   keyboard focus.

mod about;
mod appearance;
mod connections;
mod fonts;
mod integrations;
mod platforms;
pub(crate) use platforms::{close_platform_drawer, open_platform_drawer};
mod search_results;
mod shared;
mod sources;
pub(crate) use sources::update_mode_select;
mod sync;
mod target_form;
mod updates;

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    point, AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, KeyDownEvent, Keystroke, ParentElement as _, Pixels,
    Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, WeakEntity, Window,
};

use crate::core_state::CoreState;
use crate::i18n::{keys, t, t_with};
use crate::models::app_update::{AppUpdateModel, ReleaseSource};
use crate::models::appearance::AppearanceModel;
use crate::models::platforms::PlatformModel;
use crate::models::settings::SettingsModel;
use crate::models::settings_data::RemoteTargetsModel;
use crate::models::settings_data::{
    CoreSettingsDataSource, IntegrationsModel, SettingsDataSource, SkillSourcesModel,
};
use crate::models::target::TargetModel;
use crate::theme;
use crate::theme::tokens::{settings as geo, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{search_input, InputEvent, InputState, PageHeader, Segmented};
use crate::views::settings::{
    catalog::expander, centered_offset, detail_width, entry, is_wide_detail, search, Category, Hit,
};

pub use fonts::{FontCatalog, FontField, InstalledFonts};

/// How long a search jump keeps its highlight.
pub const HIGHLIGHT: Duration = Duration::from_millis(1800);

/// What the page reads besides the global models.
pub struct SettingsPageDeps {
    pub updates: Entity<AppUpdateModel>,
    pub auto_check: bool,
    /// The app data folder (About).
    pub data_dir: PathBuf,
    /// Installed font families (font names are checked against it).
    pub fonts: FontCatalog,
    pub core: CoreState,
    /// Optional override for deterministic async/failure tests; `None` uses `CoreSettingsDataSource`.
    pub data_source: Option<std::sync::Arc<dyn SettingsDataSource>>,
    pub platforms: Entity<PlatformModel>,
    pub target: Entity<TargetModel>,
}

impl SettingsPageDeps {
    pub fn production(
        core: CoreState,
        platforms: Entity<PlatformModel>,
        target: Entity<TargetModel>,
        cx: &mut App,
    ) -> Self {
        Self {
            updates: cx.new(|_| AppUpdateModel::new(std::sync::Arc::new(ReleaseSource))),
            auto_check: !crate::perf::enabled() && crate::updater::automatic_check_enabled(),
            data_dir: skillport_core::paths::app_data_dir(),
            fonts: fonts::system_catalog(),
            core,
            data_source: None,
            platforms,
            target,
        }
    }
}

fn centered_frame(child: impl IntoElement) -> gpui::Div {
    gpui::div()
        .flex()
        .flex_row()
        .justify_center()
        .w_full()
        .min_w_0()
        .child(child)
}

/// Whether `keystroke` should focus the Settings inline search box.
/// `Ctrl+F` always matches; `/` matches only when not typing in an input.
pub(crate) fn handles_search_shortcut(keystroke: &Keystroke, typing: bool, cx: &App) -> bool {
    let m = &keystroke.modifiers;
    let ctrl_f = keystroke.key.eq_ignore_ascii_case("f")
        && (m.control || m.secondary(cx))
        && !m.alt
        && !m.shift;
    let slash = keystroke.key == "/" && !typing && !m.control && !m.alt && !m.platform;
    ctrl_f || slash
}

struct HighlightState {
    id: &'static str,
    generation: u64,
    timer_started: bool,
}

pub struct SettingsPage {
    this: WeakEntity<Self>,
    focus: FocusHandle,
    restore_focus: Option<FocusHandle>,
    category: Category,
    settings: Entity<SettingsModel>,
    appearance: Entity<AppearanceModel>,
    deps: SettingsPageDeps,
    pub(super) sources: Entity<SkillSourcesModel>,
    integrations: Entity<IntegrationsModel>,
    show_builtin: bool,
    platforms: platforms::State,
    connections: Entity<RemoteTargetsModel>,
    search: Option<Entity<InputState>>,
    query: SharedString,
    hits: Vec<Hit>,
    active_hit: usize,
    /// Highlighted entry and its generation; the 1.8 s timer starts only after
    /// the target's `anchor()` actually paints so async-loaded sections never
    /// burn the highlight window before mounting.
    highlight: Option<HighlightState>,
    highlight_generation: u64,
    highlight_task: Option<Task<()>>,
    /// The `(entry_id, generation)` to centre and arm highlight fade for on mount.
    center: Option<(&'static str, u64)>,
    center_pending: Rc<Cell<bool>>,
    status: Option<SharedString>,
    scroll: ScrollHandle,
    page_width: Rc<Cell<Option<Pixels>>>,
    pub(crate) fonts: fonts::FontState,
    _subscriptions: Vec<Subscription>,
}

impl SettingsPage {
    fn data_source(&self) -> std::sync::Arc<dyn SettingsDataSource> {
        self.deps.data_source.clone().unwrap_or_else(|| {
            std::sync::Arc::new(CoreSettingsDataSource::new(self.deps.core.clone()))
        })
    }

    pub fn new(deps: SettingsPageDeps, cx: &mut Context<Self>) -> Self {
        let settings = SettingsModel::global(cx);
        let appearance = AppearanceModel::global(cx);
        let source = deps
            .data_source
            .clone()
            .unwrap_or_else(|| std::sync::Arc::new(CoreSettingsDataSource::new(deps.core.clone())));
        let integrations = IntegrationsModel::create(source.clone(), cx);
        let platforms = platforms::State::new(source.clone(), deps.platforms.clone(), cx);
        let connections = RemoteTargetsModel::create(source.clone(), deps.target.clone(), cx);
        let sources = sources::create(source, cx);
        let subscriptions = vec![
            cx.observe(&deps.updates, |_, _, cx| cx.notify()),
            cx.subscribe(
                &deps.target,
                |page, _, _: &crate::models::target::TargetSwitched, cx| {
                    // Directory reads and mutations are target-scoped. Drop the
                    // old entity so outstanding results cannot populate a new target.
                    page.sources = sources::create(page.data_source(), cx);
                    cx.notify();
                },
            ),
            cx.observe(&connections, |_, _, cx| cx.notify()),
            cx.observe(&platforms.model, |_, _, cx| cx.notify()),
            cx.observe(&integrations, |_, _, cx| cx.notify()),
            cx.observe(&settings, |_, _, cx| cx.notify()),
            cx.observe(&appearance, |_, _, cx| cx.notify()),
        ];
        Self {
            this: cx.weak_entity(),
            focus: cx.focus_handle(),
            restore_focus: None,
            category: Category::DEFAULT,
            settings,
            appearance,
            deps,
            sources,
            integrations,
            show_builtin: false,
            platforms,
            connections,
            search: None,
            query: SharedString::default(),
            hits: Vec::new(),
            active_hit: 0,
            highlight: None,
            highlight_generation: 0,
            highlight_task: None,
            center: None,
            center_pending: Rc::new(Cell::new(false)),
            status: None,
            scroll: ScrollHandle::new(),
            page_width: Rc::new(Cell::new(None)),
            fonts: fonts::FontState::default(),
            _subscriptions: subscriptions,
        }
    }

    pub fn category(&self) -> Category {
        self.category
    }

    /// Use the same explicit preview and confirmation steps as Connections.
    pub(super) fn quick_migrate(
        &mut self,
        target: Option<&skillport_core::targets::TargetSummary>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(target) = target {
            self.reveal("target-sync", window, cx);
            sync::open(&self.connections, target, window, cx);
        } else {
            self.reveal("target-ssh", window, cx);
        }
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn hits(&self) -> &[Hit] {
        &self.hits
    }

    /// The highlighted entry id while a jump highlight lasts.
    pub fn highlighted(&self) -> Option<&'static str> {
        self.highlight.as_ref().map(|h| h.id)
    }

    /// Focus the inline header search field, remembering previous focus for `Esc`.
    pub fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_search(window, cx);
        let Some(search) = self.search.clone() else {
            return;
        };
        let search_focus = search.read(cx).focus_handle(cx);
        if let Some(previous) = window.focused(cx) {
            if previous != search_focus {
                self.restore_focus = Some(previous);
            }
        }
        window.focus(&search_focus, cx);
    }

    /// Show `category` from its top.
    pub fn select_category(&mut self, category: Category, cx: &mut Context<Self>) {
        self.category = category;
        self.highlight = None;
        self.highlight_task = None;
        self.center = None;
        self.center_pending.set(false);
        self.scroll.set_offset(gpui::Point::default());
        cx.notify();
    }

    /// Set the search text (the field mirrors it).
    pub fn set_query(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_search(window, cx);
        if let Some(search) = self.search.clone() {
            if search.read(cx).value().as_ref() != query {
                search.update(cx, |state, cx| {
                    state.set_value(query.to_string(), window, cx)
                });
            }
        }
        self.apply_query(query, cx);
    }

    fn apply_query(&mut self, query: &str, cx: &mut Context<Self>) {
        if self.query.as_ref() == query {
            return;
        }
        self.query = SharedString::from(query.to_string());
        self.hits = search(query);
        self.active_hit = 0;
        self.status = (!query.trim().is_empty()).then(|| {
            t_with(
                keys::settingsPage::searchResults,
                &[("count", &self.hits.len().to_string())],
            )
        });
        cx.notify();
    }

    /// Jump to `id`: its category, its expander opened, centred, highlighted.
    /// Returns `false` for an unknown id.
    pub fn reveal(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(entry) = entry(id) else {
            return false;
        };
        self.set_query("", window, cx);
        self.category = entry.category;
        if let Some(owner) = entry.collapsible_owner() {
            if self.settings.read(cx).is_section_collapsed(owner) {
                self.settings.update(cx, |settings, cx| {
                    settings.set_section_collapsed(owner, false, cx)
                });
            }
        }
        self.highlight_generation += 1;
        let generation = self.highlight_generation;
        self.highlight_task = None;
        self.highlight = Some(HighlightState {
            id: entry.id,
            generation,
            timer_started: false,
        });
        self.center = Some((entry.id, generation));
        self.center_pending.set(true);
        self.status = Some(t_with(
            keys::settingsPage::searchJumped,
            &[
                ("title", t(entry.title).as_ref()),
                ("category", t(entry.category.title()).as_ref()),
            ],
        ));
        cx.notify();
        true
    }

    fn start_highlight_timer(&mut self, generation: u64, cx: &mut Context<Self>) {
        let Some(state) = self.highlight.as_mut() else {
            return;
        };
        if state.generation != generation || state.timer_started {
            return;
        }
        state.timer_started = true;
        self.highlight_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HIGHLIGHT).await;
            let _ = this.update(cx, |page, cx| {
                if page
                    .highlight
                    .as_ref()
                    .is_some_and(|h| h.generation == generation)
                {
                    page.highlight = None;
                    page.highlight_task = None;
                    cx.notify();
                }
            });
        }));
    }

    fn ensure_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.is_some() {
            return;
        }
        let state = crate::ui::input_state(t(keys::settingsPage::searchPlaceholder), window, cx);
        let subscription =
            cx.subscribe_in(
                &state,
                window,
                |page, state, event, window, cx| match event {
                    InputEvent::Change => {
                        let value = state.read(cx).value().to_string();
                        page.apply_query(&value, cx);
                    }
                    InputEvent::PressEnter { .. } => page.open_active_hit(window, cx),
                    _ => {}
                },
            );
        self._subscriptions.push(subscription);
        self.search = Some(state);
    }

    fn open_active_hit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(hit) = self.hits.get(self.active_hit).copied() {
            self.reveal(hit.entry.id, window, cx);
        }
    }

    fn on_page_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if handles_search_shortcut(&event.keystroke, super::app_shell::typing(window), cx) {
            self.focus_search(window, cx);
            cx.stop_propagation();
        }
    }

    fn on_search_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.hits.len();
        match event.keystroke.key.as_str() {
            "down" if count > 0 => self.active_hit = (self.active_hit + 1) % count,
            "up" if count > 0 => self.active_hit = (self.active_hit + count - 1) % count,
            "escape" => {
                if !self.query.is_empty() {
                    self.set_query("", window, cx);
                }
                if let Some(previous) = self.restore_focus.take() {
                    previous.focus(window, cx);
                } else {
                    self.focus.focus(window, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Whether `id` is the current highlight.
    pub(crate) fn is_highlighted(&self, id: &str) -> bool {
        self.highlighted() == Some(id)
    }

    /// Open state of an expander, and the toggle that persists it.
    /// Non-collapsible sections always read open and never write collapsed keys.
    pub(crate) fn expander_open(&self, id: &str, cx: &App) -> bool {
        !expander::is_collapsible(id) || !self.settings.read(cx).is_section_collapsed(id)
    }

    pub(crate) fn toggle_handler(
        &self,
        id: &'static str,
    ) -> impl Fn(bool, &mut Window, &mut App) + 'static {
        let settings = self.settings.clone();
        move |open, _, cx| {
            if !expander::is_collapsible(id) {
                return;
            }
            settings.update(cx, |settings, cx| {
                settings.set_section_collapsed(id, !open, cx);
            });
        }
    }

    /// The header's accessible name: title plus state.
    pub(crate) fn toggle_label(&self, title: &SharedString, open: bool) -> SharedString {
        let state = t(if open {
            keys::settingsPage::expanded
        } else {
            keys::settingsPage::collapsed
        });
        t_with(
            keys::settingsPage::expanderToggle,
            &[("title", title.as_ref()), ("state", state.as_ref())],
        )
    }

    /// Wrap the element of `id` so it is centred in the detail column on the
    /// paint after a jump and starts the full `1.8 s` highlight timer once
    /// actually mounted/settled.
    pub(crate) fn anchor(&self, id: &str, element: impl IntoElement) -> AnyElement {
        let Some((target, generation)) = self.center else {
            return element.into_any_element();
        };
        if entry(id).map(|e| e.id) != Some(target) || !self.center_pending.get() {
            return element.into_any_element();
        }
        let pending = self.center_pending.clone();
        let scroll = self.scroll.clone();
        let page = self.this.clone();
        gpui::div()
            .relative()
            .w_full()
            .child(element)
            .child(
                gpui::canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        if !pending.replace(false) {
                            return;
                        }
                        let viewport = scroll.bounds();
                        let offset = scroll.offset();
                        let y = centered_offset(
                            f32::from(viewport.origin.y),
                            f32::from(viewport.size.height),
                            f32::from(bounds.origin.y),
                            f32::from(bounds.size.height),
                            f32::from(offset.y),
                            f32::from(scroll.max_offset().y),
                        );
                        scroll.set_offset(point(offset.x, gpui::px(y)));
                        cx.defer(move |cx| {
                            let _ = page.update(cx, |page, cx| {
                                page.start_highlight_timer(generation, cx);
                            });
                        });
                        window.refresh();
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .into_any_element()
    }

    pub(super) fn detail_width(&self) -> f32 {
        self.page_width
            .get()
            .map_or(0., |width| detail_width(f32::from(width)))
    }

    pub(super) fn is_wide(&self) -> bool {
        is_wide_detail(self.detail_width())
    }

    fn render_search(
        &mut self,
        width: Option<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.ensure_search(window, cx);
        let state = self.search.clone().expect("search state");
        let mut container = gpui::div()
            .id("settings-search")
            .debug_selector(|| "settings-search".into())
            .min_w_0()
            .on_key_down(cx.listener(Self::on_search_key))
            .child(
                search_input("settings-search-input", &state)
                    .label(t(keys::settingsPage::searchLabel)),
            );
        container = match width {
            Some(w) => container.w(w).flex_shrink_0(),
            None => container.w_full(),
        };
        container.into_any_element()
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let page = cx.entity();
        let selected = Category::ALL
            .iter()
            .position(|c| *c == self.category)
            .unwrap_or(0);
        gpui::div()
            .id("settings-tabs-bar")
            .debug_selector(|| "settings-tabs-bar".into())
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_end()
            .w_full()
            .max_w(geo::DETAIL_MAX_W)
            .min_w_0()
            .min_h(geo::TABS_MIN_H)
            .px(spacing::PAGE)
            .child(
                Segmented::tabs("settings-tabs", t(keys::settingsPage::categoriesLabel))
                    .items(Category::ALL.into_iter().map(|c| t(c.title())))
                    .selected(selected)
                    .wraps()
                    .full_width()
                    .on_change(move |index, window, cx| {
                        let category = Category::ALL[index];
                        page.update(cx, |page, cx| {
                            page.set_query("", window, cx);
                            page.select_category(category, cx);
                        });
                    }),
            )
            .into_any_element()
    }

    fn render_category(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        match self.category {
            Category::GeneralAppearance => {
                let mut body = appearance::render(self, cx);
                body.extend(about::render(self, cx));
                body
            }
            Category::SkillsPlatforms => {
                let mut body = sources::render(self, cx);
                body.extend(platforms::render(self, window, cx));
                body
            }
            Category::ConnectionsIntegrations => {
                let mut body = connections::render(self, cx);
                body.extend(integrations::render(self, cx));
                body
            }
        }
    }
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let searching = !self.query.trim().is_empty();
        let heading = if searching {
            t(keys::settingsPage::searchLabel)
        } else {
            t(self.category.title())
        };
        // Ensure search input state exists before rendering the header closure.
        self.ensure_search(window, cx);
        let search_entity = cx.entity();
        let header = PageHeader::new("settings-header", t(keys::settings::title))
            .stack_actions_below(geo::SEARCH_MIN_W)
            .responsive_actions(move |available, window, cx| {
                let width = match available {
                    Some(avail) if avail < geo::SEARCH_MIN_W => None,
                    Some(avail) => Some(avail.clamp(geo::SEARCH_MIN_W, geo::SEARCH_MAX_W)),
                    None => Some(geo::SEARCH_DEFAULT_W),
                };
                vec![search_entity.update(cx, |page, cx| page.render_search(width, window, cx))]
            });

        let mut column = gpui::div()
            .id("settings-detail-column")
            .debug_selector(|| "settings-detail-column".into())
            .flex()
            .flex_col()
            .w_full()
            .max_w(geo::DETAIL_MAX_W)
            .min_w_0()
            .gap(geo::CARD_GAP)
            .px(spacing::PAGE)
            .pt(spacing::SM)
            .pb(spacing::PAGE);
        column = column.child(
            gpui::div()
                .id("settings-category-heading")
                .role(Role::Heading)
                .aria_label(heading.clone())
                .pb(spacing::SM)
                .flex()
                .flex_col()
                .child(gpui::div().text_role(TextRole::Title).child(heading))
                .children((!searching).then(|| {
                    gpui::div()
                        .text_role(TextRole::Meta)
                        .text_color(tokens.muted)
                        .child(t(self.category.description()))
                })),
        );
        let body = if searching {
            search_results::render(self, cx)
        } else {
            self.render_category(window, cx)
        };
        column = column.children(body);
        let errors = [
            self.settings.read(cx).last_error().map(str::to_string),
            self.appearance.read(cx).last_error().map(str::to_string),
        ];
        if let Some(error) = errors.into_iter().flatten().next() {
            column = column.child(
                gpui::div()
                    .id("settings-error")
                    .role(Role::Alert)
                    .text_role(TextRole::Meta)
                    .text_color(tokens.danger)
                    .child(t_with(keys::settingsPage::saveFailed, &[("error", &error)])),
            );
        }

        let width_probe = self.page_width.clone();
        let entity = cx.entity();
        gpui::div()
            .id("settings-page")
            .debug_selector(|| "settings-page".into())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_page_key))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .child(
                gpui::canvas(
                    move |bounds, _, cx| {
                        let width = bounds.size.width;
                        if width_probe.replace(Some(width)) != Some(width) {
                            entity.update(cx, |_, cx| cx.notify());
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(
                centered_frame(
                    gpui::div()
                        .flex()
                        .flex_col()
                        .w_full()
                        .max_w(geo::DETAIL_MAX_W)
                        .min_w_0()
                        .child(header),
                )
                .flex_shrink_0(),
            )
            .child(centered_frame(self.render_tabs(cx)).flex_shrink_0())
            .child(
                gpui::div()
                    .id("settings-detail")
                    .debug_selector(|| "settings-detail".into())
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(centered_frame(column)),
            )
            .child(
                gpui::div()
                    .id("settings-status")
                    .debug_selector(|| "settings-status".into())
                    .role(Role::Status)
                    .absolute()
                    .h_0()
                    .overflow_hidden()
                    .children(self.status.clone()),
            )
    }
}
