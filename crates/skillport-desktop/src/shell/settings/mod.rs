//! The Settings page (W2-17, `#133`): a 232 px category rail with live search
//! and an adaptive centered scrolling detail column (up to 1280 px wide, with
//! balanced multi-column layouts at `>= 1080 px`) of setting cards and
//! whole-row expanders (`DESIGN.md` "Layout", `desktop-shell-settings.md` §2–3).
//!
//! - Categories and the searchable entries come from `views::settings`.
//! - Expander state is `settings_sections_collapsed_v2` (default: open).
//! - A search result (click or `Enter`) switches the category, opens the
//!   owning expander, centres the row in the detail column and highlights
//!   it for [`HIGHLIGHT`], announced through a status line.
//! - Below [`settings::NARROW_PAGE`](geo::NARROW_PAGE) the rail becomes a
//!   52 px icon strip and the search field moves to the top of the detail
//!   column.
//!
//! Each category's cards are built by its own module ([`appearance`],
//! [`about`], ...); see `w2-17.md` in the orchestrator notes for how another
//! ticket adds a card.

mod about;
mod appearance;
mod connections;
mod fonts;
mod integrations;
mod platforms;
pub(crate) use platforms::{close_platform_drawer, open_platform_drawer};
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
    point, AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window,
};

use crate::core_state::CoreState;
use crate::i18n::{keys, t, t_with};
use crate::models::app_update::{AppUpdateModel, ReleaseSource};
use crate::models::appearance::AppearanceModel;
use crate::models::platforms::PlatformModel;
use crate::models::settings::SettingsModel;
use crate::models::settings_data::RemoteTargetsModel;
use crate::models::settings_data::{CoreSettingsDataSource, IntegrationsModel, SkillSourcesModel};
use crate::models::target::TargetModel;
use crate::theme;
use crate::theme::tokens::{settings as geo, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{search_input, Glyph, InputEvent, InputState, NavIcon, NavRow, PageHeader};
use crate::views::settings::{
    centered_offset, detail_width, entry, is_narrow_page, is_wide_detail, search, Category, Entry,
    Hit,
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
            platforms,
            target,
        }
    }
}

pub(crate) fn glyph(category: Category) -> Glyph {
    match category {
        Category::Appearance => Glyph::Palette,
        Category::Connections => Glyph::Cable,
        Category::Platforms => Glyph::PanelsTopLeft,
        Category::Integrations => Glyph::GitBranch,
        Category::SkillSources => Glyph::FolderSearch,
        Category::About => Glyph::Info,
    }
}

pub struct SettingsPage {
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
    /// The highlighted entry and its generation (a newer jump wins).
    highlight: Option<(&'static str, u64)>,
    highlight_generation: u64,
    highlight_task: Option<Task<()>>,
    /// The entry to centre on the next paint.
    center: Option<&'static str>,
    center_pending: Rc<Cell<bool>>,
    status: Option<SharedString>,
    scroll: ScrollHandle,
    page_width: Rc<Cell<Option<gpui::Pixels>>>,
    pub(crate) fonts: fonts::FontState,
    _subscriptions: Vec<Subscription>,
}

impl SettingsPage {
    pub fn new(deps: SettingsPageDeps, cx: &mut Context<Self>) -> Self {
        let settings = SettingsModel::global(cx);
        let appearance = AppearanceModel::global(cx);
        let source = std::sync::Arc::new(CoreSettingsDataSource::new(deps.core.clone()));
        let integrations = IntegrationsModel::create(source.clone(), cx);
        let platforms = platforms::State::new(source.clone(), deps.platforms.clone(), cx);
        let connections = RemoteTargetsModel::create(source.clone(), deps.target.clone(), cx);
        let sources = sources::create(deps.core.clone(), cx);
        let subscriptions = vec![
            cx.observe(&deps.updates, |_, _, cx| cx.notify()),
            cx.subscribe(
                &deps.target,
                |page, _, _: &crate::models::target::TargetSwitched, cx| {
                    // Directory reads and mutations are target-scoped. Drop the
                    // old entity so outstanding results cannot populate a new target.
                    page.sources = sources::create(page.deps.core.clone(), cx);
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
        self.highlight.map(|(id, _)| id)
    }

    /// Show `category` from its top.
    pub fn select_category(&mut self, category: Category, cx: &mut Context<Self>) {
        self.category = category;
        self.highlight = None;
        self.center = None;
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
        if let Some(owner) = entry.expander {
            if self.settings.read(cx).is_section_collapsed(owner) {
                self.settings.update(cx, |settings, cx| {
                    settings.set_section_collapsed(owner, false, cx)
                });
            }
        }
        self.highlight_generation += 1;
        let generation = self.highlight_generation;
        self.highlight = Some((entry.id, generation));
        self.center = Some(entry.id);
        self.center_pending.set(true);
        self.status = Some(t_with(
            keys::settingsPage::searchJumped,
            &[
                ("title", t(entry.title).as_ref()),
                ("category", t(entry.category.title()).as_ref()),
            ],
        ));
        self.highlight_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HIGHLIGHT).await;
            let _ = this.update(cx, |page, cx| {
                if page.highlight.is_some_and(|(_, g)| g == generation) {
                    page.highlight = None;
                    cx.notify();
                }
            });
        }));
        cx.notify();
        true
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

    fn on_search_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.hits.len();
        match event.keystroke.key.as_str() {
            "down" if count > 0 => self.active_hit = (self.active_hit + 1) % count,
            "up" if count > 0 => self.active_hit = (self.active_hit + count - 1) % count,
            "escape" if !self.query.is_empty() => self.set_query("", window, cx),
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
    pub(crate) fn expander_open(&self, id: &str, cx: &App) -> bool {
        !self.settings.read(cx).is_section_collapsed(id)
    }

    pub(crate) fn toggle_handler(
        &self,
        id: &'static str,
    ) -> impl Fn(bool, &mut Window, &mut App) + 'static {
        let settings = self.settings.clone();
        move |open, _, cx| {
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
    /// paint after a jump.
    pub(crate) fn anchor(&self, id: &str, element: impl IntoElement) -> AnyElement {
        if self.center != entry(id).map(|e| e.id) || !self.center_pending.get() {
            return element.into_any_element();
        }
        let pending = self.center_pending.clone();
        let scroll = self.scroll.clone();
        gpui::div()
            .relative()
            .w_full()
            .child(element)
            .child(
                gpui::canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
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

    fn narrow(&self) -> bool {
        self.page_width
            .get()
            .is_some_and(|width| is_narrow_page(f32::from(width)))
    }

    pub(super) fn detail_width(&self) -> f32 {
        self.page_width
            .get()
            .map_or(0., |width| detail_width(f32::from(width)))
    }

    pub(super) fn is_wide(&self) -> bool {
        is_wide_detail(self.detail_width())
    }

    fn render_search(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.ensure_search(window, cx);
        let state = self.search.clone().expect("search state");
        gpui::div()
            .id("settings-search")
            .debug_selector(|| "settings-search".into())
            .w_full()
            .on_key_down(cx.listener(Self::on_search_key))
            .child(
                search_input("settings-search-input", &state)
                    .label(t(keys::settingsPage::searchLabel)),
            )
            .into_any_element()
    }

    fn render_rail(
        &mut self,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let page = cx.entity();
        let rows = Category::ALL.into_iter().map(|category| {
            let page = page.clone();
            NavRow::new(
                SharedString::from(format!("settings-nav-{}", category.id())),
                t(category.title()),
                NavIcon::Glyph(glyph(category)),
            )
            .automation_id(format!("settings-nav-{}", category.id()))
            .selected(category == self.category && self.query.is_empty())
            .rail(narrow)
            .on_click(move |_, window, cx| {
                page.update(cx, |page, cx| {
                    page.set_query("", window, cx);
                    page.select_category(category, cx);
                })
            })
            .into_any_element()
        });
        let rows: Vec<AnyElement> = rows.collect();
        let mut rail = gpui::div()
            .id("settings-rail")
            .debug_selector(|| "settings-rail".into())
            .role(Role::Navigation)
            .aria_label(t(keys::settingsPage::categoriesLabel))
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(spacing::XS)
            .h_full()
            .pt(spacing::SM)
            .px(spacing::SM);
        rail = if narrow {
            rail.w(geo::NAV_RAIL_W).items_center()
        } else {
            rail.w(geo::NAV_W).child(
                gpui::div()
                    .pb(spacing::SM)
                    .child(self.render_search(window, cx)),
            )
        };
        rail.children(rows).into_any_element()
    }

    fn render_category(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        match self.category {
            Category::Appearance => appearance::render(self, cx),
            Category::About => about::render(self, cx),
            Category::SkillSources => sources::render(self, cx),
            Category::Integrations => integrations::render(self, cx),
            Category::Platforms => platforms::render(self, window, cx),
            Category::Connections => connections::render(self, cx),
        }
    }

    fn render_results(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let tokens = theme::tokens(cx);
        if self.hits.is_empty() {
            return vec![gpui::div()
                .id("settings-search-empty")
                .debug_selector(|| "settings-search-empty".into())
                .role(Role::Status)
                .text_role(TextRole::Body)
                .text_color(tokens.muted)
                .child(t_with(
                    keys::settingsPage::searchEmpty,
                    &[("query", self.query.trim())],
                ))
                .into_any_element()];
        }
        let page = cx.entity();
        self.hits
            .iter()
            .enumerate()
            .map(|(index, hit)| {
                let id = hit.entry.id;
                let page = page.clone();
                result_row(hit.entry, index == self.active_hit, &tokens)
                    .on_click(move |_, window, cx| {
                        page.update(cx, |page, cx| {
                            page.reveal(id, window, cx);
                        })
                    })
                    .into_any_element()
            })
            .collect()
    }
}

fn breadcrumb(entry: &Entry) -> SharedString {
    let mut parts = vec![t(entry.category.title())];
    if let Some(owner) = entry.expander.and_then(crate::views::settings::entry) {
        parts.push(t(owner.title));
    }
    SharedString::from(
        parts
            .iter()
            .map(|part| part.as_ref())
            .collect::<Vec<_>>()
            .join(" › "),
    )
}

fn result_row(
    entry: &'static Entry,
    active: bool,
    tokens: &theme::tokens::Tokens,
) -> gpui::Stateful<gpui::Div> {
    let selector = format!("settings-result-{}", entry.id);
    let title = t(entry.title);
    let mut row = gpui::div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .role(Role::ListItem)
        .aria_label(title.clone())
        .aria_selected(active)
        .flex()
        .flex_col()
        .w_full()
        .min_h(geo::CHILD_MIN_H)
        .justify_center()
        .px(geo::CARD_PAD_X)
        .py(spacing::SM)
        .rounded(theme::tokens::radius::CARD)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.card_bg)
        .cursor_pointer()
        .hover({
            let hover = tokens.hover;
            move |style| style.bg(hover)
        })
        .child(
            gpui::div()
                .text_role(TextRole::Body)
                .semibold()
                .text_color(tokens.ink)
                .child(title),
        )
        .child(
            gpui::div()
                .text_role(TextRole::Meta)
                .text_color(tokens.muted)
                .child(breadcrumb(entry)),
        );
    if active {
        row = row.bg(tokens.selection);
    }
    row
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let narrow = self.narrow();
        let searching = !self.query.trim().is_empty();
        let heading = if searching {
            t(keys::settingsPage::searchLabel)
        } else {
            t(self.category.title())
        };
        let mut column = gpui::div()
            .id("settings-detail-column")
            .debug_selector(|| "settings-detail-column".into())
            .flex()
            .flex_col()
            .mx_auto()
            .w_full()
            .max_w(geo::DETAIL_MAX_W)
            .gap(geo::CARD_GAP)
            .px(spacing::PAGE)
            .pt(spacing::SM)
            .pb(spacing::PAGE);
        if narrow {
            column = column.child(
                gpui::div()
                    .pb(spacing::SM)
                    .child(self.render_search(window, cx)),
            );
        }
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
            self.render_results(cx)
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
            .child(PageHeader::new("settings-header", t(keys::settings::title)))
            .child(
                gpui::div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_rail(narrow, window, cx))
                    .child(
                        gpui::div()
                            .id("settings-detail")
                            .debug_selector(|| "settings-detail".into())
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(column),
                    ),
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
