//! Retain layer filters across navigation without reading log files at startup.
use crate::{
    core_state::CoreState,
    i18n::{
        keys::{common, logs as k},
        t, t_count, t_with, Key,
    },
    models::{
        logs::{Filter, Layer, Rows, Selection},
        settings::{LogsDensity, SettingsModel},
        target::TargetModel,
    },
    theme::{
        self,
        tokens::{radius, size, spacing},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{
        self, Button, Dialog, DialogAction, IconButton, IconName, InputState, StatusChip, Toast,
        Tone,
    },
    views::logs::{self as view, correlation_id, Diagnostic},
};
use gpui::{
    div, AnyElement, App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render,
    ScrollStrategy, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Task,
    Window,
};
use skillport_core::{db::OperationLogEntry, logging::RuntimeLogLine};
mod detail;
mod filters;
mod recovery;
mod table;
mod toolbar;

pub(super) struct Slot {
    core: CoreState,
    target: Entity<TargetModel>,
    page: Option<Entity<Page>>,
    visible: bool,
}
impl Slot {
    pub fn new(core: CoreState, target: Entity<TargetModel>) -> Self {
        Self {
            core,
            target,
            page: None,
            visible: false,
        }
    }
    pub fn show(&mut self, visible: bool, width: Pixels, w: &mut Window, cx: &mut App) {
        if visible {
            let page = self.page.get_or_insert_with(|| {
                cx.new(|cx| Page::new(self.core.clone(), self.target.clone(), w, cx))
            });
            page.update(cx, |page, cx| {
                if !self.visible {
                    page.refresh(cx);
                    w.focus(&page.focus, cx);
                }
                if page.width != width {
                    page.width = width;
                    cx.notify();
                }
            });
        } else if self.visible {
            if let Some(page) = &self.page {
                page.update(cx, |page, _| page.detail = None);
            }
        }
        self.visible = visible;
    }
    pub fn render(&self) -> AnyElement {
        self.page
            .clone()
            .expect("shown logs page")
            .into_any_element()
    }
}

fn row() -> Div {
    div().flex().items_center().gap(spacing::SM)
}
fn column() -> Div {
    div().flex().flex_col().gap(spacing::SM)
}
fn tagged(tag: &'static str, child: impl IntoElement) -> Div {
    div().debug_selector(move || tag.into()).child(child)
}
fn display(raw: &str) -> SharedString {
    if raw.is_empty() {
        t(common::unknown)
    } else {
        raw.to_owned().into()
    }
}

struct Page {
    core: CoreState,
    recovery: Entity<crate::models::logs::recovery::Recovery>,
    layers: [Entity<Layer>; 2],
    inputs: [Entity<InputState>; 2],
    runtime: bool,
    focus: FocusHandle,
    width: Pixels,
    active: usize,
    sizes: ui::FixedRows,
    scroll: ui::VirtualListScrollHandle,
    detail: Option<Task<()>>,
    writing: Option<Task<()>>,
}

impl Page {
    fn new(
        core: CoreState,
        target: Entity<TargetModel>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let layers = [false, true].map(|runtime| cx.new(|_| Layer::new(core.clone(), runtime)));
        let inputs = [k::searchPlaceholder, k::runtime::searchPlaceholder]
            .map(|key| ui::input_state(t(key), w, cx));
        for (i, layer) in layers.iter().enumerate() {
            cx.observe(layer, |_, _, cx| cx.notify()).detach();
            cx.subscribe(&inputs[i], move |page, field, event, cx| {
                if matches!(event, ui::InputEvent::Change) {
                    let query = field.read(cx).value().to_string();
                    let mut filter = page.layers[i].read(cx).filter.clone();
                    if query != filter.query {
                        filter.query = query;
                        page.reset_position();
                        page.layers[i].update(cx, |l, cx| l.change(filter, true, cx));
                    }
                }
            })
            .detach();
        }
        cx.observe(&SettingsModel::global(cx), |_, _, cx| cx.notify())
            .detach();
        let recovery =
            cx.new(|cx| crate::models::logs::recovery::Recovery::new(core.clone(), target, cx));
        cx.observe(&recovery, |_, _, cx| cx.notify()).detach();
        Self {
            core,
            layers,
            inputs,
            recovery,
            runtime: false,
            focus: cx.focus_handle().tab_stop(true),
            width: Pixels::ZERO,
            active: 0,
            sizes: ui::FixedRows::new(size::LIST_ROW),
            scroll: ui::VirtualListScrollHandle::new(),
            detail: None,
            writing: None,
        }
    }
    fn layer(&self) -> &Entity<Layer> {
        &self.layers[usize::from(self.runtime)]
    }
    fn input(&self) -> &Entity<InputState> {
        &self.inputs[usize::from(self.runtime)]
    }
    fn reset_position(&mut self) {
        self.active = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Nearest);
        self.detail = None;
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.reset_position();
        self.layer().update(cx, Layer::reload);
        if !self.runtime {
            self.recovery.update(cx, |state, cx| {
                state.sync(cx);
                state.run(crate::models::logs::recovery::Action::List, cx);
            });
        }
    }
    fn apply(&mut self, filter: Filter, w: &mut Window, cx: &mut Context<Self>) {
        self.reset_position();
        if self.input().read(cx).value().as_ref() != filter.query {
            self.input()
                .update(cx, |input, cx| input.set_value(filter.query.clone(), w, cx));
        }
        self.layer()
            .update(cx, |layer, cx| layer.change(filter, false, cx));
    }
    fn change_layer(
        &mut self,
        runtime: bool,
        id: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.runtime = runtime;
        w.focus(&self.focus, cx);
        if let Some(id) = id {
            self.apply(
                Filter {
                    id,
                    ..Default::default()
                },
                w,
                cx,
            );
        } else {
            self.refresh(cx);
        }
        cx.notify();
    }
    fn on_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = &e.keystroke;
        if self.input().read(cx).focus_handle(cx).is_focused(w)
            || key.modifiers != Default::default()
        {
            return;
        }
        match key.key.as_str() {
            "/" => w.focus(&self.input().read(cx).focus_handle(cx), cx),
            "r" => self.refresh(cx),
            "e" => self.save(w, cx),
            "up" | "down" if self.layer().read(cx).rows.count() > 0 => {
                let last = self.layer().read(cx).rows.count() - 1;
                self.active = if key.key == "up" {
                    self.active.saturating_sub(1)
                } else {
                    (self.active + 1).min(last)
                };
                self.scroll
                    .scroll_to_item(self.active, ScrollStrategy::Nearest);
                w.focus(&self.focus, cx);
                cx.notify();
            }
            "enter" if self.focus.is_focused(w) => self.open(self.active, w, cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let dense = SettingsModel::global(cx).read(cx).logs_density() == LogsDensity::Compact;
        let height = if dense { size::NAV_ROW } else { size::LIST_ROW };
        if self.sizes.height() != height {
            self.sizes = ui::FixedRows::new(height);
        }
        let layer = self.layer().clone();
        let data = layer.read(cx);
        let count = data.rows.count();
        let widths = self.sizes.sizes(count);
        let mut panel = column()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .px(spacing::PAGE)
            .pb(spacing::LG)
            .text_role(TextRole::Body)
            .text_color(tokens.ink)
            .child(self.header(data, dense, cx))
            .child(self.toolbar(data, cx));
        if let Rows::Operations { summary, .. } = &data.rows {
            panel = panel
                .children(self.banner(cx))
                .child(self.metrics(summary, cx));
        }
        let mut table = div()
            .flex()
            .flex_col()
            .min_h_0()
            .flex_1()
            .overflow_hidden()
            .bg(tokens.card_bg)
            .border_1()
            .border_color(tokens.border)
            .rounded(radius::CARD);
        if data.failed {
            table = table.child(
                row()
                    .p(spacing::SM)
                    .text_color(tokens.danger)
                    .child(t(k::diagnostics::reasons::unavailable))
                    .child(
                        Button::new("logs-retry", t(common::retry))
                            .on_click(cx.listener(|page, _, _, cx| page.refresh(cx))),
                    ),
            );
        }
        if count > 0 {
            table = table.child(self.headings(cx)).child(
                div().flex_1().min_h_0().child(
                    ui::virtual_list(cx.entity(), "log-rows", widths, |this, range, w, cx| {
                        range.map(|i| this.line(i, w, cx)).collect::<Vec<_>>()
                    })
                    .track_scroll(&self.scroll)
                    .size_full(),
                ),
            );
        } else if data.loading() {
            table = table.child(ui::skeleton_rows("loading-logs", 8, height));
        } else if !data.failed {
            let key = match &data.rows {
                Rows::Runtime { selected: None, .. } => k::runtime::emptyFiles,
                Rows::Runtime { .. } => k::runtime::emptyFiltered,
                _ => k::empty,
            };
            table = table.child(
                div()
                    .debug_selector(|| "logs-empty".into())
                    .p(spacing::XL)
                    .text_color(tokens.muted)
                    .child(t(key)),
            );
        }
        let footer = self.footer(data, cx);
        div()
            .id("operation-logs")
            .size_full()
            .track_focus(&self.focus)
            .key_context("OperationLogs")
            .on_key_down(cx.listener(Self::on_key))
            .child(panel.child(table).child(footer))
    }
}
