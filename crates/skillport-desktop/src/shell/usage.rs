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
        tokens::{radius, size, spacing, usage as geo},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{
        self, Button, Icon, IconButton, IconName, PageHeader, Segmented, Skeleton, Toast,
        VirtualListScrollHandle,
    },
    views::usage::{self as view, Filter, Order, Sort},
};
use gpui::{
    div, prelude::FluentBuilder as _, AnyElement, App, Context, Div, Entity, EventEmitter,
    FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels,
    Point, Render, Role, ScrollHandle, ScrollStrategy, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window,
};
use skillport_core::services::usage::{
    aggregate::RecentSkillCall, UsagePageSnapshot, UsageSkillMatchStatus as Match,
};
use std::{collections::HashMap, sync::Arc};
mod activity;
mod chart;
mod detail;
mod layout;
mod ranking;
mod sources;
mod table;
mod unused;
use layout::{cover, list_note, message, rows_area, Pane, Sight, Tab};
gpui::actions!(usage, [NextTab, PrevTab]);
const RANKING: &str = "UsageRanking";
pub(super) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        gpui::KeyBinding::new("tab", NextTab, Some(RANKING)),
        gpui::KeyBinding::new("shift-tab", PrevTab, Some(RANKING)),
    ]);
}

pub(super) struct Page {
    model: Entity<UsageModel>,
    target: Entity<TargetModel>,
    visible: bool,
    /// Like the filters, kept until the application closes.
    tab: Tab,
    /// The third tab was chosen after that. Where the activity has a column
    /// instead, the list of `tab` is open.
    activity: bool,
    page_scroll: ScrollHandle,
    /// Where the page was scrolled to when a detail took the list's place.
    list_at: Option<Point<Pixels>>,
    /// What the page scrolls to once it is laid out.
    sight: Option<Sight>,
    /// The figures of the open detail, and the projects at their end.
    detail_scroll: ScrollHandle,
    projects: VirtualListScrollHandle,
    recent_focus: HashMap<u64, CallFocus>,
    /// Kept while a detail stands in for the calls.
    recent_scroll: ScrollHandle,
    recent_origin: Option<u64>,
    width: Pixels,
    /// The width, what was in the list's place and whether a detail was open in
    /// the last frame, and whether that was new to a page that was open already.
    shape: (Pixels, Pane, bool),
    moved: bool,
    /// The focus of a control that is gone went to the list or the activity.
    /// Nobody went there, so nothing scrolls.
    handed_over: bool,
    snapshot: Option<Arc<UsagePageSnapshot>>,
    rank: Vec<usize>,
    order: Order<Sort>,
    filter: Filter,
    /// Calls of the most called skill, whatever the filter shows.
    most: i64,
    /// The row that was clicked or that the keyboard was on.
    active: Option<usize>,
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

/// The controls of a recent call. The keyboard brings the call into sight,
/// whichever of them it comes to.
struct CallFocus {
    call: FocusHandle,
    open: FocusHandle,
    _on_focus: [Subscription; 2],
}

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
        .p(spacing::LG)
        .gap(spacing::MD)
}
/// The padding of a card and the line around it, on both sides together.
fn card_edges() -> Pixels {
    (spacing::LG + size::HAIRLINE) * 2.
}
fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Meta)
        .text_color(theme::tokens(cx).muted)
        .child(text.into())
}
/// Text with a place in the accessibility tree; [`Role::Status`] and
/// [`Role::Alert`] are read out when it changes.
fn spoken(id: &'static str, role: Role, text: SharedString) -> Stateful<Div> {
    let area = div()
        .id(id)
        .debug_selector(move || id.into())
        .role(role)
        .child(text.clone());
    match role {
        Role::Label => area.aria_value(text),
        _ => area.aria_label(text),
    }
}
fn heading(text: SharedString) -> impl IntoElement {
    div()
        .id(text.clone())
        .role(Role::Heading)
        .text_role(TextRole::Title)
        .child(text)
}
/// An area that scrolls inside the page. As around a virtual list, the wheel
/// moves the page only once the area is at its end.
fn scroll_area(id: &'static str, scroll: &ScrollHandle) -> Stateful<Div> {
    let area = scroll.clone();
    div()
        .id(id)
        .debug_selector(move || id.into())
        .absolute()
        .size_full()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .on_scroll(move |event, window, cx| {
            // The area has moved by now, past its end if that was near.
            let by = event.delta.pixel_delta(window.line_height()).y;
            let before = area.offset().y - by;
            let end = if by < Pixels::ZERO {
                -area.max_offset().y
            } else {
                Pixels::ZERO
            };
            if before != end {
                cx.stop_propagation()
            }
        })
}
/// Height of a line of `role`, at any text size.
fn line(role: TextRole) -> Pixels {
    role.scaled_size() * role.line_height()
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
fn status_key(s: Match) -> crate::i18n::Key {
    match s {
        Match::Matched => k::r#match::matched,
        Match::Ambiguous => k::r#match::ambiguous,
        Match::Unmatched => k::r#match::unmatched,
    }
}
fn status(s: Match, cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    let color = match s {
        Match::Matched => tokens.accent,
        Match::Ambiguous => tokens.warning_text,
        Match::Unmatched => tokens.muted,
    };
    row()
        .gap(spacing::XS)
        .child(div().size(size::STATUS_DOT).rounded(radius::PILL).bg(color))
        .child(muted(t(status_key(s)), cx))
}

impl Page {
    pub(super) fn new(
        model: Entity<UsageModel>,
        target: Entity<TargetModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_in(&model, window, |p, m, w, cx| {
            let next = m.read(cx).page.clone();
            if !matches!((&p.snapshot,&next),(Some(a),Some(b)) if Arc::ptr_eq(a,b)) {
                p.snapshot = next;
                let keys = p
                    .snapshot
                    .as_ref()
                    .map(|data| view::recent_keys(&data.recent))
                    .unwrap_or_default();
                p.recent_focus.retain(|key, _| keys.contains(key));
                for key in keys {
                    p.recent_focus.entry(key).or_insert_with(|| {
                        let [call, open] = [(); 2].map(|_| cx.focus_handle().tab_stop(true));
                        let _on_focus = [&call, &open].map(|control| {
                            cx.on_focus(control, w, move |p, w, cx| p.call_focused(key, w, cx))
                        });
                        CallFocus {
                            call,
                            open,
                            _on_focus,
                        }
                    });
                }
                let days = p.snapshot.as_ref().map_or(&[][..], |p| &p.overview.heatmap);
                p.chart.set(days, m.read(cx).today());
                p.reorder();
            }
            let detail = m
                .read(cx)
                .detail
                .as_ref()
                .and_then(|(_, d)| d.as_ref()?.as_ref().ok());
            p.unused.update(m.read(cx).unused.clone());
            p.compact
                .set(detail.map_or(&[], |d| &d.weekly), m.read(cx).today());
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
        let rank_focus = cx.focus_handle().tab_stop(true);
        cx.on_focus(&rank_focus, window, Self::ranking_focused)
            .detach();
        let chart = chart::Chart::new(cx);
        cx.on_focus(&chart.focus, window, Self::chart_focused)
            .detach();
        let unused = unused::Panel::new(cx);
        cx.on_focus_in(&unused.focus, window, Self::unused_focused)
            .detach();
        cx.on_focus_lost(window, Self::focus_lost).detach();
        Self {
            unused,
            chart,
            compact: chart::Chart::new(cx),
            model,
            target,
            visible: false,
            tab: Tab::Ranking,
            activity: false,
            page_scroll: ScrollHandle::new(),
            list_at: None,
            sight: None,
            detail_scroll: ScrollHandle::new(),
            projects: VirtualListScrollHandle::new(),
            recent_focus: Default::default(),
            recent_scroll: ScrollHandle::new(),
            recent_origin: None,
            width: Pixels::ZERO,
            shape: (Pixels::ZERO, Pane::List, false),
            moved: false,
            handed_over: false,
            snapshot: None,
            rank: vec![],
            order: Order::by(Sort::Count),
            filter: Filter::All,
            most: 0,
            active: None,
            rank_focus,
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
            if self.split() {
                self.uncover_list()
            }
            if visible {
                cx.notify()
            }
        }
        if enter {
            // The control that lost its focus was on the page before this one.
            self.shape = self.shape(cx);
            let state = self.target.read(cx).state();
            if state.is_resolved() && state.switching().is_none() {
                let id = state.active().id.clone();
                self.model.update(cx, |m, cx| {
                    m.enter(&id, chrono::Utc::now().timestamp_millis(), cx)
                });
            }
        }
    }

    fn open_button(
        &self,
        id: &str,
        name: &str,
        tag: String,
        focus: Option<&FocusHandle>,
        cx: &Context<Self>,
    ) -> Div {
        let page = cx.entity();
        let skill = SkillKey::central(id);
        let label = t_with(k::openSkillNamed, &[("skill", name)]);
        let key = SharedString::from(tag.clone());
        div().debug_selector(move || tag.clone()).child(
            IconButton::new(key, IconName::ArrowRight, label)
                .when_some(focus, |button, focus| button.track_focus(focus))
                .on_click(move |_, _, cx| page.update(cx, |_, cx| cx.emit(skill.clone()))),
        )
    }
}
impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frame(window, cx)
    }
}
