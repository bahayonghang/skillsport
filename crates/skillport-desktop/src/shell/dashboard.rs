use gpui::{
    div, AnyElement, App, Context, Div, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window,
};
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
use crate::theme;
use crate::theme::tokens::{dashboard as geo, radius, size, smooth_scroll as scroll_geo, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{
    self, Button, Glyph, Icon, IconName, PlatformIcon, PlatformIconState, StatusChip, Tone,
};
use crate::views::dashboard::{is_readiness_inline, is_wide_split, queue_columns, Health, Queue};

mod cache;
mod header;
mod history;
pub(super) use history::inventory_metrics;
mod panels;

use cache::{CacheKey, DashboardRenderCache};
use header::{header_link, panel_body, panel_card, panel_header, panel_well};

#[derive(Clone, Debug, PartialEq, Eq)]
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
    data: gpui::Entity<DashboardModel>,
    wide: bool,
    queue_cols: usize,
    readiness_inline: bool,
    job: Option<(usize, usize)>,
    central_failed: bool,
    target: gpui::Entity<TargetModel>,
    platforms: gpui::Entity<PlatformModel>,
    scroll: ui::SmoothScrollController,
    platforms_rev: u64,
    target_rev: u64,
    data_rev: u64,
    cache: Option<DashboardRenderCache>,
    cache_rebuilds: u64,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Action> for DashboardPage {}

pub(super) fn stack() -> Div {
    div().flex().flex_col().min_w_0().gap(spacing::SM)
}

pub(super) fn row() -> Div {
    div()
        .flex()
        .flex_row()
        .min_w_0()
        .items_center()
        .gap(spacing::SM)
}

fn flex_weight(mut el: Div, weight: f32) -> Div {
    let style = el.style();
    style.flex_grow = Some(weight);
    style.flex_shrink = Some(1.0);
    style.flex_basis = Some(Pixels::ZERO.into());
    el.min_w_0()
}

pub(super) fn title(text: SharedString) -> impl IntoElement {
    div()
        .id(text.clone())
        .role(Role::Heading)
        .text_role(TextRole::Title)
        .child(text)
}

pub(super) fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Meta)
        .text_color(theme::tokens(cx).muted)
        .child(text.into())
}

fn timestamp(raw: &str, pattern: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&chrono::Local).format(pattern).to_string())
        .unwrap_or_else(|_| raw.to_owned())
}

impl DashboardPage {
    pub(super) fn new(
        data: gpui::Entity<DashboardModel>,
        central: &gpui::Entity<CentralModel>,
        target: gpui::Entity<TargetModel>,
        platforms: gpui::Entity<PlatformModel>,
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
            queue_cols: 6,
            readiness_inline: true,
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

    pub(super) fn layout(&mut self, visible: bool, width: Pixels, cx: &mut Context<Self>) {
        let wide = is_wide_split(width);
        let queue_cols = queue_columns(width);
        let readiness_inline = is_readiness_inline(width);
        if visible != self.visible {
            self.visible = visible;
            self.wide = wide;
            self.queue_cols = queue_cols;
            self.readiness_inline = readiness_inline;
            self.sync_target(cx);
        } else if visible
            && (self.wide != wide
                || self.queue_cols != queue_cols
                || self.readiness_inline != readiness_inline)
        {
            self.wide = wide;
            self.queue_cols = queue_cols;
            self.readiness_inline = readiness_inline;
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

    fn pair_asymmetric(&self, left: Div, right: Div) -> Div {
        if self.wide {
            div()
                .flex()
                .flex_row()
                .items_stretch()
                .min_w_0()
                .gap(spacing::XL)
                .child(flex_weight(left, geo::PRIMARY_COL_GROW))
                .child(flex_weight(right, geo::SECONDARY_COL_GROW))
        } else {
            stack().gap(spacing::XL).child(left).child(right)
        }
    }

    fn pair_equal(&self, left: Div, right: Div) -> Div {
        if self.wide {
            div()
                .flex()
                .flex_row()
                .items_stretch()
                .min_w_0()
                .gap(spacing::XL)
                .child(left.flex_1().min_w_0())
                .child(right.flex_1().min_w_0())
        } else {
            stack().gap(spacing::XL).child(left).child(right)
        }
    }

    fn notice<T>(&self, panel: &Panel<T>, section: Section, cx: &App) -> Div {
        let tokens = theme::tokens(cx);
        if !panel.failed() {
            return panel_well(cx).child(muted(t(k::loading), cx));
        }
        let (id, label) = match section {
            Section::Activity => ("dashboard-retry-activity", k::chartError),
            Section::Tags => ("dashboard-retry-tags", k::chartError),
            Section::Summary => ("dashboard-retry-summary", k::loadWarning),
            Section::Logs => ("dashboard-retry-logs", k::loadWarning),
            Section::Census => ("dashboard-retry-census", k::loadWarning),
        };
        let model = self.data.clone();
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(spacing::SM)
            .rounded(radius::WELL)
            .bg(tokens.tile_surface(tokens.danger_wash))
            .border_1()
            .border_color(tokens.border)
            .px(spacing::MD)
            .py(spacing::SM)
            .child(div().text_color(tokens.danger).child(t(label)))
            .child(
                div()
                    .debug_selector(move || id.into())
                    .child(Button::new(id, t(k::retry)).on_click(move |_, _, cx| {
                        model.update(cx, |m, cx| m.refresh(section, cx))
                    })),
            )
    }

    fn agents(
        &self,
        cache: &DashboardRenderCache,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let tokens = theme::tokens(cx);
        let panel = panel_card(cx)
            .debug_selector(|| "dashboard-platforms-panel".into())
            .child(panel_header(
                cache.agents_title.clone(),
                Some(t(k::agents::description)),
                Some(header_link(
                    "dashboard-manage",
                    t(k::agents::manage),
                    Action::Platforms,
                    cx,
                )),
                cx,
            ));
        if cache.platform_rows.is_empty() {
            let model = self.platforms.read(cx);
            let key = match model.phase() {
                PlatformPhase::Loading => k::loading,
                PlatformPhase::Failed(_) => k::loadWarning,
                PlatformPhase::Ready => keys::sidebar::noPlatforms,
            };
            return panel.child(panel_body().child(panel_well(cx).child(muted(t(key), cx))));
        }
        let max = cache.agents_max;
        let rows: Vec<AnyElement> = cache
            .platform_rows
            .iter()
            .enumerate()
            .map(|(index, group)| {
                let selector = group.id.clone();
                let icon_selector = group.icon_selector.clone();
                let route = group.route.clone();
                let page = cx.entity();
                let elem_id = gpui::ElementId::Name(group.id.clone());
                let focus = ui::keyed_focus(&elem_id, None, window, cx);
                let hover_bg = tokens.hover;
                let pressed_bg = tokens.pressed;

                let mut item = div()
                    .id(elem_id)
                    .debug_selector(move || selector.to_string())
                    .role(Role::Button)
                    .aria_label(group.accessible_name.clone())
                    .cursor_pointer()
                    .track_focus(&focus.clone().tab_stop(true))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(spacing::MD)
                    .w_full()
                    .min_w_0()
                    .px(spacing::LG)
                    .py(spacing::SM)
                    .hover(move |s| s.bg(hover_bg))
                    .active(move |s| s.bg(pressed_bg))
                    .on_click(move |_, _, cx| {
                        page.update(cx, |_, cx| cx.emit(Action::Navigate(route.clone())))
                    });
                if index > 0 {
                    item = item.border_t_1().border_color(tokens.divider);
                }
                if ui::focus_visible(&focus, window) {
                    item = item.shadow(ui::ring(tokens.accent));
                }
                item.child(
                    div()
                        .flex_shrink_0()
                        .debug_selector(move || icon_selector.to_string())
                        .child(
                            PlatformIcon::new(group.agent_id.clone())
                                .size(size::PLATFORM_ICON_MD)
                                .circle_size(size::PLATFORM_CIRCLE_MD)
                                .circle(PlatformIconState::Neutral),
                        ),
                )
                .child(
                    stack()
                        .flex_1()
                        .min_w_0()
                        .gap(spacing::XS)
                        .child(
                            div()
                                .text_role(TextRole::Body)
                                .semibold()
                                .text_color(tokens.ink)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(group.name.clone()),
                        )
                        .child(
                            muted(group.hint.clone(), cx)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis(),
                        ),
                )
                .child(
                    row()
                        .flex_shrink_0()
                        .gap(spacing::SM)
                        .child(div().w(geo::PLATFORM_BAR_W).child(panels::track(
                            group.count,
                            max,
                            cx,
                        )))
                        .child(
                            div()
                                .min_w(geo::COUNT_MIN_W)
                                .text_right()
                                .text_role(TextRole::Body)
                                .semibold()
                                .text_color(tokens.ink)
                                .child(group.count_text.clone()),
                        ),
                )
                .child(
                    Icon::new(IconName::ChevronRight)
                        .size(size::ICON)
                        .text_color(tokens.muted),
                )
                .into_any_element()
            })
            .collect();
        panel.child(stack().gap_0().children(rows))
    }

    fn render_agents_section(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let cache = self.cache.as_ref().expect("dashboard render cache");
        self.agents(cache, window, cx)
    }
}

impl Render for DashboardPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if perf::dashboard_script() {
            let sections = {
                let data = self.data.read(cx);
                (data.summary.data().is_some() || data.summary.failed()).then(|| {
                    1 + usize::from(data.summary.data().is_some())
                        + usize::from(data.daily.data().is_some())
                        + usize::from(data.tags.data().is_some())
                        + usize::from(data.logs.data().is_some())
                        + usize::from(data.census.is_some())
                })
            };
            if let Some(sections) = sections {
                let first_ready = perf::dashboard_rendered(sections, window, cx);
                if !first_ready && perf::autoscroll_active() {
                    self.scroll
                        .step_autoscroll(scroll_geo::AUTOSCROLL_STEP, window, cx);
                }
            }
        }
        let scrolling = self.scroll.tick(window, cx);
        self.ensure_cache(cx);
        let (
            top_bar,
            queue_panel,
            readiness_panel,
            activity_panel,
            tags_panel,
            logs_panel,
            census_panel,
        ) = {
            let cache = self.cache.as_ref().expect("dashboard render cache");
            let data = self.data.read(cx);
            (
                self.top_bar(cache, cx),
                self.queue(data, cache, cx),
                self.health(data, cache, cx),
                self.activity(data, cache, scrolling, cx),
                self.tags(data, cx),
                self.logs(data, cache, cx),
                data.census.as_ref().map(|c| self.census(c, cx)),
            )
        };
        let agents_panel = self.render_agents_section(window, cx);

        let mut body = stack()
            .px(spacing::PAGE)
            .pt(spacing::LG)
            .pb(spacing::PAGE)
            .gap(spacing::LG)
            .child(top_bar);
        if self.central_failed {
            let tokens = theme::tokens(cx);
            body = body.child(
                div()
                    .rounded(radius::WELL)
                    .bg(tokens.tile_surface(tokens.danger_wash))
                    .border_1()
                    .border_color(tokens.border)
                    .px(spacing::MD)
                    .py(spacing::SM)
                    .text_color(tokens.danger)
                    .child(t(k::loadWarning)),
            );
        }
        body = body
            .child(queue_panel)
            .child(self.pair_asymmetric(readiness_panel, agents_panel))
            .child(self.pair_asymmetric(activity_panel, tags_panel))
            .child(logs_panel);
        if let Some(census) = census_panel {
            body = body.child(census);
        }
        stack()
            .size_full()
            .gap_0()
            .text_color(theme::tokens(cx).ink)
            .text_role(TextRole::Body)
            .child(ui::smooth_scroll("dashboard-scroll", &self.scroll, body))
    }
}
