//! One active review surface per page. The request lifetime follows the surface.
use super::*;
use crate::theme::tokens::size;
use gpui::Div;
use std::cell::Cell;
use std::rc::Rc;
use view::{Install, Step};
mod install;

pub(super) const KEY: &str = "skills-cli-surface";

pub(super) enum Mode {
    Install,
}

struct Panel {
    model: Entity<SkillsCliModel>,
    data: Arc<Inventory>,
    mode: Mode,
    locked: Rc<Cell<bool>>,
    error: Option<SharedString>,
    input: Entity<InputState>,
    install: Install,
    sizes: ui::FixedRows,
    scroll: ui::VirtualListScrollHandle,
}

impl Page {
    pub(super) fn open(&self, mode: Mode, w: &mut Window, cx: &mut Context<Self>) {
        let Some(data) = self.inventory.clone() else {
            return;
        };
        if self.busy(cx) {
            return;
        }
        let title = match mode {
            Mode::Install if data.doctor.is_err() => return,
            Mode::Install => t(k::install::title),
        };
        let locked = Rc::new(Cell::new(false));
        let model = self.model.clone();
        let panel = cx.new(|cx: &mut Context<Panel>| {
            cx.observe_in(&model, w, |p, model, w, cx| {
                let m = model.read(cx);
                if !m.local {
                    p.locked.set(false);
                    ui::close_dialog(KEY, w, cx);
                    return;
                }
                if let Some(data) = m.data.clone() {
                    p.data = data;
                }
                cx.notify();
            })
            .detach();
            cx.subscribe_in(&model, w, |p, _, outcome: &Outcome, w, cx| {
                p.receive(outcome, w, cx)
            })
            .detach();
            let input = ui::input_state(t(k::sourcePlaceholder), w, cx);
            Panel {
                model: model.clone(),
                data,
                mode,
                locked: locked.clone(),
                error: None,
                input,
                install: Install::default(),
                sizes: ui::FixedRows::new(size::LIST_ROW),
                scroll: ui::VirtualListScrollHandle::new(),
            }
        });
        ui::Dialog::sheet(KEY, title)
            .body(panel)
            .lock_while(locked)
            .on_close(move |_, cx| {
                model.update(cx, |m, cx| m.dismiss_reads(cx));
            })
            .open(w, cx);
    }
}

fn column() -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(spacing::SM)
        .flex_shrink_0()
}
fn row() -> Div {
    div().flex().flex_wrap().items_center().gap(spacing::SM)
}
fn meta(label: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Meta)
        .text_color(theme::tokens(cx).muted)
        .child(label.into())
}
fn tagged(id: &'static str, element: impl IntoElement) -> Div {
    div().debug_selector(move || id.into()).child(element)
}
impl Panel {
    fn busy(&self, cx: &App) -> bool {
        self.model.read(cx).job().is_some()
    }
    fn submit(&mut self, request: Request, cx: &mut Context<Self>) {
        let lock = matches!(
            request,
            Request::Install(_) | Request::Placement(..) | Request::Recover(_) | Request::Verify(_)
        );
        if self.model.update(cx, |m, cx| m.run(request, cx)) {
            self.locked.set(lock);
            self.error = None;
            cx.notify();
        }
    }
    fn receive(&mut self, outcome: &Outcome, w: &mut Window, cx: &mut Context<Self>) {
        self.locked.set(false);
        match outcome {
            Outcome::Failed(_, err) => self.error = Some(i18n::format_backend_error(err)),
            Outcome::Done(Reply::Preview(preview)) => {
                self.install.publish(
                    &preview.source,
                    preview.skills.clone(),
                    &self.data.snapshot.skills,
                    &self.data.targets,
                );
            }
            Outcome::Done(Reply::Installed(summary, warning)) => {
                ui::close_dialog(KEY, w, cx);
                let message = t_with(
                    k::addSuccess,
                    &[
                        ("count", &summary.installed_skills.to_string()),
                        ("platforms", &summary.targeted_platforms.to_string()),
                    ],
                );
                Toast::success(message).push(w, cx);
                if let Some(error) = warning {
                    Toast::warning(t_with(
                        k::install::recentPushWarning,
                        &[("error", &i18n::format_backend_error(error))],
                    ))
                    .push(w, cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }
    fn choices(
        &mut self,
        count: usize,
        render: fn(&Self, usize, &Context<Self>) -> Div,
        cx: &Context<Self>,
    ) -> Div {
        let heights = self.sizes.sizes(count);
        div().h(size::LIST_ROW * count.min(7) as f32).child(
            ui::virtual_list(
                cx.entity(),
                "cli-choices",
                heights,
                move |this, range, _, cx| {
                    range
                        .map(|i| render(this, i, cx).h(size::LIST_ROW).overflow_hidden())
                        .collect()
                },
            )
            .track_scroll(&self.scroll)
            .size_full(),
        )
    }
}

impl Render for Panel {
    fn render(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match self.mode {
            Mode::Install => self.install_view(cx),
        };
        column()
            .children(
                self.error
                    .clone()
                    .map(|e| div().text_color(theme::tokens(cx).danger).child(e)),
            )
            .child(content)
    }
}
