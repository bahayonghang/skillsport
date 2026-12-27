use super::*;
mod body;
use crate::models::marketplace::Preview;
use gpui::Focusable as _;
use skillport_core::{
    services::github_import::DuplicateResolution as Decision,
    targets::{SshAuthMethod, TargetCredentialStatus as Status, TargetKind},
};
use std::{cell::Cell, rc::Rc};
pub(super) const KEY: &str = "github-import";
pub(super) struct Wizard {
    shared: Shared,
    url: Entity<InputState>,
    custom: Entity<InputState>,
    rename: Entity<InputState>,
    password: Entity<InputState>,
    variant: usize,
    rows: ui::FixedRows,
    focus: gpui::FocusHandle,
    step: u8,
    files: bool,
    file_rows: ui::FixedRows,
    pub(super) locked: Rc<Cell<bool>>,
}

pub(super) fn open(shared: Shared, w: &mut Window, cx: &mut App) -> Entity<Wizard> {
    let locked = Rc::new(Cell::new(false));
    let intents = shared.intents.clone();
    let expanded = Rc::new(Cell::new(false));
    let view = cx.new(|cx: &mut Context<Wizard>| {
        let source = intents.read(cx).session().source().to_owned();
        let url = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder(t(k::githubRepoUrlPlaceholder))
                .default_value(source)
        });
        let custom = ui::input_state(t(k::githubCustomBranchPlaceholder), w, cx);
        let rename = ui::input_state(t(k::renameSkillIdPlaceholder), w, cx);
        let password = cx.new(|cx| InputState::new(w, cx).masked(true));
        for field in [&url, &custom] {
            cx.subscribe(field, |p, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    p.edit(cx)
                }
            })
            .detach();
        }
        cx.subscribe(&rename, |p, f, e, cx| {
            if matches!(e, InputEvent::Change) {
                let name = f.read(cx).value().to_string();
                p.shared.model.update(cx, |m, cx| {
                    if let Some(preview) = &mut m.wizard.preview {
                        preview.review.choices[m.wizard.selected].name = name;
                        cx.notify();
                    }
                })
            }
        })
        .detach();
        let workspace = expanded.clone();
        cx.observe_in(&shared.model, w, move |p, m, w, cx| {
            let state = &m.read(cx).wizard;
            let step = if state.result.is_some() {
                3
            } else if state.confirming {
                2
            } else {
                u8::from(state.preview.is_some())
            };
            let locked = state.progress.is_some();
            let lock_changed = p.locked.replace(locked) != locked;
            if p.step != step || lock_changed {
                workspace.set(step != 0);
                ui::notify_modal(w, cx);
            }
            if p.step != step {
                p.step = step;
                if step == 0 {
                    w.focus(&p.url.read(cx).focus_handle(cx), cx);
                } else {
                    w.focus(&p.focus, cx);
                }
            }
            cx.notify();
        })
        .detach();
        cx.observe_in(&intents, w, |p, i, w, cx| {
            let source = i.read(cx).session().source().to_owned();
            if p.url.read(cx).value().as_ref() != source {
                p.url.update(cx, |f, cx| f.set_value(source, w, cx));
            }
            cx.notify();
        })
        .detach();
        cx.observe(&shared.central, |_, _, cx| cx.notify()).detach();
        cx.observe(&shared.target, |_, _, cx| cx.notify()).detach();
        Wizard {
            shared,
            url,
            custom,
            rename,
            password,
            variant: 0,
            rows: ui::FixedRows::new(size::LIST_ROW),
            focus: cx.focus_handle(),
            step: 0,
            files: false,
            file_rows: ui::FixedRows::new(size::LIST_ROW),
            locked: locked.clone(),
        }
    });
    ui::Dialog::new(KEY, t(k::githubImportTitle))
        .width(size::IMPORT_DIALOG_W)
        .workspace_when(
            expanded,
            gpui::size(size::DETAIL_W, size::IMPORT_WORKSPACE_H),
        )
        .step_back()
        .dismiss_on_backdrop()
        .body(view.clone())
        .lock_while(locked)
        .on_close(move |_, cx| {
            if intents.read(cx).session().wizard_open() {
                intents.update(cx, |m, cx| m.dismiss(cx));
            }
        })
        .open(w, cx);
    w.focus(&view.read(cx).url.read(cx).focus_handle(cx), cx);
    view
}

impl Wizard {
    fn edit(&self, cx: &mut Context<Self>) {
        let source = self.url.read(cx).value().to_string();
        let branch = match self.variant {
            1 => "main".to_string(),
            2 => "dev".to_string(),
            3 => self.custom.read(cx).value().to_string(),
            _ => String::new(),
        };
        self.shared
            .intents
            .update(cx, |m, cx| m.edit(&source, &branch, cx));
        cx.notify();
    }
    fn preview(&mut self, cx: &mut Context<Self>) {
        let s = self.shared.intents.read(cx).session();
        let input = PreviewInput::new(s.source(), s.branch());
        self.shared.intents.update(cx, |m, cx| m.set_busy(true, cx));
        self.files = false;
        self.shared
            .model
            .update(cx, |m, cx| m.preview(input, None, cx));
    }
    fn missing(&self, cx: &App) -> bool {
        let a = self.shared.target.read(cx).state().active();
        a.kind == TargetKind::Ssh
            && a.auth_method == Some(SshAuthMethod::Password)
            && !matches!(a.credential_status, Some(Status::Stored | Status::Session))
            && !(a.credential_status.is_none() && a.has_stored_password == Some(true))
    }
    fn input(&self, cx: &Context<Self>) -> Div {
        let state = &self.shared.model.read(cx).wizard;
        let wizard = cx.weak_entity();
        let branches = ui::Segmented::new("github-branch", t(k::githubBranchLabel))
            .items([
                t(k::githubBranchOption::default),
                t(k::githubBranchOption::main),
                t(k::githubBranchOption::dev),
                t(k::githubBranchOption::custom),
            ])
            .selected(self.variant)
            .disabled(state.pending)
            .on_change(move |index, _, cx| {
                wizard
                    .update(cx, |p, cx| {
                        p.variant = index;
                        p.edit(cx);
                    })
                    .ok();
            });
        let mut body = column()
            .flex_shrink_0()
            .debug_selector(|| "github-input".into())
            .child(note(t(k::githubImportDesc), cx))
            .child(
                TextInput::new("repo-url", &self.url)
                    .label(t(k::githubRepoUrl))
                    .disabled(state.pending),
            )
            .child(
                row()
                    .flex_wrap()
                    .child(t(k::githubBranchLabel))
                    .child(branches),
            );
        if self.variant == 3 {
            body = body.child(
                TextInput::new("branch", &self.custom)
                    .label(t(k::githubCustomBranchLabel))
                    .disabled(state.pending),
            );
        }
        let invalid = self.url.read(cx).value().trim().is_empty()
            || (self.variant == 3 && self.custom.read(cx).value().trim().is_empty());
        body.child(note(
            t(if self.variant == 0 {
                k::githubBranchDefaultHint
            } else {
                k::githubBranchExplicitHint
            }),
            cx,
        ))
        .child(
            row().justify_end().child(tagged(
                "github-preview",
                Button::new("preview", t(k::previewImport))
                    .primary()
                    .loading(state.pending)
                    .disabled(invalid || state.pending)
                    .on_click(cx.listener(|p, _, _, cx| p.preview(cx))),
            )),
        )
    }
    fn error(&self, e: &skillport_core::ipc_error::IpcError, cx: &Context<Self>) -> Div {
        let mut body = column()
            .debug_selector(|| "github-error".into())
            .text_color(theme::tokens(cx).danger)
            .child(format_backend_error(e));
        match Recovery::from_code(&e.code) {
            Recovery::Token => {
                body = body
                    .child(note(
                        t(if e.code == "github_import.configured_token_failed" {
                            k::githubPatConfiguredFailureHint
                        } else {
                            k::githubPatSettingsHint
                        }),
                        cx,
                    ))
                    .child(
                        row().child(Button::new("token", t(keys::sidebar::settings)).on_click(
                            cx.listener(|p, _, w, cx| {
                                ui::close_dialog(KEY, w, cx);
                                let _ = p.shared.shell.update(cx, |shell, cx| {
                                    shell.open_settings("github-pat", w, cx)
                                });
                            }),
                        )),
                    );
            }
            Recovery::DefaultBranch => {
                body = body.child(
                    row().child(
                        Button::new("default-branch", t(k::githubPreviewError::useDefaultBranch))
                            .on_click(cx.listener(|p, _, _, cx| {
                                p.variant = 0;
                                p.edit(cx);
                                p.preview(cx)
                            })),
                    ),
                )
            }
            Recovery::Preview => body = body.child(note(t(k::githubImportRepreviewHint), cx)),
            _ => {}
        }
        body
    }
    fn skill(&self, index: usize, cx: &Context<Self>) -> Div {
        let state = &self.shared.model.read(cx).wizard;
        let Some(p) = &state.preview else {
            return div();
        };
        let s = &p.data().skills[index];
        let choice = &p.review.choices[index];
        let mut entry = row().h(size::LIST_ROW).overflow_hidden();
        if state.confirming {
            if !choice.selected {
                return entry.child(note(s.skill_name.clone(), cx).truncate());
            }
            return entry
                .child(div().truncate().child(s.skill_name.clone()))
                .child(div().truncate().child(if s.conflict.is_none() {
                    t(k::githubImportStatusReady)
                } else {
                    decision(choice)
                }));
        }
        let model = self.shared.model.clone();
        entry = entry.child(
            ui::Checkbox::new(("pick-skill", index), choice.selected)
                .accessible_name(s.skill_name.clone())
                .on_change(move |yes, _, cx| {
                    model.update(cx, |m, cx| {
                        if let Some(p) = &mut m.wizard.preview {
                            p.review.choices[index].selected = yes;
                            cx.notify();
                        }
                    })
                }),
        );
        let name = s
            .plugin_name()
            .map(|plugin| format!("{plugin} / {}", s.skill_name))
            .unwrap_or_else(|| s.skill_name.clone());
        let tip = SharedString::from(name.clone());
        let b = Button::new(("inspect-skill", index), name)
            .full_width()
            .on_click(cx.listener(move |p, _, w, cx| {
                p.shared.model.update(cx, |m, cx| m.select(index, cx));
                p.sync_name(w, cx);
            }));
        entry
            .debug_selector(move || format!("github-skill-{index}"))
            .child(
                ui::with_tooltip(
                    ("skill-name", index),
                    tip,
                    if state.selected == index {
                        b.primary()
                    } else {
                        b.ghost()
                    },
                )
                .flex_1()
                .min_w_0(),
            )
    }
    fn sync_name(&self, w: &mut Window, cx: &mut Context<Self>) {
        let state = &self.shared.model.read(cx).wizard;
        if let Some(choice) = state
            .preview
            .as_ref()
            .and_then(|p| p.review.choices.get(state.selected))
        {
            let name = choice.name.clone();
            self.rename.update(cx, |f, cx| f.set_value(name, w, cx));
        }
    }
    fn options(&self, p: &Preview, cx: &Context<Self>) -> Div {
        let i = self.shared.model.read(cx).wizard.selected;
        let Some(skill) = p.data().skills.get(i) else {
            return div();
        };
        let c = &p.review.choices[i];
        let mut body = column()
            .child(div().semibold().child(skill.skill_name.clone()))
            .child(note(skill.source_path.clone(), cx));
        if c.manifest.is_none() {
            body = body.child(t(k::githubImportFileManifestError));
        }
        if let Some(conflict) = &skill.conflict {
            let mut buttons = row();
            for (j, (d, label)) in [
                (Decision::Skip, k::duplicateResolution::skip),
                (Decision::Overwrite, k::duplicateResolution::overwrite),
                (Decision::Rename, k::duplicateResolution::rename),
            ]
            .into_iter()
            .enumerate()
            {
                let active = d == c.resolution;
                let b = Button::new(("resolve", j), t(label)).on_click(cx.listener(
                    move |p, _, w, cx| {
                        p.shared.model.update(cx, |m, cx| {
                            if let Some(preview) = &mut m.wizard.preview {
                                preview.review.choices[i].resolution = d.clone();
                                cx.notify();
                            }
                        });
                        p.sync_name(w, cx);
                    },
                ));
                buttons = buttons.child(if active { b.primary() } else { b.ghost() });
            }
            body = body
                .child(t_with(
                    k::conflictWithExisting,
                    &[("name", &conflict.existing_name)],
                ))
                .child(buttons);
            if c.resolution == Decision::Rename {
                body = body.child(
                    TextInput::new("rename", &self.rename).label(t(k::renameSkillIdPlaceholder)),
                );
            }
        }
        body
    }
}
fn decision(choice: &crate::views::marketplace::Choice) -> SharedString {
    match choice.resolution {
        Decision::Overwrite => t(k::duplicateResolution::overwrite),
        Decision::Skip => t(k::duplicateResolution::skip),
        Decision::Rename => t_with(
            k::githubImportStatusWillRename,
            &[("id", choice.name.trim())],
        ),
    }
}
