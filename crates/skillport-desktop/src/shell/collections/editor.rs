use super::*;
use crate::i18n::keys::collectionEditor as editor;
use crate::models::collections::Change;
use crate::ui::{Dialog, InputEvent, InputState, TextInput};
use gpui::{App, SharedString};
use skillport_core::db::Collection;
use std::{cell::Cell, rc::Rc};

const KEY: &str = "collection-editor";

pub(super) enum Form {
    Edit(Option<Collection>),
    Delete(Collection),
    Remove(String, String, String),
}

struct Editor {
    model: Entity<CollectionsModel>,
    binding: (String, u64),
    form: Form,
    name: Entity<InputState>,
    desc: Entity<InputState>,
    locked: Rc<Cell<bool>>,
    invalid: bool,
    failed: bool,
}

impl Form {
    pub fn open(self, model: Entity<CollectionsModel>, window: &mut Window, cx: &mut App) {
        let m = model.read(cx);
        if !m.live(cx) || m.busy {
            return;
        }
        let binding = m.binding();
        let target = m.target.clone();
        let title = t(match &self {
            Self::Edit(None) => editor::createTitle,
            Self::Edit(Some(_)) => editor::editTitle,
            Self::Delete(_) => keys::collection::deleteLabel,
            Self::Remove(..) => keys::common::confirm,
        });
        let edit = matches!(self, Self::Edit(_));
        let name = ui::input_state(t(editor::namePlaceholder), window, cx);
        let desc = ui::input_state(t(editor::descPlaceholder), window, cx);
        if let Self::Edit(Some(row)) = &self {
            name.update(cx, |input, cx| {
                input.set_value(row.name.clone(), window, cx)
            });
            desc.update(cx, |input, cx| {
                input.set_value(row.description.clone().unwrap_or_default(), window, cx)
            });
        }
        let locked = Rc::new(Cell::new(false));
        let body = cx.new(|cx: &mut Context<Editor>| {
            cx.observe_in(&target, window, |this, t, w, cx| {
                if this.binding.0 != t.read(cx).state().active().id {
                    this.locked.set(false);
                    ui::close_dialog(KEY, w, cx);
                }
            })
            .detach();
            for field in [&name, &desc] {
                cx.subscribe_in(
                    field,
                    window,
                    |this, _, event: &InputEvent, w, cx| match event {
                        InputEvent::Change => {
                            this.invalid = false;
                            cx.notify();
                        }
                        InputEvent::PressEnter { .. } => this.submit(w, cx),
                        _ => {}
                    },
                )
                .detach();
            }
            Editor {
                model,
                binding,
                form: self,
                name: name.clone(),
                desc,
                locked: locked.clone(),
                failed: false,
                invalid: false,
            }
        });
        Dialog::new(KEY, title)
            .alert(!edit)
            .body(body)
            .lock_while(locked)
            .open(window, cx);
        if edit {
            window.focus(&name.read(cx).focus_handle(cx), cx);
        }
    }
}

impl Editor {
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.locked.get() {
            return;
        }
        let change = match &self.form {
            Form::Edit(row) => {
                let name = self.name.read(cx).value();
                if name.trim().is_empty() {
                    self.invalid = true;
                    window.focus(&self.name.read(cx).focus_handle(cx), cx);
                    cx.notify();
                    return;
                }
                Change::Save(
                    row.as_ref().map(|r| r.id.clone()),
                    name.to_string(),
                    self.desc.read(cx).value().to_string(),
                )
            }
            Form::Delete(row) => Change::Delete(row.id.clone()),
            Form::Remove(id, skill, _) => Change::Remove(id.clone(), skill.clone()),
        };
        self.failed = false;
        let task = self
            .model
            .update(cx, |m, cx| m.submit(change, &self.binding, cx));
        self.locked.set(true);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let ok = match task {
                Some(task) => task.await.is_ok(),
                None => false,
            };
            let _ = this.update_in(cx, |this, w, cx| {
                this.locked.set(false);
                if ok {
                    ui::close_dialog(KEY, w, cx);
                } else {
                    this.failed = true;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.locked.get();
        let mut body = div().flex().flex_col().gap(spacing::MD);
        let mut submit = match &self.form {
            Form::Edit(row) => {
                body = body
                    .child(
                        div().debug_selector(|| "collection-name".into()).child(
                            TextInput::new("name", &self.name)
                                .label(t(editor::nameLabel))
                                .disabled(busy),
                        ),
                    )
                    .child(
                        TextInput::new("description", &self.desc)
                            .label(t(editor::descLabel))
                            .disabled(busy),
                    );
                Button::new(
                    "save",
                    t(if row.is_some() {
                        editor::save
                    } else {
                        editor::create
                    }),
                )
                .primary()
            }
            Form::Delete(row) => {
                body = body.child(t_with(
                    keys::collection::deleteConfirm,
                    &[("name", &row.name)],
                ));
                Button::new("delete", t(keys::collection::delete)).destructive()
            }
            Form::Remove(_, _, name) => {
                body = body.child(t_with(
                    keys::collection::removeSkillLabel,
                    &[("name", name)],
                ));
                Button::new("remove", t(keys::common::confirm)).destructive()
            }
        };
        if self.invalid || self.failed {
            let msg: SharedString = t(if self.invalid {
                editor::nameRequired
            } else {
                keys::shell::operationFailed
            });
            body = body.child(
                div()
                    .debug_selector(|| "collection-name-required".into())
                    .text_color(theme::tokens(cx).danger)
                    .child(msg),
            );
        }
        submit = submit
            .loading(busy)
            .on_click(cx.listener(|this, _, w, cx| this.submit(w, cx)));
        body.child(
            div()
                .flex()
                .justify_end()
                .gap(spacing::SM)
                .child(
                    Button::new("cancel", t(editor::cancel))
                        .disabled(busy)
                        .on_click(|_, w, cx| ui::close_dialog(KEY, w, cx)),
                )
                .child(
                    div()
                        .debug_selector(|| "collection-submit".into())
                        .child(submit),
                ),
        )
    }
}
