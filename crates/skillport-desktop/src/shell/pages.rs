//! Route content. W1-04 ships the shell only: the Central route keeps the W0
//! Central list (and its first-frame / list perf markers), every other route
//! shows a placeholder until its W2 page lands.
//!
//! A W2 page plugs in by adding its view to [`Pages`] (created once, kept
//! across navigation) and returning it from [`Pages::render`] for its route.
//! Pages draw their own [`PageHeader`] / [`CommandBar`] at the top of the
//! content canvas.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, SharedString, Styled as _, Subscription, Window,
};

use std::sync::Arc;

use super::card_bench;
use super::nav_entries::route_title;
use super::onboarding::ShowOnboarding;
use super::palette::{CentralCommand, CentralPaletteInput, PaletteAction};
use super::route::Route;
use crate::i18n::{format_backend_error, keys, t, t_with};
use crate::models::central::{CentralListState, CentralModel};
use crate::perf::{self, CardsLayout};
use crate::theme;
use crate::theme::tokens::{size as metrics, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::skill_card::{CardList, CentralCard, Presentation};
use crate::ui::{
    skeleton_rows, virtual_list, Button, CommandBar, CommandItem, EmptyState, FixedRows, IconName,
    PageHeader, VirtualListScrollHandle,
};

const ROW_HEIGHT: Pixels = metrics::LIST_ROW;
/// Skeleton rows shown while the first load runs.
const SKELETON_ROWS: usize = 6;

/// The page views the shell keeps alive.
pub struct Pages {
    pub central: Entity<CentralPage>,
    detail: Option<(
        crate::models::detail::SkillKey,
        Entity<crate::views::detail::SkillDetailView>,
    )>,
}

impl Pages {
    pub fn new(central: Entity<CentralModel>, cx: &mut App) -> Self {
        Self {
            central: cx.new(|cx| CentralPage::new(central, cx)),
            detail: None,
        }
    }

    /// The palette commands of the page shown for `route` (W1-08). A W2 page
    /// adds an arm returning its own [`PaletteAction`]s.
    pub fn palette_actions(&self, route: &Route, cx: &App) -> Vec<PaletteAction> {
        match route {
            Route::Central => self.central.read(cx).palette_actions(),
            _ => Vec::new(),
        }
    }

    /// The content for `route`. `title` overrides the route title (a platform
    /// or project name).
    pub fn render(
        &mut self,
        route: &Route,
        title: Option<SharedString>,
        cx: &mut App,
    ) -> AnyElement {
        // A detail model is scoped to its observation, unlike the long-lived list.
        if !matches!(route, Route::Skill(key) if self.detail.as_ref().is_some_and(|(active, _)| active == key))
        {
            self.detail = None;
        }
        match route {
            Route::Skill(key) => self
                .detail
                .get_or_insert_with(|| {
                    (
                        key.clone(),
                        crate::views::detail::SkillDetailView::create(key.clone(), false, cx),
                    )
                })
                .1
                .clone()
                .into_any_element(),
            Route::Central => self.central.clone().into_any_element(),
            other => placeholder(other, title).into_any_element(),
        }
    }
}

fn placeholder(route: &Route, title: Option<SharedString>) -> impl IntoElement {
    let id = SharedString::from(format!("page-{}", route.slug()));
    let mut empty = EmptyState::new(id.clone(), t(keys::shell::placeholderTitle))
        .description(t(keys::shell::placeholderDescription));
    // Until the Settings page (W2) lands, its placeholder keeps the one
    // Settings entry W1-09 adds: re-open the onboarding.
    if *route == Route::Settings {
        empty = EmptyState::new(id.clone(), t(keys::onboarding::reopen))
            .description(t(keys::onboarding::reopenDescription))
            .action(
                gpui::div()
                    .debug_selector(|| "settings-show-onboarding".into())
                    .child(
                        Button::new("settings-show-onboarding", t(keys::onboarding::reopen))
                            .on_click(|_, window, cx| {
                                window.dispatch_action(Box::new(ShowOnboarding), cx)
                            }),
                    ),
            );
    }
    gpui::div()
        .flex()
        .flex_col()
        .size_full()
        .child(PageHeader::new(
            SharedString::from(format!("{id}-header")),
            title.unwrap_or_else(|| route_title(route)),
        ))
        .child(gpui::div().flex_1().min_h_0().child(empty))
}

/// `--perf-cards` only: the card list built for one loaded names list.
type BenchCards = (Arc<[String]>, Entity<CardList<CentralCard>>);

/// The Central route: the W0 Central names list, now under the shared page
/// header and command bar. The W2 Central page replaces it with SkillCards.
pub struct CentralPage {
    central: Entity<CentralModel>,
    rows: FixedRows,
    scroll: VirtualListScrollHandle,
    bench: Option<BenchCards>,
    _subscription: Subscription,
}

impl CentralPage {
    pub fn new(central: Entity<CentralModel>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&central, |_, _, cx| cx.notify());
        Self {
            central,
            rows: FixedRows::new(ROW_HEIGHT),
            scroll: VirtualListScrollHandle::new(),
            bench: None,
            _subscription: subscription,
        }
    }

    /// The W1 names list supports refresh. Enable views and grouping in W2-03,
    /// then the clear preview in W2-04 as their page handlers become available.
    pub fn palette_actions(&self) -> Vec<PaletteAction> {
        let central = self.central.clone();
        CentralPaletteInput::default().bind(move |command, _, cx| {
            if command == CentralCommand::Refresh {
                central.update(cx, |model, cx| model.reload(cx));
            }
        })
    }

    /// `--perf-cards`: the names as a `CardList` (with its perf markers), built
    /// once per loaded list.
    fn bench_cards(
        &mut self,
        names: &Arc<[String]>,
        cx: &mut Context<Self>,
    ) -> Entity<CardList<CentralCard>> {
        if let Some((loaded, list)) = &self.bench {
            if Arc::ptr_eq(loaded, names) {
                return list.clone();
            }
        }
        let presentation = match perf::cards() {
            Some(CardsLayout::Grid) => Presentation::Grid,
            _ => Presentation::List,
        };
        let cards = card_bench::cards(names);
        let list = cx.new(|cx| {
            let mut list = CardList::new("central-cards", presentation, cx)
                .perf_hooks(true)
                .selectable();
            list.set_cards(cards, cx);
            list
        });
        self.bench = Some((names.clone(), list.clone()));
        list
    }

    fn render_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match self.central.read(cx).state().clone() {
            CentralListState::Loading => {
                skeleton_rows("central-loading", SKELETON_ROWS, ROW_HEIGHT).into_any_element()
            }
            CentralListState::Failed(error) => {
                let central = self.central.clone();
                EmptyState::new(
                    "central-error",
                    t_with(
                        keys::central::refreshError,
                        &[("error", format_backend_error(&error).as_ref())],
                    ),
                )
                .error(true)
                .action(
                    Button::new("central-retry", t(keys::common::retry))
                        .on_click(move |_, _, cx| central.update(cx, |model, cx| model.reload(cx))),
                )
                .into_any_element()
            }
            CentralListState::Loaded(names) if names.is_empty() => {
                EmptyState::new("central-empty", t(keys::empty::welcomeTitle)).into_any_element()
            }
            CentralListState::Loaded(names) if perf::cards().is_some() => {
                self.bench_cards(&names, cx).into_any_element()
            }
            CentralListState::Loaded(names) => {
                let sizes = self.rows.sizes(names.len());
                // `--perf-report`: "Central list interactive" and the
                // scripted auto-scroll (W0-07); no-ops otherwise.
                perf::list_rendered(names.len(), window, cx);
                perf::drive_autoscroll(&self.scroll, ROW_HEIGHT * 3.0, window);
                virtual_list(
                    cx.entity(),
                    "central-names",
                    sizes,
                    move |_, range, _, cx| {
                        let tokens = theme::tokens(cx);
                        range
                            .map(|index| {
                                gpui::div()
                                    .id(("central-row", index))
                                    .w_full()
                                    .h(ROW_HEIGHT)
                                    .px(spacing::PAGE)
                                    .flex()
                                    .items_center()
                                    .border_b_1()
                                    .border_color(tokens.divider)
                                    .text_role(TextRole::Body)
                                    .child(names[index].clone())
                            })
                            .collect()
                    },
                )
                .track_scroll(&self.scroll)
                .size_full()
                .into_any_element()
            }
        }
    }
}

impl Render for CentralPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = gpui::div().id("central-body").flex_1().min_h_0();
        if let Some(listener) = perf::wheel_listener() {
            body = body.on_scroll(listener);
        }
        let count = match self.central.read(cx).state() {
            CentralListState::Loaded(names) => Some(names.len()),
            _ => None,
        };
        let central = self.central.clone();
        let mut header = PageHeader::new("central-header", t(keys::sidebar::centralSkills));
        if let Some(count) = count {
            header = header.subtitle(count.to_string());
        }
        gpui::div()
            .flex()
            .flex_col()
            .size_full()
            .child(header)
            .child(CommandBar::new("central-commands").item(CommandItem::new(
                "refresh",
                t(keys::common::refresh),
                IconName::RefreshCw,
                move |_, cx| central.update(cx, |model, cx| model.reload(cx)),
            )))
            .child(body.child(self.render_body(window, cx)))
    }
}
