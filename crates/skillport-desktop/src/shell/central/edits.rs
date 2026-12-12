use super::*;
use gpui::{Focusable as _, WeakEntity};

#[derive(Clone)]
pub(super) enum Prompt {
    Save(String),
    Group,
    RenameView(String),
    RenameGroup(String),
}

struct NameForm {
    input: Entity<InputState>,
    page: WeakEntity<CentralPage>,
    target: String,
    prompt: Prompt,
    invalid: bool,
    _enter: Subscription,
}

impl NameForm {
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.input.read(cx).value().trim().to_owned();
        if name.is_empty() {
            self.invalid = true;
            cx.notify();
            return;
        }
        let edit = match &self.prompt {
            Prompt::Save(query) => Edit::Save(name, query.clone()),
            Prompt::Group => Edit::CreateGroup(name),
            Prompt::RenameView(id) => Edit::RenameView(id.clone(), name),
            Prompt::RenameGroup(id) => Edit::RenameGroup(id.clone(), name),
        };
        let applied = self
            .page
            .update(cx, |page, cx| page.submit(edit, &self.target, cx))
            .unwrap_or(false);
        if applied {
            ui::close_dialog("central-edit", window, cx);
        }
    }
}

impl Render for NameForm {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let label = match self.prompt {
            Prompt::Group | Prompt::RenameGroup(_) => t(v::tagGroupsNamePlaceholder),
            _ => t(v::savedViewsNamePlaceholder),
        };
        div().debug_selector(|| "central-name".into()).child(
            ui::TextInput::new("name", &self.input)
                .label(label.clone())
                .error(self.invalid.then_some(label)),
        )
    }
}

impl CentralPage {
    pub(super) fn can_save(&self, cx: &App) -> bool {
        !self.central.read(cx).editing()
            && self
                .library
                .as_ref()
                .is_some_and(|lib| lib.can_save(&self.view.encode()))
    }

    fn submit(&mut self, edit: Edit, target: &str, cx: &mut Context<Self>) -> bool {
        if !self
            .library
            .as_ref()
            .is_some_and(|lib| lib.target == target)
            || self.central.read(cx).editing()
            || !self.feedback.begin()
        {
            return false;
        }
        self.central
            .update(cx, |model, cx| model.edit(edit, target.into(), cx));
        true
    }

    pub(super) fn prompt(
        &self,
        prompt: Prompt,
        initial: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(lib) = &self.library else { return };
        let title = t(match &prompt {
            Prompt::Save(_) => v::savedViewsSaveCurrent,
            Prompt::Group => v::tagGroupsCreate,
            Prompt::RenameView(_) => v::savedViewsRename,
            Prompt::RenameGroup(_) => v::tagGroupsRename,
        });
        let input = ui::input_state(title.clone(), window, cx);
        let page = cx.entity().downgrade();
        let form = cx.new(|cx: &mut Context<NameForm>| {
            let enter =
                cx.subscribe_in(&input, window, |form, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        form.submit(window, cx);
                    }
                });
            NameForm {
                input: input.clone(),
                page,
                target: lib.target.clone(),
                prompt,
                invalid: false,
                _enter: enter,
            }
        });
        let handle = form.downgrade();
        Dialog::new("central-edit", title)
            .body(form)
            .action(DialogAction::cancel())
            .action(
                DialogAction::new("save", t(keys::common::save), move |window, cx| {
                    handle.update(cx, |form, cx| form.submit(window, cx)).ok();
                })
                .primary()
                .keep_open(),
            )
            .open(window, cx);
        window.focus(&input.read(cx).focus_handle(cx), cx);
        input.update(cx, |input, cx| {
            input.set_value(initial, window, cx);
            input.select_all(window, cx);
        });
    }

    pub(super) fn edit_item(
        &self,
        id: impl Into<gpui::ElementId>,
        label: SharedString,
        edit: Edit,
        cx: &Context<Self>,
    ) -> MenuItem {
        let target = self.current_target.clone();
        let page = cx.entity().downgrade();
        MenuItem::new(id, label, move |_, cx| {
            page.update(cx, |page, cx| page.submit(edit.clone(), &target, cx))
                .ok();
        })
        .disabled(self.central.read(cx).editing())
    }

    pub(super) fn manage(
        &self,
        lib: &Library,
        index: usize,
        group: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let mut items = vec![];
        let (id, name, ids, rename, remove, prompt, delete, confirm) = if group {
            let value = &lib.groups[index];
            (
                &value.id,
                &value.name,
                lib.groups.iter().map(|g| g.id.clone()).collect::<Vec<_>>(),
                v::tagGroupsRename,
                v::tagGroupsDelete,
                Prompt::RenameGroup(value.id.clone()),
                Edit::DeleteGroup(value.id.clone()),
                v::tagGroupsDeleteConfirm,
            )
        } else {
            let value = &lib.views[index];
            items.push(self.edit_item(
                "pin",
                t(if value.pinned {
                    v::savedViewsUnpin
                } else {
                    v::savedViewsPin
                }),
                Edit::PinView(value.id.clone(), !value.pinned),
                cx,
            ));
            (
                &value.id,
                &value.name,
                lib.views.iter().map(|g| g.id.clone()).collect(),
                v::savedViewsRename,
                v::savedViewsDelete,
                Prompt::RenameView(value.id.clone()),
                Edit::DeleteView(value.id.clone()),
                v::savedViewsDeleteConfirm,
            )
        };
        let initial = SharedString::from(name.clone());
        let page = cx.entity().downgrade();
        items.push(MenuItem::new("rename", t(rename), move |window, cx| {
            page.update(cx, |page, cx| {
                page.prompt(prompt.clone(), initial.clone(), window, cx)
            })
            .ok();
        }));
        for (offset, label) in [(-1, v::savedViewsMoveUp), (1, v::savedViewsMoveDown)] {
            let Some(to) = index
                .checked_add_signed(offset)
                .filter(|to| *to < ids.len())
            else {
                continue;
            };
            if !group && lib.views[index].pinned != lib.views[to].pinned {
                continue;
            }
            let mut order = ids.clone();
            order.swap(index, to);
            let edit = if group {
                Edit::OrderGroups(order)
            } else {
                Edit::OrderViews(order)
            };
            items.push(self.edit_item(("move", to), t(label), edit, cx));
        }
        let page = cx.entity().downgrade();
        let target = lib.target.clone();
        let text = t_with(confirm, &[("name", name)]);
        items.push(
            MenuItem::new("remove", t(remove), move |window, cx| {
                let page = page.clone();
                let target = target.clone();
                let edit = delete.clone();
                Dialog::new("central-delete", t(remove))
                    .alert(true)
                    .text(text.clone())
                    .action(DialogAction::cancel())
                    .action(
                        DialogAction::new(
                            "delete",
                            t(keys::common::confirmDelete),
                            move |_, cx| {
                                page.update(cx, |page, cx| page.submit(edit.clone(), &target, cx))
                                    .ok();
                            },
                        )
                        .destructive(),
                    )
                    .open(window, cx);
            })
            .danger(true),
        );
        more(id, name, items)
    }
}

pub(super) fn more(id: &str, name: &str, items: Vec<MenuItem>) -> AnyElement {
    let label = t_with(keys::skillCard::moreActionsLabel, &[("name", name)]);
    Menu::new(
        SharedString::from(format!("actions-{id}")),
        IconButton::new(
            SharedString::from(format!("trigger-{id}")),
            IconName::Ellipsis,
            label.clone(),
        ),
        items,
    )
    .label(label)
    .into_any_element()
}
