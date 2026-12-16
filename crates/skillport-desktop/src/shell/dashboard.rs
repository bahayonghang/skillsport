use gpui::{
    div, App, Context, Div, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window,
};
use skillport_core::services::dashboard::ScanState;
use skillport_core::targets::{TargetKind, TargetSummary};

use super::route::Route;
use crate::i18n::{
    self,
    keys::{self, dashboard as k},
    t, t_with,
};
use crate::models::central::{CentralListState, CentralModel, SummaryChanged};
use crate::models::dashboard::{DashboardModel, Panel, Section};
use crate::models::platforms::{PlatformModel, PlatformPhase};
use crate::models::target::{TargetModel, TargetState};
use crate::perf;
use crate::theme::tokens::{size, smooth_scroll as scroll_geo};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::theme::{
    self,
    tokens::{radius, spacing},
};
use crate::ui::{self, Button, PageHeader, StatusChip, Tone};
use crate::views::dashboard::{Health, Overview, Queue};

mod cache;
mod history;
pub(super) use history::inventory_metrics;
mod panels;

use cache::{CacheKey, DashboardRenderCache};

#[derive(Clone)]
pub(super) enum Action {
    Navigate(Route),
    Queue(Queue),
    Migrate,
    Platforms,
}

pub(super) fn migration_target(state: &TargetState) -> Option<&TargetSummary> {
    std::iter::once(state.active())
        .chain(state.targets())
        .find(|t| t.kind != TargetKind::Local)
}

pub struct DashboardPage {
    visible: bool,
    data: Entity<DashboardModel>,
    wide: bool,
    job: Option<(usize, usize)>,
    central_failed: bool,
    target: Entity<TargetModel>,
    platforms: Entity<PlatformModel>,
    scroll: ui::SmoothScrollController,
    platforms_rev: u64,
    target_rev: u64,
    data_rev: u64,
    cache: Option<DashboardRenderCache>,
    cache_rebuilds: u64,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Action> for DashboardPage {}

fn stack() -> Div {
    div().flex().flex_col().min_w_0().gap(spacing::SM)
}

fn row() -> Div {
    div()
        .flex()
        .flex_row()
        .min_w_0()
        .items_center()
        .gap(spacing::SM)
}

fn card(cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    stack()
        .bg(tokens.card_bg)
        .border_1()
        .border_color(tokens.border)
        .rounded(radius::CARD)
        .p(spacing::LG)
        .gap(spacing::MD)
}

fn title(text: SharedString) -> impl IntoElement {
    div()
        .id(text.clone())
        .role(Role::Heading)
        .text_role(TextRole::Title)
        .child(text)
}

fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Meta)
        .text_color(theme::tokens(cx).muted)
        .child(text.into())
}

fn action(
    id: &'static str,
    label: SharedString,
    action: Action,
    cx: &Context<DashboardPage>,
) -> Div {
    let page = cx.entity();
    let primary = matches!(action, Action::Navigate(Route::Central));
    let button = Button::new(id, label).on_click(move |_, _, cx| {
        page.update(cx, |_, cx| cx.emit(action.clone()));
    });
    div().debug_selector(move || id.into()).child(if primary {
        button.primary()
    } else {
        button.ghost()
    })
}

fn timestamp(raw: &str, pattern: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&chrono::Local).format(pattern).to_string())
        .unwrap_or_else(|_| raw.to_owned())
}

impl DashboardPage {
    pub(super) fn new(
        data: Entity<DashboardModel>,
        central: &Entity<CentralModel>,
        target: Entity<TargetModel>,
        platforms: Entity<PlatformModel>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.subscribe(
                &platforms,
                |page, _, _: &crate::models::platforms::Scanned, cx| {
                    page.data.update(cx, |model, cx| model.scanned(cx));
                },
            ),
            cx.subscribe(central, |page, _, _: &SummaryChanged, cx| {
                page.data
                    .update(cx, |model, cx| model.refresh(Section::Summary, cx));
            }),
            cx.observe(central, |page, central, cx| {
                let model = central.read(cx);
                let next = (
                    model.active_job(),
                    matches!(model.state(), CentralListState::Failed(_)),
                );
                if (page.job, page.central_failed) != next {
                    (page.job, page.central_failed) = next;
                    cx.notify();
                }
            }),
            cx.observe(&target, |page, _, cx| {
                page.target_rev = page.target_rev.wrapping_add(1);
                page.sync_target(cx);
            }),
            cx.observe(&platforms, |page, _, cx| {
                page.platforms_rev = page.platforms_rev.wrapping_add(1);
                cx.notify();
            }),
            cx.observe(&data, |page, _, cx| {
                page.data_rev = page.data_rev.wrapping_add(1);
                cx.notify();
            }),
        ];
        Self {
            target,
            platforms,
            data,
            visible: false,
            wide: false,
            job: central.read(cx).active_job(),
            central_failed: matches!(central.read(cx).state(), CentralListState::Failed(_)),
            scroll: ui::SmoothScrollController::new(),
            platforms_rev: 0,
            target_rev: 0,
            data_rev: 0,
            cache: None,
            cache_rebuilds: 0,
            _subscriptions: subscriptions,
        }
    }

    pub fn cache_rebuilds(&self) -> u64 {
        self.cache_rebuilds
    }

    pub fn scroll_controller(&self) -> &ui::SmoothScrollController {
        &self.scroll
    }

    fn cache_key(&self) -> CacheKey {
        CacheKey {
            platforms_rev: self.platforms_rev,
            target_rev: self.target_rev,
            data_rev: self.data_rev,
            language: i18n::language(),
        }
    }

    fn ensure_cache(&mut self, cx: &App) {
        let key = self.cache_key();
        if self.cache.as_ref().is_some_and(|c| c.matches(key)) {
            return;
        }
        let platforms = self.platforms.read(cx);
        let target = self.target.read(cx).state();
        let data = self.data.read(cx);
        self.cache = Some(DashboardRenderCache::build(key, platforms, target, data));
        self.cache_rebuilds = self.cache_rebuilds.wrapping_add(1);
    }

    pub(super) fn layout(&mut self, visible: bool, width: gpui::Pixels, cx: &mut Context<Self>) {
        let wide = width >= size::DASHBOARD_SPLIT;
        if visible != self.visible {
            self.visible = visible;
            self.wide = wide;
            self.sync_target(cx);
        } else if visible && self.wide != wide {
            self.wide = wide;
            cx.notify();
        }
    }

    fn sync_target(&mut self, cx: &mut Context<Self>) {
        let target = self.target.clone();
        self.data.update(cx, |data, cx| {
            let state = target.read(cx).state();
            let active = (state.is_resolved() && state.switching().is_none())
                .then(|| state.active().clone());
            data.sync(self.visible, active.as_ref(), cx);
        });
        cx.notify();
    }

    fn pair(&self, left: Div, right: Div) -> Div {
        if self.wide {
            div()
                .flex()
                .gap(spacing::XL)
                .child(left.flex_1())
                .child(right.flex_1())
        } else {
            stack().gap(spacing::XL).child(left).child(right)
        }
    }

    fn notice<T>(&self, panel: &Panel<T>, section: Section, cx: &App) -> Div {
        if !panel.failed() {
            return muted(t(k::loading), cx);
        }
        let (id, label) = match section {
            Section::Activity => ("dashboard-retry-activity", k::chartError),
            Section::Tags => ("dashboard-retry-tags", k::chartError),
            Section::Summary => ("dashboard-retry-summary", k::loadWarning),
            Section::Logs => ("dashboard-retry-logs", k::loadWarning),
            Section::Census => ("dashboard-retry-census", k::loadWarning),
        };
        let model = self.data.clone();
        row()
            .flex_wrap()
            .child(div().text_color(theme::tokens(cx).danger).child(t(label)))
            .child(
                div()
                    .debug_selector(move || id.into())
                    .child(Button::new(id, t(k::retry)).on_click(move |_, _, cx| {
                        model.update(cx, |m, cx| m.refresh(section, cx))
                    })),
            )
    }

    fn status(&self, cache: &DashboardRenderCache, cx: &Context<Self>) -> Div {
        let model = self.platforms.read(cx);
        let target = self.target.read(cx).state();
        let pending = !target.is_resolved() || target.switching().is_some();
        let (tone, label) =
            if pending || model.phase() == &PlatformPhase::Loading || model.is_refreshing() {
                (Tone::Info, k::scanState::loading)
            } else {
                match model.scan_state() {
                    ScanState::Idle => (Tone::Success, k::scanState::idle),
                    ScanState::Refreshing => (Tone::Info, k::scanState::refreshing),
                    ScanState::Error => (Tone::Danger, k::scanState::error),
                }
            };
        row()
            .flex_wrap()
            .justify_between()
            .child(
                row()
                    .child(StatusChip::new(tone, t(label)))
                    .child(muted(cache.last_scan_text.clone(), cx)),
            )
            .child(
                row()
                    .flex_wrap()
                    .child(action(
                        "dashboard-marketplace",
                        t(k::hero::ctaMarketplace),
                        Action::Navigate(Route::Marketplace),
                        cx,
                    ))
                    .child(ui::with_tooltip(
                        "dashboard-migration-hint",
                        cache.migration_hint.clone(),
                        action(
                            "dashboard-migrate",
                            t(k::hero::ctaQuickMigrate),
                            Action::Migrate,
                            cx,
                        ),
                    )),
            )
    }

    fn agents(&self, cache: &DashboardRenderCache, cx: &Context<Self>) -> Div {
        let panel = card(cx).child(
            row()
                .justify_between()
                .child(title(cache.agents_title.clone()))
                .child(action(
                    "dashboard-manage",
                    t(k::agents::manage),
                    Action::Platforms,
                    cx,
                )),
        );
        if cache.platform_rows.is_empty() {
            let model = self.platforms.read(cx);
            let key = match model.phase() {
                PlatformPhase::Loading => k::loading,
                PlatformPhase::Failed(_) => k::loadWarning,
                PlatformPhase::Ready => keys::sidebar::noPlatforms,
            };
            return panel.child(muted(t(key), cx));
        }
        let max = cache.agents_max;
        panel.child(
            stack()
                .gap(spacing::XS)
                .children(cache.platform_rows.iter().map(|group| {
                    let selector = group.id.clone();
                    let route = group.route.clone();
                    let page = cx.entity();
                    div()
                        .debug_selector(move || selector.to_string())
                        .child(ui::with_tooltip(
                            group.id.clone(),
                            group.hint.clone(),
                            Button::new("open", group.name.clone())
                                .ghost()
                                .full_width()
                                .accessible_name(group.accessible_name.clone())
                                .trailing(
                                    row()
                                        .flex_1()
                                        .child(panels::track(group.count, max, cx))
                                        .child(
                                            div()
                                                .min_w(size::CONTROL_H)
                                                .text_right()
                                                .child(group.count_text.clone()),
                                        ),
                                )
                                .on_click(move |_, _, cx| {
                                    page.update(cx, |_, cx| {
                                        cx.emit(Action::Navigate(route.clone()))
                                    })
                                }),
                        ))
                })),
        )
    }
}

impl Render for DashboardPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scrolling = self.scroll.tick(window, cx);
        self.ensure_cache(cx);
        let cache = self.cache.as_ref().expect("dashboard render cache");
        let data = self.data.read(cx);
        let mut header =
            PageHeader::new("dashboard-header", t(keys::sidebar::dashboard)).action(action(
                "dashboard-central",
                t(k::hero::ctaBrowse),
                Action::Navigate(Route::Central),
                cx,
            ));
        let mut body = stack()
            .px(spacing::PAGE)
            .pb(spacing::PAGE)
            .gap(spacing::XL)
            .child(self.status(cache, cx));
        if self.central_failed {
            body = body.child(
                div()
                    .text_color(theme::tokens(cx).danger)
                    .child(t(k::loadWarning)),
            );
        }
        if let Some(view) = data.summary.data() {
            if let Some(totals) = cache.totals_text.clone() {
                if self.wide {
                    header = header.subtitle(totals);
                } else {
                    body = body.child(
                        muted(totals, cx).debug_selector(|| "dashboard-compact-totals".into()),
                    );
                }
            }
            body = body
                .child(self.queue(view, cx))
                .child(self.pair(self.health(view, cx), self.agents(cache, cx)));
        } else {
            body = body
                .child(self.notice(&data.summary, Section::Summary, cx))
                .child(self.agents(cache, cx));
        }
        body = body
            .child(self.pair(
                self.activity(data, cache, scrolling, cx),
                self.tags(data, cx),
            ))
            .child(self.logs(data, cache, cx));
        if let Some(census) = &data.census {
            body = body.child(self.census(census, cx));
        }
        if perf::dashboard_script() && (data.summary.data().is_some() || data.summary.failed()) {
            let sections = 1
                + usize::from(data.summary.data().is_some())
                + usize::from(data.daily.data().is_some())
                + usize::from(data.tags.data().is_some())
                + usize::from(data.logs.data().is_some())
                + usize::from(data.census.is_some());
            perf::dashboard_rendered(sections, window, cx);
            perf::drive_autoscroll(self.scroll.handle(), scroll_geo::AUTOSCROLL_STEP, window);
        }
        stack()
            .size_full()
            .gap_0()
            .text_color(theme::tokens(cx).ink)
            .text_role(TextRole::Body)
            .child(header)
            .child(ui::smooth_scroll("dashboard-scroll", &self.scroll, body))
    }
}
