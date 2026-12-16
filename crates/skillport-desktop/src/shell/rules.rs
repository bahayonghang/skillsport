//! Retained Local rule library. Only the first visit creates an editor or starts I/O.
use crate::{
    i18n::{
        self,
        keys::{common, rules as k},
        t, t_with,
    },
    models::{
        rules::{Job, Outcome, Request, RulesModel, State},
        target::TargetModel,
    },
    theme::{
        self,
        tokens::{radius, size, spacing},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{self, Button, IconButton, IconName, InputEvent, InputState, PageHeader},
};
use gpui::{
    div, AnyElement, App, AppContext as _, Context, Div, Entity, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window,
};
use skillport_core::services::rules::*;
use skillport_core::targets::TargetKind;
mod links;
mod review;
mod split;
use review::Mode;

pub(super) struct Slot {
    model: Entity<RulesModel>,
    target: Entity<TargetModel>,
    page: Option<Entity<Page>>,
}
impl Slot {
    pub(super) fn new(model: Entity<RulesModel>, target: Entity<TargetModel>) -> Self {
        Self {
            model,
            target,
            page: None,
        }
    }
    pub(super) fn render(&mut self, w: &mut Window, width: Pixels, cx: &mut App) -> AnyElement {
        let page = self.page.get_or_insert_with(|| {
            cx.new(|cx| Page::new(self.model.clone(), self.target.clone(), w, cx))
        });
        page.update(cx, |p, _| p.width = width);
        page.clone().into_any_element()
    }
}

struct Page {
    model: Entity<RulesModel>,
    width: Pixels,
    split: split::Split,
    reader: ui::DocumentReader,
    view: usize,
    search: Entity<InputState>,
    rows: ui::FixedRows,
    editor: Option<(String, Entity<ui::EditorState>)>,
}

fn sync(model: &Entity<RulesModel>, target: &Entity<TargetModel>, cx: &mut App) {
    let s = target.read(cx).state();
    let id = (s.is_resolved() && s.switching().is_none() && s.active().kind == TargetKind::Local)
        .then(|| s.active().id.clone());
    model.update(cx, |m, cx| m.run(cx, |s| s.set_target(id.as_deref())));
}

fn tagged(id: &'static str, item: impl IntoElement) -> Div {
    div().debug_selector(move || id.into()).child(item)
}
fn row() -> Div {
    div().flex().items_center().flex_wrap().gap(spacing::SM)
}
fn column() -> Div {
    div().flex().flex_col().min_w_0().min_h_0().gap(spacing::SM)
}
fn meta(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Meta)
        .text_color(theme::tokens(cx).muted)
        .child(text.into())
}
fn message(code: &str) -> SharedString {
    i18n::catalog()
        .find(&format!("backendErrors.{code}"))
        .map(t)
        .unwrap_or_else(|| t(i18n::keys::shell::operationFailed))
}

impl Page {
    fn new(
        model: Entity<RulesModel>,
        target: Entity<TargetModel>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = ui::input_state(t(k::search), w, cx);
        cx.subscribe(&search, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        cx.observe(&target, |p, target, cx| sync(&p.model, &target, cx))
            .detach();
        cx.observe_in(&model, w, |p, _, w, cx| {
            p.sync_editor(w, cx);
            cx.notify();
        })
        .detach();
        sync(&model, &target, cx);
        Self {
            model,
            split: split::Split::new(cx),
            reader: ui::DocumentReader::default(),
            view: 0,
            width: size::WINDOW_W,
            search,
            rows: ui::FixedRows::new(size::PAGE_HEADER),
            editor: None,
        }
    }

    fn sync_editor(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let state = &self.model.read(cx).state;
        let Some(d) = &state.detail else {
            self.editor = None;
            self.view = 0;
            return;
        };
        let body = state.body().unwrap_or_default();
        if self
            .editor
            .as_ref()
            .is_some_and(|(name, e)| name == &d.name && e.read(cx).value().as_ref() == body)
        {
            return;
        }
        let name = d.name.clone();
        let editor = ui::markdown_editor(body.to_owned(), w, cx);
        cx.subscribe(&editor, |page, e, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change)
                && page.editor.as_ref().is_some_and(|(_, active)| *active == e)
            {
                let value = e.read(cx).value().to_string();
                page.model.update(cx, |m, cx| {
                    m.state.edit(value);
                    cx.notify();
                });
            }
        })
        .detach();
        self.editor = Some((name, editor));
    }

    fn run(&self, cx: &mut App, action: impl FnOnce(&mut State) -> Option<Request>) {
        self.model.update(cx, |m, cx| m.run(cx, action));
    }
    fn select(&self, name: &str, w: &mut Window, cx: &mut Context<Self>) {
        let s = &self.model.read(cx).state;
        if s.pending.busy() || s.detail.as_ref().is_some_and(|d| d.name == name) {
            return;
        }
        if s.dirty() {
            self.open(Mode::Switch(name.into()), w, cx);
        } else {
            self.run(cx, |s| s.select(name));
        }
    }

    fn list(&mut self, cx: &mut Context<Self>) -> Div {
        let s = &self.model.read(cx).state;
        let query = self.search.read(cx).value();
        let indices = s.matches(&query);
        let list = column().w(self.list_width()).flex_shrink_0().child(tagged(
            "rules-search",
            ui::search_input("search", &self.search).label(t(k::search)),
        ));
        if indices.is_empty() {
            return list.child(meta(
                t(if s.pending.has(Job::List) {
                    common::loading
                } else if query.is_empty() {
                    k::empty
                } else {
                    k::noResults
                }),
                cx,
            ));
        }
        let sizes = self.rows.sizes(indices.len());
        list.child(
            div().flex_1().min_h_0().child(
                ui::virtual_list(cx.entity(), "rule-files", sizes, move |p, range, w, cx| {
                    range.map(|i| p.file(indices[i], w, cx)).collect()
                })
                .size_full(),
            ),
        )
    }

    fn file(&self, i: usize, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.model.read(cx).state;
        let Some((data, r)) = s
            .snapshot
            .as_ref()
            .and_then(|d| d.rules.get(i).map(|r| (d, r)))
        else {
            return div().into_any_element();
        };
        let path = std::path::Path::new(&data.root_path)
            .join(&r.name)
            .display()
            .to_string();
        let selected = s.detail.as_ref().is_some_and(|d| d.name == r.name);
        let name = r.name.clone();
        let title = r.title.clone();
        let dirty = s.drafts.dirty(&name);
        let color = theme::tokens(cx);
        let id = gpui::ElementId::from(("rules-row", i));
        let focus = ui::keyed_focus(&id, None, w, cx);
        let mut item = column()
            .id(id)
            .track_focus(&focus.clone().tab_stop(true))
            .debug_selector(move || format!("rules-row-{i}"))
            .role(Role::Button)
            .aria_label(t_with(k::selectRule, &[("name", &name)]))
            .aria_selected(selected)
            .h(self.rows.height())
            .justify_center()
            .gap_0()
            .px(spacing::MD)
            .rounded(radius::CONTROL)
            .cursor_pointer()
            .hover(move |s| s.bg(color.hover))
            .child(div().truncate().semibold().child(title))
            .child(
                meta(
                    if dirty {
                        format!("{}  {}", t(k::unsaved), name)
                    } else {
                        name.clone()
                    },
                    cx,
                )
                .truncate(),
            );
        if selected {
            item = item.bg(color.selection).child(
                div()
                    .absolute()
                    .left_0()
                    .top(spacing::SM)
                    .bottom(spacing::SM)
                    .w(size::SELECTION_BAR)
                    .bg(color.accent)
                    .rounded(radius::PILL),
            );
        }
        if ui::focus_visible(&focus, w) {
            item = item.shadow(ui::ring(color.accent));
        }
        ui::with_tooltip(
            ("rule-tip", i),
            path.into(),
            item.on_click(cx.listener(move |p, _, w, cx| p.select(&name, w, cx))),
        )
        .into_any_element()
    }

    fn detail(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let s = &self.model.read(cx).state;
        let panel = column().flex_1();
        let (Some(d), Some((_, editor))) = (&s.detail, &self.editor) else {
            return panel.child(meta(
                t(if s.pending.has(Job::Read) {
                    common::loading
                } else {
                    k::selectHint
                }),
                cx,
            ));
        };
        let status = if s.dirty() {
            "rules-dirty"
        } else {
            "rules-clean"
        };
        let save = Button::new("rule-save", t(common::save))
            .primary()
            .disabled(!s.editable() || !s.dirty() || s.pending.busy() || s.reload_required)
            .on_click(cx.listener(|p, _, _, cx| p.run(cx, |s| s.save(None))));
        let delete = Button::new("rules-remove", t(common::delete))
            .ghost()
            .disabled(s.pending.busy() || s.reload_required)
            .on_click(cx.listener(|p, _, w, cx| p.open(Mode::Delete, w, cx)));
        let page = cx.weak_entity();
        let views = ui::Segmented::tabs("rule-view", t(k::viewMode))
            .items([t(k::modes::body), t(k::modes::preview), t(k::modes::source)])
            .selected(self.view)
            .on_change(move |view, _, cx| {
                page.update(cx, |p, cx| {
                    p.view = view;
                    cx.notify();
                })
                .ok();
            });
        let mut panel = panel
            .child(
                row()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_role(TextRole::Title)
                            .truncate()
                            .child(d.name.clone()),
                    )
                    .child(tagged(
                        status,
                        meta(
                            t(if s.pending.has(Job::Write) {
                                k::saving
                            } else if s.dirty() {
                                k::unsaved
                            } else {
                                k::saved
                            }),
                            cx,
                        ),
                    )),
            )
            .child(
                row()
                    .justify_between()
                    .child(tagged("rules-views", views))
                    .child(row().child(tagged("rules-delete", delete)).child(save)),
            );
        if !s.editable() {
            panel = panel.child(meta(t(k::unsupportedHint), cx));
        }
        if s.disk_changed() {
            panel = panel.child(meta(t(k::diskChanged), cx));
        }
        let links = self.links(cx);
        if self.view == 1 {
            let body = s.body().unwrap_or_default().to_owned();
            return panel
                .child(
                    div()
                        .debug_selector(|| "rules-preview".into())
                        .min_h_0()
                        .flex_1()
                        .child(self.reader.preview(&body, cx)),
                )
                .child(links);
        }
        if self.view == 2 {
            let source = d.source.clone();
            return panel
                .child(
                    div()
                        .debug_selector(|| "rules-source".into())
                        .min_h_0()
                        .flex_1()
                        .child(self.reader.source(&source, w, cx)),
                )
                .child(links);
        }
        panel
            .child(
                div()
                    .debug_selector(|| "rules-editor".into())
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .border_1()
                    .border_color(theme::tokens(cx).control_edge)
                    .rounded(radius::CONTROL)
                    .on_key_down(cx.listener(|p, e: &KeyDownEvent, _, cx| {
                        let key = &e.keystroke;
                        if key.key == "s"
                            && (key.modifiers.control || key.modifiers.platform)
                            && !key.modifiers.alt
                            && !key.modifiers.shift
                        {
                            cx.stop_propagation();
                            p.run(cx, |s| s.save(None));
                        }
                    }))
                    .child(ui::body_editor(editor, !s.editable())),
            )
            .child(links)
    }
}

impl Render for Page {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.model.read(cx).state;
        let header = PageHeader::new("rules-header", t(k::title));
        let shell = div().flex().flex_col().size_full();
        if s.pending.target.is_none() {
            return shell.child(header).child(
                ui::EmptyState::new("rules-remote", t(k::localOnly))
                    .description(t(k::localOnlyDetail)),
            );
        }
        let mut header = header
            .action(tagged(
                "rules-refresh",
                IconButton::new("rule-refresh", IconName::RefreshCw, t(common::refresh))
                    .disabled(s.pending.busy())
                    .on_click(cx.listener(|p, _, _, cx| p.run(cx, State::load))),
            ))
            .action(tagged(
                "rules-import",
                Button::new("import", t(k::importExisting))
                    .disabled(s.pending.busy() || s.reload_required)
                    .on_click(cx.listener(|p, _, w, cx| p.open(Mode::Import, w, cx))),
            ))
            .action(tagged(
                "rules-new",
                Button::new("new-rule", t(k::newRule))
                    .icon(IconName::Plus)
                    .primary()
                    .disabled(s.pending.busy() || s.reload_required)
                    .on_click(cx.listener(|p, _, w, cx| p.open(Mode::Create, w, cx))),
            ));
        if let Some(data) = &s.snapshot {
            header = header.subtitle(data.root_path.clone());
        }
        let mut shell = shell.child(header);
        if let Some(data) = &s.snapshot {
            if !data.recovery_operations.is_empty() {
                let mut ops = column()
                    .id("recovery-operations")
                    .max_h(size::PAGE_HEADER)
                    .overflow_y_scroll();
                for (i, op) in data.recovery_operations.iter().enumerate() {
                    let item = op.clone();
                    let review = Button::new(("review", i), t(k::reviewRecovery))
                        .disabled(s.pending.busy() || s.reload_required)
                        .on_click(cx.listener(move |p, _, w, cx| {
                            p.open(Mode::Recover(item.clone()), w, cx)
                        }));
                    ops = ops.child(
                        row()
                            .flex_shrink_0()
                            .px(spacing::LG)
                            .child(
                                div()
                                    .flex_1()
                                    .text_color(theme::tokens(cx).warning_text)
                                    .child(t_with(k::recoveryNeeded, &[("name", &op.name)])),
                            )
                            .child(tagged("rules-recovery", review)),
                    );
                }
                shell = shell.child(ops);
            }
        }
        if s.reload_required {
            shell = shell.child(meta(t(k::reloadRequired), cx).px(spacing::LG));
        }
        if let Some(code) = &s.error {
            shell = shell.child(tagged(
                "rules-error",
                div()
                    .px(spacing::LG)
                    .id("alert")
                    .role(Role::Alert)
                    .text_color(theme::tokens(cx).danger)
                    .child(message(code)),
            ));
        }
        shell.child(self.panes(w, cx))
    }
}
