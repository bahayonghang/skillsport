//! File-backed Central workflows. Native pickers return asynchronously.
use super::*;
use crate::models::central::transfer::Visit;
use c::storeLocation as loc;
use skillport_core::services::central_store_location::CentralStoreLocationPreview;
use skillport_core::{ipc_error::IpcResult, operations::local_archive_import as zip};
use zip::LocalArchiveImportResolution as Choice;

const ID: &str = "central-transfer";
mod bundle;

pub(in crate::shell::central) enum Flow {
    Bundle(Box<bundle::Bundle>),
    Location(Option<(CentralStoreLocationPreview, bool)>),
    Zip(Option<(String, zip::LocalArchivePreview)>),
    Done(SharedString),
}

struct Panel {
    platforms: Entity<PlatformModel>,
    close: FocusHandle,
    central: Entity<CentralModel>,
    target: Entity<TargetModel>,
    visit: Visit,
    flow: Flow,
    choice: Choice,
    input: Entity<InputState>,
    locked: Rc<Cell<bool>>,
    error: Option<SharedString>,
    scroll: ui::VirtualListScrollHandle,
}

impl CentralPage {
    pub(in crate::shell::central) fn transfer(
        &self,
        flow: Flow,
        title: i18n::Key,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(lib) = &self.library else {
            return;
        };
        let model = self.central.read(cx);
        let visit = model.visit(&lib.target);
        let state = self.target.read(cx).state();
        if state.switching().is_some()
            || state.active().id != lib.target
            || !model.current(&visit)
            || model.mutating()
        {
            return;
        }
        let locked = Rc::new(Cell::new(false));
        let hint = if matches!(flow, Flow::Bundle(_)) {
            c::bundle::import::search
        } else if matches!(flow, Flow::Location(_)) {
            loc::newPathPlaceholder
        } else {
            c::localArchiveWizard::renamePlaceholder
        };
        let input = ui::input_state(t(hint), w, cx);
        let close = cx.focus_handle().tab_stop(true);
        let entity = cx.new(|cx: &mut Context<Panel>| {
            cx.observe_in(&self.target, w, |p, _, w, cx| p.check(w, cx))
                .detach();
            cx.observe_in(&self.central, w, |p, _, w, cx| p.check(w, cx))
                .detach();
            cx.subscribe(&input, |p, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) && matches!(p.flow, Flow::Location(_)) {
                    p.flow = Flow::Location(None);
                    p.error = None;
                }
                cx.notify()
            })
            .detach();
            Panel {
                platforms: self.platforms.clone(),
                central: self.central.clone(),
                target: self.target.clone(),
                visit,
                flow,
                input,
                choice: Choice::Skip,
                close: close.clone(),
                locked: locked.clone(),
                error: None,
                scroll: ui::VirtualListScrollHandle::new(),
            }
        });
        if matches!(entity.read(cx).flow, Flow::Bundle(_)) {
            entity.update(cx, |p, cx| p.summary(w, cx));
        }
        Dialog::new(ID, t(title))
            .width(crate::theme::tokens::palette::PALETTE_W)
            .lock_while(locked)
            .body(entity)
            .open(w, cx);
        close.focus(w, cx);
    }
}

fn tagged(id: &'static str, button: impl IntoElement) -> Div {
    div().debug_selector(move || id.into()).child(button)
}

impl Panel {
    fn current(&self, cx: &App) -> bool {
        let target = self.target.read(cx).state();
        target.active().id == self.visit.target
            && target.switching().is_none()
            && self.central.read(cx).current(&self.visit)
    }

    fn check(&self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.central.read(cx).current(&self.visit)
            || self.target.read(cx).state().active().id != self.visit.target
        {
            self.locked.set(false);
            ui::close_dialog(ID, w, cx);
        } else {
            cx.notify();
        }
    }

    fn wait<T: 'static>(
        &mut self,
        task: Task<IpcResult<T>>,
        w: &mut Window,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.locked.set(true);
        self.error = None;
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |p, w, cx| {
                p.locked.set(false);
                if !p.central.read(cx).current(&p.visit) {
                    return;
                }
                match result {
                    Ok(value) => {
                        done(p, value, w, cx);
                        p.close.focus(w, cx);
                    }
                    Err(e) => {
                        let msg = i18n::format_backend_error(&e);
                        Toast::error(msg.clone()).push(w, cx);
                        p.error = Some(msg);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn pick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.locked.get() || !self.current(cx) {
            return;
        }
        let directory = matches!(self.flow, Flow::Location(_));
        let pick = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: !directory,
            directories: directory,
            multiple: false,
            prompt: Some(t(if matches!(self.flow, Flow::Bundle(_)) {
                c::bundle::import::browse
            } else if directory {
                loc::browseAria
            } else {
                c::localArchiveWizard::chooseFile
            })),
        });
        self.locked.set(true);
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let result = pick.await;
            this.update_in(cx, |p, w, cx| {
                p.locked.set(false);
                cx.notify();
                if !p.current(cx) {
                    return;
                }
                let path = match result {
                    Ok(Ok(None)) => return,
                    Ok(Ok(Some(paths))) => paths
                        .into_iter()
                        .next()
                        .and_then(|s| s.into_os_string().into_string().ok()),
                    _ => None,
                };
                if let Some(path) = path {
                    p.chosen(path, w, cx);
                } else {
                    p.error = Some(t(keys::shell::operationFailed));
                }
            })
            .ok();
        })
        .detach();
    }

    fn chosen(&mut self, path: String, w: &mut Window, cx: &mut Context<Self>) {
        if let Flow::Bundle(b) = &mut self.flow {
            **b = bundle::Bundle::Pick;
            self.input.update(cx, |i, cx| i.set_value("", w, cx));
            self.scroll = ui::VirtualListScrollHandle::new();
            self.job(crate::models::central::transfer::Job::Read(path), w, cx);
            return;
        }
        if matches!(self.flow, Flow::Location(_)) {
            self.flow = Flow::Location(None);
            self.input.update(cx, |i, cx| i.set_value(path, w, cx));
            return;
        }
        self.scroll = ui::VirtualListScrollHandle::new();
        self.flow = Flow::Zip(None);
        self.input.update(cx, |i, cx| i.set_value("", w, cx));
        let work = self
            .central
            .update(cx, |m, cx| m.preview_zip(&self.visit, path.clone(), cx));
        self.wait(work, w, cx, move |p, preview, _, _| {
            p.choice = if preview.skills[0].conflict.is_some() {
                Choice::Skip
            } else {
                Choice::Overwrite
            };
            p.flow = Flow::Zip(Some((path, preview)));
        });
    }

    fn import_zip(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.locked.get() || !self.current(cx) {
            return;
        }
        let Flow::Zip(Some((path, preview))) = &self.flow else {
            return;
        };
        let rename =
            (self.choice == Choice::Rename).then(|| self.input.read(cx).value().trim().to_owned());
        let work = self.central.update(cx, |m, cx| {
            m.import_zip(
                &self.visit,
                path.clone(),
                preview.clone(),
                self.choice.clone(),
                rename,
                cx,
            )
        });
        self.wait(work, w, cx, |p, result, _, cx| {
            if result.resolution != Choice::Skip {
                p.platforms.update(cx, |m, cx| m.reload(cx));
            }
            let label = if result.resolution == Choice::Skip {
                c::localArchiveWizard::resolutionSkip
            } else {
                c::localArchiveWizard::importSuccess
            };
            p.flow = Flow::Done(format!("{}  {}", t(label), result.imported_skill_id).into());
        });
    }

    fn zip(&self, preview: Option<&zip::LocalArchivePreview>, cx: &Context<Self>) -> Div {
        use c::localArchiveWizard as k;
        let busy = self.locked.get();
        let mut body = stack().child(
            line()
                .child(tagged(
                    "zip-choose",
                    Button::new("choose", t(k::chooseFile))
                        .disabled(busy)
                        .on_click(cx.listener(|p, _, w, cx| p.pick(w, cx))),
                ))
                .child(note(t(k::chooseFileHint), cx)),
        );
        let Some(preview) = preview else {
            return body;
        };
        let skill = &preview.skills[0];
        let n = skill.files.len();
        let rows = ui::FixedRows::new(size::NAV_ROW).sizes(n);
        body = body
            .child(preview.archive_display_name.clone())
            .child(
                div()
                    .text_role(TextRole::Title)
                    .child(skill.skill_name.clone()),
            )
            .children(skill.description.clone().map(|d| note(d, cx)))
            .child(format!(
                "{}  {n}    {}  {} B",
                t(k::fileCount),
                t(k::totalBytes),
                preview.total_expanded_bytes
            ))
            .child(
                div().h(size::NAV_ROW * n.min(6) as f32).child(
                    ui::virtual_list(cx.entity(), "archive-tree", rows, |p, range, _, cx| {
                        let Flow::Zip(Some((_, preview))) = &p.flow else {
                            return Vec::new();
                        };
                        range
                            .map(|i| {
                                let f = &preview.skills[0].files[i];
                                line()
                                    .h(size::NAV_ROW)
                                    .child(
                                        ui::with_tooltip(
                                            ("zip-file", i),
                                            f.path.clone().into(),
                                            note(f.path.clone(), cx)
                                                .truncate()
                                                .text_ellipsis_middle(),
                                        )
                                        .flex_1()
                                        .min_w_0(),
                                    )
                                    .child(note(format!("{} B", f.byte_len), cx))
                            })
                            .collect()
                    })
                    .track_scroll(&self.scroll)
                    .size_full(),
                ),
            );
        if let Some(conflict) = &skill.conflict {
            body = body.child(t_with(
                k::conflictDesc,
                &[("existingId", &conflict.existing_skill_id)],
            ));
            let mut choices = line().flex_wrap();
            for (index, (choice, key)) in [
                (Choice::Skip, k::resolutionSkip),
                (Choice::Rename, k::resolutionRename),
                (Choice::Overwrite, k::resolutionOverwrite),
            ]
            .into_iter()
            .enumerate()
            {
                let mut button = Button::new(("resolve", index), t(key)).disabled(busy);
                if self.choice == choice {
                    button = button.icon(IconName::Check);
                }
                choices = choices.child(button.on_click(cx.listener(move |p, _, _, cx| {
                    p.choice = choice.clone();
                    cx.notify();
                })));
            }
            body = body.child(choices);
            if self.choice == Choice::Rename {
                body = body.child(
                    TextInput::new("rename", &self.input)
                        .label(t(k::resolutionRename))
                        .disabled(busy),
                );
            }
        }
        let label = if self.choice == Choice::Skip {
            k::resolutionSkip
        } else {
            k::import
        };
        body.child(tagged(
            "zip-confirm",
            Button::new("confirm", t(label))
                .primary()
                .disabled(
                    busy || self.choice == Choice::Rename
                        && self.input.read(cx).value().trim().is_empty(),
                )
                .on_click(cx.listener(|p, _, w, cx| p.import_zip(w, cx))),
        ))
    }
}

impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.flow {
            Flow::Bundle(state) => self.bundle(state, cx),
            Flow::Location(data) => self.location(data.as_ref(), cx),
            Flow::Zip(data) => self.zip(data.as_ref().map(|(_, p)| p), cx),
            Flow::Done(label) => stack().child(label.clone()),
        };
        stack()
            .child(
                div()
                    .id("transfer-body")
                    .overflow_y_scroll()
                    .max_h(w.viewport_size().height - size::PAGE_HEADER * 3.)
                    .child(body),
            )
            .children(
                self.error
                    .clone()
                    .map(|e| div().text_color(theme::tokens(cx).danger).child(e)),
            )
            .child(
                Button::new("dismiss-transfer", t(keys::common::close))
                    .track_focus(&self.close)
                    .disabled(self.locked.get())
                    .on_click(|_, w, cx| ui::close_dialog(ID, w, cx)),
            )
    }
}

impl Panel {
    fn location(
        &self,
        data: Option<&(CentralStoreLocationPreview, bool)>,
        cx: &Context<Self>,
    ) -> Div {
        let busy = self.locked.get();
        let mut body = stack().child(note(t(loc::description), cx)).child(
            line()
                .child(
                    div().flex_1().min_w_0().child(
                        TextInput::new("new-path", &self.input)
                            .label(t(loc::newPath))
                            .disabled(busy),
                    ),
                )
                .child(tagged(
                    "location-pick",
                    Button::new("browse", t(loc::browse))
                        .disabled(busy)
                        .on_click(cx.listener(|p, _, w, cx| p.pick(w, cx))),
                ))
                .child(tagged(
                    "location-preview",
                    Button::new("preview", t(loc::preview))
                        .disabled(busy || self.input.read(cx).value().trim().is_empty())
                        .on_click(cx.listener(|p, _, w, cx| {
                            if !p.current(cx) {
                                return;
                            }
                            p.flow = Flow::Location(None);
                            let path = p.input.read(cx).value().trim().to_string();
                            let work = p
                                .central
                                .update(cx, |m, cx| m.preview_location(&p.visit, path, cx));
                            p.wait(work, w, cx, |p, preview, _, _| {
                                p.flow = Flow::Location(Some((preview, false)))
                            });
                        })),
                )),
        );
        if let Some((preview, checked)) = data {
            let panel = cx.weak_entity();
            body = body
                .child(format!("{}  {}", t(loc::currentPath), preview.source_path))
                .child(format!("{}  {}", t(loc::newPath), preview.target_path))
                .child(
                    line().flex_wrap().children(
                        [
                            (loc::skillsToCopy, preview.skills_to_copy),
                            (loc::skillsToOverwrite, preview.skills_to_overwrite),
                            (loc::targetOnlySkills, preview.target_only_skills),
                        ]
                        .map(|(k, n)| format!("{}  {n}", t(k))),
                    ),
                )
                .child(tagged(
                    "location-confirm",
                    Checkbox::new("confirm-overwrite", *checked)
                        .label(t(loc::overwriteWarning))
                        .disabled(busy)
                        .on_change(move |yes, _, cx| {
                            panel
                                .update(cx, |p, cx| {
                                    if let Flow::Location(Some((_, confirmed))) = &mut p.flow {
                                        *confirmed = yes;
                                        cx.notify();
                                    }
                                })
                                .ok();
                        }),
                ))
                .child(tagged(
                    "location-apply",
                    Button::new("move", t(loc::apply))
                        .primary()
                        .disabled(!checked || busy)
                        .on_click(cx.listener(|p, _, w, cx| {
                            let Flow::Location(Some((preview, true))) = &p.flow else {
                                return;
                            };
                            if !p.current(cx) {
                                return;
                            }
                            let work = p
                                .central
                                .update(cx, |m, cx| m.relocate(&p.visit, preview.clone(), cx));
                            p.flow = Flow::Location(None);
                            p.wait(work, w, cx, |p, r, _, cx| {
                                p.platforms.update(cx, |m, cx| m.reload(cx));
                                p.flow = Flow::Done(t_with(
                                    loc::success,
                                    &[
                                        ("copied", &r.copied.to_string()),
                                        ("overwritten", &r.overwritten.to_string()),
                                        ("imported", &r.target_only_imported.to_string()),
                                        ("failed", &r.symlink_rebuild_failed.to_string()),
                                    ],
                                ));
                            });
                        })),
                ));
        }
        body
    }
}
