use super::*;
use gpui::Focusable as _;
use ui::{Checkbox, Dialog, TextInput};

const KEY: &str = "project-edit";
#[derive(Clone, Copy)]
enum Mode {
    Rename,
    Remove,
    Uninstall,
}

struct Edit {
    model: Entity<ProjectsModel>,
    project: ProjectDto,
    mode: Mode,
    input: Entity<InputState>,
    uninstall: bool,
    skill: Option<ProjectSkillDto>,
}
impl Edit {
    fn submit(&self, w: &mut Window, cx: &mut Context<Self>) {
        let id = &self.project.id;
        let name = self.input.read(cx).value();
        self.model.update(cx, |m, cx| match self.mode {
            Mode::Rename => m.rename(id, &name, cx),
            Mode::Remove => m.remove(id, self.uninstall, cx),
            Mode::Uninstall => {
                if let Some(s) = &self.skill {
                    m.uninstall(id, &s.skill_id, &s.agent_id, cx)
                }
            }
        });
        ui::close_dialog(KEY, w, cx);
    }
}
impl Render for Edit {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut col = div().flex().flex_col().gap(spacing::MD);
        let mut disabled = self.model.read(cx).busy();
        let label = match self.mode {
            Mode::Rename => {
                let text = self.input.read(cx).value();
                disabled |= text.trim().is_empty() || text.trim() == self.project.name;
                col = col.child(
                    div()
                        .debug_selector(|| "project-new-name".into())
                        .child(TextInput::new("name", &self.input).label(t(k::renamePlaceholder))),
                );
                t(k::renameSave)
            }
            Mode::Uninstall => {
                if let Some(skill) = &self.skill {
                    col = col
                        .child(t_with(k::uninstallWarning, &[("skill", &skill.name)]))
                        .child(
                            div()
                                .text_role(TextRole::Code)
                                .child(native(&skill.installed_path)),
                        );
                }
                t(keys::common::uninstall)
            }
            Mode::Remove => {
                disabled |= self.model.read(cx).is_scanning(&self.project.id);
                let count = self.project.skill_count.to_string();
                let view = cx.entity();
                col = col
                    .child(t(k::removeDescription))
                    .child(
                        Checkbox::new("uninstall", self.uninstall)
                            .label(t_with(k::removeAlsoUninstall, &[("count", &count)]))
                            .on_change(move |yes, _, cx| {
                                view.update(cx, |form, cx| {
                                    form.uninstall = yes;
                                    cx.notify();
                                })
                            }),
                    )
                    .child(
                        div()
                            .text_role(TextRole::Meta)
                            .text_color(theme::tokens(cx).muted)
                            .child(t(k::removeAlsoUninstallHint)),
                    );
                t(k::removeConfirm)
            }
        };
        let confirm = Button::new("confirm", label)
            .disabled(disabled)
            .on_click(cx.listener(|form, _, w, cx| form.submit(w, cx)));
        let confirm = match self.mode {
            Mode::Rename => confirm.primary(),
            Mode::Remove | Mode::Uninstall => confirm.destructive(),
        };
        col.child(
            row()
                .justify_end()
                .child(
                    Button::new("cancel", t(keys::common::cancel))
                        .on_click(|_, w, cx| ui::close_dialog(KEY, w, cx)),
                )
                .child(
                    div()
                        .debug_selector(|| "project-confirm".into())
                        .child(confirm),
                ),
        )
    }
}

impl Page {
    pub(super) fn add_button(&self, cx: &Context<Self>) -> impl IntoElement {
        let model = self.deps.model.clone();
        let epoch = model.read(cx).epoch;
        let empty = model.read(cx).projects().is_empty();
        let label = t(if empty {
            k::addFirstProject
        } else {
            k::addProject
        });
        div().debug_selector(|| "projects-add".into()).child(
            Button::new("add-project", label)
                .icon(IconName::Plus)
                .primary()
                .disabled(model.read(cx).busy())
                .on_click(cx.listener(move |_, _, w, cx| {
                    let pick = cx.prompt_for_paths(gpui::PathPromptOptions {
                        files: false,
                        directories: true,
                        multiple: false,
                        prompt: Some(t(k::addProject)),
                    });
                    cx.spawn_in(w, async move |this, cx| {
                        let result = pick.await;
                        this.update_in(cx, |page, w, cx| {
                            let model = &page.deps.model;
                            if model.read(cx).epoch != epoch {
                                return;
                            }
                            match result {
                                Ok(Ok(Some(mut paths))) if paths.len() == 1 => {
                                    model.update(cx, |m, cx| m.add(paths.remove(0), cx))
                                }
                                Ok(Ok(_)) => {}
                                _ => Toast::error(t(keys::shell::operationFailed)).push(w, cx),
                            }
                        })
                        .ok();
                    })
                    .detach();
                })),
        )
    }

    pub(super) fn management(&self, p: &ProjectDto, cx: &Context<Self>) -> impl IntoElement {
        let model = self.deps.model.read(cx);
        let button = |mode: Mode, selector: &'static str, label| {
            let project = p.clone();
            let disabled = model.busy() || matches!(mode, Mode::Remove) && model.is_scanning(&p.id);
            div().debug_selector(move || selector.into()).child(
                Button::new(selector, label)
                    .ghost()
                    .disabled(disabled)
                    .on_click(cx.listener(move |page, _, w, cx| {
                        page.edit(project.clone(), mode, None, w, cx)
                    })),
            )
        };
        row()
            .child(button(Mode::Rename, "project-rename", t(k::rename)))
            .child(button(Mode::Remove, "project-remove", t(k::remove)))
    }

    pub(super) fn uninstall(&self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = &self.id else {
            return;
        };
        let m = self.deps.model.read(cx);
        if m.busy() || m.is_scanning(id) {
            return;
        }
        let Some(p) = m.projects().iter().find(|p| p.id == id.as_ref()) else {
            return;
        };
        if let Some(s) = m
            .skills(id)
            .and_then(|rows| rows.iter().find(|s| card_key(s) == key))
        {
            self.edit(p.clone(), Mode::Uninstall, Some(s.clone()), w, cx);
        }
    }
    fn edit(
        &self,
        project: ProjectDto,
        mode: Mode,
        skill: Option<ProjectSkillDto>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let model = self.deps.model.clone();
        let epoch = model.read(cx).epoch;
        let title = match mode {
            Mode::Uninstall => t_with(
                k::uninstallFromAgent,
                &[(
                    "agent",
                    &self
                        .current()
                        .map(label)
                        .unwrap_or_else(|| t(k::otherPlatforms)),
                )],
            ),
            Mode::Rename => t(k::renameTitle),
            Mode::Remove => t_with(k::removeTitle, &[("name", &project.name)]),
        };
        let input = ui::input_state(t(k::renamePlaceholder), w, cx);
        input.update(cx, |field, cx| field.set_value(project.name.clone(), w, cx));
        let form = cx.new(|cx| {
            cx.subscribe(&input, |_: &mut Edit, _, _: &InputEvent, cx| cx.notify())
                .detach();
            cx.observe_in(&model, w, move |_, m, w, cx| {
                if m.read(cx).epoch != epoch {
                    ui::close_dialog(KEY, w, cx);
                }
                cx.notify();
            })
            .detach();
            Edit {
                model,
                project,
                mode,
                input: input.clone(),
                uninstall: false,
                skill,
            }
        });
        Dialog::new(KEY, title)
            .alert(!matches!(mode, Mode::Rename))
            .body(form)
            .open(w, cx);
        if matches!(mode, Mode::Rename) {
            w.focus(&input.read(cx).focus_handle(cx), cx);
        }
    }
}
