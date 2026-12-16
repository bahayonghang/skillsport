//! Usage is mounted lazily; a route change retains the last complete page.
use crate::{
    i18n::{format_backend_error, keys::skillUsage as k, t, t_count, t_with},
    models::{
        detail::SkillKey,
        target::TargetModel,
        usage::{Notice, UsageModel},
    },
    theme::{
        self,
        tokens::{radius, size, spacing},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{
        self, Button, IconButton, IconName, PageHeader, Segmented, Skeleton, Toast,
        VirtualListScrollHandle,
    },
    views::usage::{self as view, Filter, Sort},
};
use gpui::{
    div, AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render, Role, ScrollStrategy,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window,
};
use skillport_core::services::usage::{UsagePageSnapshot, UsageSkillMatchStatus as Match};
use std::sync::Arc;
mod ranking;
gpui::actions!(usage, [NextTab, PrevTab]);
const RANKING: &str = "UsageRanking";
pub(super) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        gpui::KeyBinding::new("tab", NextTab, Some(RANKING)),
        gpui::KeyBinding::new("shift-tab", PrevTab, Some(RANKING)),
    ]);
}
mod activity;
mod chart;
mod unused;

pub(super) struct Page {
    model: Entity<UsageModel>,
    target: Entity<TargetModel>,
    visible: bool,
    health: bool,
    recent_focus: std::collections::HashMap<u64, FocusHandle>,
    recent_origin: Option<u64>,
    width: Pixels,
    snapshot: Option<Arc<UsagePageSnapshot>>,
    rank: Vec<usize>,
    sort: Sort,
    filter: Filter,
    active: usize,
    rank_focus: FocusHandle,
    rank_open: FocusHandle,
    close: FocusHandle,
    scroll: VirtualListScrollHandle,
    fixed: ui::FixedRows,
    unused: unused::Panel,
    chart: chart::Chart,
    compact: chart::Chart,
}
impl EventEmitter<SkillKey> for Page {}

fn stack() -> Div {
    div().flex().flex_col().min_w_0().gap(spacing::SM)
}
fn row() -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .min_w_0()
        .gap(spacing::SM)
}
fn card(cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    stack()
        .bg(tokens.card_bg)
        .border_1()
        .border_color(tokens.border)
        .rounded(radius::CARD)
        .p(spacing::MD)
        .gap(spacing::MD)
}
fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Meta)
        .text_color(theme::tokens(cx).muted)
        .child(text.into())
}
fn heading(text: SharedString) -> impl IntoElement {
    div()
        .id(text.clone())
        .role(Role::Heading)
        .text_role(TextRole::Title)
        .child(text)
}
fn time(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| "—".into())
}
fn status(s: Match, cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    let (key, color) = match s {
        Match::Matched => (k::r#match::matched, tokens.accent),
        Match::Ambiguous => (k::r#match::ambiguous, tokens.warning_text),
        Match::Unmatched => (k::r#match::unmatched, tokens.muted),
    };
    row()
        .gap(spacing::XS)
        .child(div().size(size::STATUS_DOT).rounded(radius::PILL).bg(color))
        .child(muted(t(key), cx))
}

impl Page {
    pub(super) fn new(
        model: Entity<UsageModel>,
        target: Entity<TargetModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&model, |p, m, cx| {
            let next = &m.read(cx).page;
            if !matches!((&p.snapshot,next),(Some(a),Some(b)) if Arc::ptr_eq(a,b)) {
                p.snapshot = next.clone();
                let keys = next
                    .as_ref()
                    .map(|data| view::recent_keys(&data.recent))
                    .unwrap_or_default();
                p.recent_focus.retain(|key, _| keys.contains(key));
                for key in keys {
                    p.recent_focus
                        .entry(key)
                        .or_insert_with(|| cx.focus_handle().tab_stop(true));
                }
                p.chart
                    .set(next.as_ref().map_or(&[], |p| p.overview.heatmap.as_slice()));
                p.reorder();
            }
            let detail = m
                .read(cx)
                .detail
                .as_ref()
                .and_then(|(_, d)| d.as_ref()?.as_ref().ok());
            p.unused.update(m.read(cx).unused.clone());
            p.compact.set(detail.map_or(&[], |d| d.weekly.as_slice()));
            cx.notify()
        })
        .detach();
        cx.subscribe_in(&model, window, |p, _, notice: &Notice, w, cx| {
            if !p.visible {
                return;
            }
            use k::unused::unlink::dialog as d;
            match notice {
                Notice::Cached => Toast::info(t(k::showingCachedAfterError)),
                Notice::Unlink { total, failed: 0 } => {
                    Toast::success(t_count(d::success, *total, &[]))
                }
                Notice::Unlink { total, failed } => Toast::error(t_with(
                    d::batchIncomplete,
                    &[
                        ("succeeded", &(total - failed).to_string()),
                        ("failed", &failed.to_string()),
                    ],
                )),
            }
            .push(w, cx)
        })
        .detach();
        cx.observe(&target, |p, target, cx| {
            let state = target.read(cx).state();
            let switching = state.switching().map(str::to_owned);
            let id = state.is_resolved().then(|| state.active().id.clone());
            p.model.update(cx, |m, cx| {
                m.switching(switching.as_deref(), cx);
                if let Some(id) =
                    id.filter(|id| p.visible && switching.is_none() && m.target_id() != id)
                {
                    m.enter(&id, chrono::Utc::now().timestamp_millis(), cx);
                }
            });
        })
        .detach();
        Self {
            unused: unused::Panel::default(),
            chart: chart::Chart::new(cx),
            compact: chart::Chart::new(cx),
            model,
            target,
            visible: false,
            health: false,
            recent_focus: Default::default(),
            recent_origin: None,
            width: Pixels::ZERO,
            snapshot: None,
            rank: vec![],
            sort: Sort::Count,
            filter: Filter::All,
            active: 0,
            rank_focus: cx.focus_handle().tab_stop(true),
            rank_open: cx.focus_handle(),
            close: cx.focus_handle().tab_stop(true),
            scroll: VirtualListScrollHandle::new(),
            fixed: ui::FixedRows::new(size::LIST_ROW),
        }
    }
    pub(super) fn layout(&mut self, visible: bool, width: Pixels, cx: &mut Context<Self>) {
        let enter = !self.visible && visible;
        self.visible = visible;
        if width != self.width || enter {
            self.width = width;
            if visible {
                cx.notify()
            }
        }
        if enter {
            let state = self.target.read(cx).state();
            if state.is_resolved() && state.switching().is_none() {
                let id = state.active().id.clone();
                self.model.update(cx, |m, cx| {
                    m.enter(&id, chrono::Utc::now().timestamp_millis(), cx)
                });
            }
        }
    }

    fn open_button(&self, id: &str, name: &str, tag: String, cx: &Context<Self>) -> Div {
        let page = cx.entity();
        let skill = SkillKey::central(id);
        let label = t_with(k::openSkillNamed, &[("skill", name)]);
        let key = SharedString::from(tag.clone());
        div().debug_selector(move || tag.clone()).child(
            IconButton::new(key, IconName::ArrowRight, label)
                .on_click(move |_, _, cx| page.update(cx, |_, cx| cx.emit(skill.clone()))),
        )
    }
    fn summary(&self, page: &UsagePageSnapshot, cx: &Context<Self>) -> Div {
        let model = self.model.read(cx);
        let m = &page.overview.kpis;
        let fourth = if model.source.is_none() {
            (k::kpi::sources, m.unique_sources)
        } else {
            (k::kpi::sessions, m.unique_sessions)
        };
        let metrics = row()
            .gap(spacing::LG)
            .flex_wrap()
            .children(
                [
                    (k::kpi::calls, m.total_calls),
                    (k::kpi::skills, m.unique_skills),
                    (k::kpi::projects, m.unique_projects),
                    fourth,
                ]
                .map(|(label, n)| {
                    row()
                        .child(div().text_role(TextRole::Section).child(n.to_string()))
                        .child(muted(t(label), cx))
                }),
            )
            .child(muted(t(k::range::allRecorded), cx));
        let sources = row().flex_wrap().children(
            std::iter::once(None)
                .chain(page.providers.iter().map(Some))
                .enumerate()
                .map(|(index, p)| {
                    let source = p.map(|p| p.display_name.clone());
                    let label = source
                        .clone()
                        .map(SharedString::from)
                        .unwrap_or_else(|| t(k::platformFilter::all));
                    let button = Button::new(("usage-platform", index), label)
                        .disabled(p.is_some_and(|p| p.call_count == 0))
                        .on_click(cx.listener(move |p, _, _, cx| {
                            p.model.update(cx, |m, cx| m.select(source.clone(), cx))
                        }));
                    let selected = p.map(|p| &p.display_name) == model.source.as_ref();
                    div()
                        .debug_selector(move || format!("usage-source-{index}"))
                        .child(if selected {
                            button.primary()
                        } else {
                            button.ghost()
                        })
                }),
        );
        stack().child(metrics).child(sources)
    }
}
impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.model.read(cx);
        let scan = self.snapshot.as_ref().and_then(|p| p.overview.last_scan_ms);
        let freshness = if model.refreshing {
            t(k::scanning)
        } else if model.scanning {
            t(k::scanningBackground)
        } else if let Some(ms) = scan {
            t_with(k::lastRefreshed, &[("time", &time(ms))])
        } else {
            t(k::neverRefreshed)
        };
        let target = self.target.read(cx).state().active();
        let scope = if target.kind == skillport_core::targets::TargetKind::Local {
            t(k::scope::local)
        } else {
            t_with(k::scope::remote, &[("label", &target.label)])
        };
        let header = PageHeader::new("usage-header", t(k::title))
            .subtitle(scope)
            .action(
                Button::new("usage-refresh", t(k::refresh))
                    .icon(IconName::RefreshCw)
                    .disabled(model.refreshing)
                    .on_click(
                        cx.listener(|p, _, _, cx| p.model.update(cx, |m, cx| m.refresh(true, cx))),
                    ),
            );
        let tokens = theme::tokens(cx);
        let mut body = stack()
            .p(spacing::PAGE)
            .pt(spacing::SM)
            .gap(spacing::LG)
            .child(muted(freshness, cx));
        if let Some(scope) = model
            .scope
            .as_ref()
            .filter(|s| s.is_remote && !s.remote_reachable)
        {
            let key = if model.cached {
                k::remoteUnreachableCached
            } else {
                k::remoteUnreachableEmpty
            };
            body = body.child(
                div()
                    .text_color(tokens.warning_text)
                    .child(t_with(key, &[("host", &scope.label)])),
            );
        } else if let Some(e) = &model.error {
            body = body.child(
                div()
                    .text_color(tokens.danger)
                    .child(format_backend_error(e)),
            )
        } else if model.cached {
            body = body.child(
                div()
                    .text_color(tokens.warning_text)
                    .child(t(k::showingCachedAfterError)),
            )
        }
        if let Some(page) = self.snapshot.clone() {
            body = body.child(self.summary(&page, cx));
            if let Some((skill, data)) = &model.detail {
                body = body.child(self.details(skill, data.as_ref(), cx));
            }
            let table = self.table(&page, cx);
            let activity = card(cx)
                .child(heading(t(k::panels::heatmap)))
                .child(self.chart.draw(false, cx));
            let activity = stack()
                .gap(spacing::LG)
                .child(activity)
                .child(self.recent(&page, cx));
            let pair = if self.width >= size::DASHBOARD_SPLIT {
                row()
                    .items_start()
                    .gap(spacing::LG)
                    .child(table.flex_1())
                    .child(activity.w(size::TOAST_W))
            } else {
                stack().gap(spacing::LG).child(table).child(activity)
            };
            body = body
                .child(pair)
                .child(self.providers(&page, cx))
                .child(self.unused_panel(cx));
        } else if model.error.is_none() {
            body = body
                .child(Skeleton::new(size::LIST_ROW))
                .child(Skeleton::new(size::CONTROL_H))
                .child(card(cx).children((0..7).map(|_| Skeleton::new(size::LIST_ROW))))
        }
        stack()
            .size_full()
            .gap_0()
            .text_color(tokens.ink)
            .text_role(TextRole::Body)
            .child(header)
            .child(
                div()
                    .id("usage-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            )
    }
}
