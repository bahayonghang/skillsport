use super::*;
use std::{cell::Cell, rc::Rc};

const KEY: &str = "rules-review";
pub(super) enum Mode {
    Switch(String),
    Create,
    Delete,
    Import,
    Takeover(RuleTargetStatus),
    Recover(RuleRecoveryOperation),
}
type CreateFields = (
    Entity<InputState>,
    Entity<InputState>,
    Entity<ui::EditorState>,
);

struct Review {
    focus: gpui::FocusHandle,
    model: Entity<RulesModel>,
    mode: Mode,
    fields: Option<CreateFields>,
    rows: ui::FixedRows,
    locked: Rc<Cell<bool>>,
}

impl Page {
    pub(super) fn open(&self, mode: Mode, w: &mut Window, cx: &mut Context<Self>) {
        let model = self.model.clone();
        if model.read(cx).state.pending.busy() {
            return;
        }
        let locked = Rc::new(Cell::new(false));
        let title = match &mode {
            Mode::Create => k::newRule,
            Mode::Delete => k::deleteTitle,
            Mode::Switch(_) => k::unsavedTitle,
            Mode::Import => k::importExisting,
            Mode::Takeover(_) => k::takeOverTitle,
            Mode::Recover(_) => k::recoveryTitle,
        };
        model.update(cx, |m, _| m.state.error = None);
        let importing = matches!(mode, Mode::Import);
        let creating = matches!(mode, Mode::Create);
        let view = cx.new(|cx: &mut Context<Review>| {
            cx.observe_in(&model, w, |p, m, w, cx| {
                let s = &m.read(cx).state;
                if s.pending.target.is_none() {
                    p.locked.set(false);
                    ui::close_dialog(KEY, w, cx);
                }
                cx.notify();
            })
            .detach();
            cx.subscribe_in(&model, w, |p, _, event: &Outcome, w, cx| {
                p.locked.set(false);
                match event {
                    Outcome::Committed => ui::close_dialog(KEY, w, cx),
                    Outcome::Reviewed | Outcome::Failed => p.focus.focus(w, cx),
                }
                cx.notify();
            })
            .detach();
            let fields = creating.then(|| {
                let name = ui::input_state(t(k::fileNamePlaceholder), w, cx);
                cx.subscribe(&name, |_, _, _: &InputEvent, cx| cx.notify())
                    .detach();
                (
                    name,
                    ui::input_state(t(k::description), w, cx),
                    ui::markdown_editor(String::new(), w, cx),
                )
            });
            Review {
                fields,
                focus: cx.focus_handle(),
                model,
                mode,
                rows: ui::FixedRows::new(size::PAGE_HEADER),
                locked: locked.clone(),
            }
        });
        if importing {
            view.update(cx, |v, cx| v.submit(cx, State::preview));
        }
        let dialog = if creating || importing {
            ui::Dialog::sheet(KEY, t(title)).width(size::DIALOG_W)
        } else {
            ui::Dialog::new(KEY, t(title))
        };
        dialog.body(view).lock_while(locked).open(w, cx);
    }
}
impl Review {
    fn submit(&self, cx: &mut App, action: impl FnOnce(&mut State) -> Option<Request>) {
        if self.locked.get() {
            return;
        }
        self.locked
            .set(self.model.update(cx, |m, cx| m.run(cx, action)));
    }
}
impl Render for Review {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.model.read(cx).state;
        let busy = self.locked.get();
        let mut body = column();
        let mut actions = row().justify_end().child(
            Button::new("cancel", t(common::cancel))
                .disabled(busy)
                .on_click(|_, w, cx| ui::close_dialog(KEY, w, cx)),
        );
        match &self.mode {
            Mode::Create => {
                if let Some((name, desc, editor)) = &self.fields {
                    body = body
                        .child(t(k::newRuleHint))
                        .child(t(k::fileName))
                        .child(tagged(
                            "rules-new-name",
                            ui::TextInput::new("new-name", name)
                                .label(t(k::fileName))
                                .disabled(busy),
                        ))
                        .child(t(k::description))
                        .child(
                            ui::TextInput::new("new-description", desc)
                                .label(t(k::description))
                                .disabled(busy),
                        )
                        .child(t(k::bodyLabel))
                        .child(
                            div()
                                .debug_selector(|| "rules-new-body".into())
                                .h(size::SIDEBAR_MIN_W)
                                .flex_shrink_0()
                                .rounded(radius::CONTROL)
                                .border_1()
                                .border_color(theme::tokens(cx).control_edge)
                                .child(ui::body_editor(editor, busy)),
                        );
                    actions = actions.child(tagged(
                        "rules-create",
                        Button::new("create", t(common::create))
                            .primary()
                            .disabled(busy || name.read(cx).value().trim().is_empty())
                            .on_click(cx.listener(|p, _, _, cx| {
                                let Some((name, desc, editor)) = &p.fields else {
                                    return;
                                };
                                let name = name.read(cx).value().to_string();
                                let desc = desc.read(cx).value().to_string();
                                let value = editor.read(cx).value().to_string();
                                p.submit(cx, |s| s.create(name, desc, value));
                            })),
                    ));
                }
            }
            Mode::Delete => {
                if let Some(d) = &s.detail {
                    body = body.child(t_with(k::deleteHint, &[("name", &d.name)]));
                    for target in &d.targets {
                        body = body
                            .child(links::target_label(target))
                            .child(meta(target.path.clone(), cx));
                    }
                    actions = actions.child(tagged(
                        "rules-confirm-delete",
                        Button::new("delete-file", t(common::delete))
                            .destructive()
                            .disabled(busy || s.reload_required)
                            .on_click(cx.listener(|p, _, _, cx| p.submit(cx, State::delete))),
                    ));
                }
            }
            Mode::Takeover(target) => {
                let path = s
                    .snapshot
                    .as_ref()
                    .map(|data| format!("{}/.backups", data.root_path))
                    .unwrap_or_default();
                body = body
                    .child(t(k::takeOverHint))
                    .child(meta(target.path.clone(), cx))
                    .child(t(k::backupLocation))
                    .child(meta(path, cx));
                let target = target.clone();
                actions = actions.child(tagged(
                    "rules-takeover",
                    Button::new("confirm", t(k::takeOver))
                        .primary()
                        .disabled(busy || s.reload_required)
                        .on_click(cx.listener(move |p, _, _, cx| {
                            p.submit(cx, |s| s.toggle(target.tool, target.fingerprint.as_deref()))
                        })),
                ));
            }
            Mode::Recover(op) => {
                body = body.child(op.name.clone()).child(t(k::recoveryHint));
                if let Some(path) = &op.backup_path {
                    body = body
                        .child(t(k::backupLocation))
                        .child(meta(path.clone(), cx));
                }
                let id = op.operation_id.clone();
                actions = actions.child(tagged(
                    "rules-recover-confirm",
                    Button::new("confirm", t(k::recover))
                        .primary()
                        .disabled(busy || s.reload_required)
                        .on_click(cx.listener(move |p, _, _, cx| p.submit(cx, |s| s.recover(&id)))),
                ));
            }
            Mode::Import => {
                body = body.child(t(k::importHint));
                let count = if let Some(result) = &s.import_result {
                    actions = row().justify_end().child(
                        Button::new("close-results", t(common::close))
                            .on_click(|_, w, cx| ui::close_dialog(KEY, w, cx)),
                    );
                    body = body.child(tagged(
                        "rules-results",
                        div().semibold().child(t(common::import)),
                    ));
                    result.entries.len()
                } else if let Some(preview) = &s.preview {
                    let label =
                        t_with(k::importSelected, &[("count", &s.chosen.len().to_string())]);
                    actions = actions.child(tagged(
                        "rules-import-selected",
                        Button::new("import-selected", label)
                            .primary()
                            .disabled(busy || s.chosen.is_empty())
                            .on_click(cx.listener(|p, _, _, cx| p.submit(cx, State::import))),
                    ));
                    preview.entries.len()
                } else {
                    0
                };
                if count == 0 {
                    if s.error.is_none() {
                        body = body.child(meta(
                            t(if busy {
                                common::loading
                            } else {
                                k::noImportSources
                            }),
                            cx,
                        ));
                    }
                } else {
                    let heights = self.rows.sizes(count);
                    body = body.child(
                        div().h(size::SIDEBAR_W).flex_shrink_0().child(
                            ui::virtual_list(
                                cx.entity(),
                                "rule-preview-rows",
                                heights,
                                |p, range, _, cx| range.map(|i| p.import_row(i, cx)).collect(),
                            )
                            .size_full(),
                        ),
                    );
                }
            }
            Mode::Switch(next) => {
                body = body.child(t(k::unsavedHint));
                let name = next.clone();
                let save =
                    Button::new("save-switch", t(k::saveAndSwitch))
                        .primary()
                        .disabled(busy || !s.editable() || s.reload_required)
                        .on_click(cx.listener(move |p, _, _, cx| {
                            p.submit(cx, |s| s.save(Some(name.clone())))
                        }));
                let name = next.clone();
                let discard = Button::new("discard", t(k::discard))
                    .disabled(busy)
                    .on_click(cx.listener(move |p, _, w, cx| {
                        p.model.update(cx, |m, cx| {
                            m.run(cx, |s| {
                                if let Some(d) = &s.detail {
                                    s.drafts.discard(&d.name);
                                }
                                s.select(&name)
                            })
                        });
                        ui::close_dialog(KEY, w, cx);
                    }));
                actions = actions
                    .child(tagged("rules-discard", discard))
                    .child(tagged("rules-save-switch", save));
            }
        }
        if let Some(code) = &s.error {
            body = body.child(tagged(
                "rules-confirm-error",
                div()
                    .id("review-error")
                    .role(Role::Alert)
                    .text_color(theme::tokens(cx).danger)
                    .child(message(code)),
            ));
        }
        body.track_focus(&self.focus).child(actions)
    }
}

impl Review {
    fn import_row(&self, i: usize, cx: &Context<Self>) -> Div {
        use RuleImportStatus::*;
        let s = &self.model.read(cx).state;
        let (name, status, tools, error) =
            if let Some(e) = s.import_result.as_ref().and_then(|r| r.entries.get(i)) {
                (&e.name, e.status, String::new(), &e.error_code)
            } else if let Some(e) = s.preview.as_ref().and_then(|r| r.entries.get(i)) {
                let tools = e
                    .source_fingerprints
                    .iter()
                    .map(|f| links::tool_label(f.tool).to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                (&e.name, e.status, tools, &e.error_code)
            } else {
                return div();
            };
        let label = t(match status {
            New => k::importStates::new,
            Same => k::importStates::same,
            Conflict => k::importStates::conflict,
            Unsupported => k::importStates::unsupported,
            Failed => k::importStates::failed,
            Imported => k::importStates::imported,
        });
        let mut line = row().h(self.rows.height()).overflow_hidden();
        if s.import_result.is_none() {
            let handle = cx.entity();
            line = line.child(
                ui::Checkbox::new(("choice", i), s.chosen.contains(&i))
                    .accessible_name(name.clone())
                    .disabled(self.locked.get() || !matches!(status, New | Same))
                    .on_change(move |checked, _, cx| {
                        handle.read(cx).model.clone().update(cx, |m, cx| {
                            if checked {
                                m.state.chosen.insert(i);
                            } else {
                                m.state.chosen.remove(&i);
                            }
                            cx.notify();
                        });
                    }),
            );
        }
        let detail = format!("{tools}  {label}");
        let tip = format!(
            "{name}\n{detail}\n{}",
            error.as_deref().map(message).unwrap_or_default()
        );
        line.child(
            column()
                .flex_1()
                .gap_0()
                .child(ui::with_tooltip(
                    ("source-tip", i),
                    tip.into(),
                    div().truncate().child(name.clone()),
                ))
                .child(meta(detail, cx).truncate()),
        )
    }
}
