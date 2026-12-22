use super::*;
use crate::ui::{Radio, Segmented};

impl Manage {
    pub(super) fn install(&mut self, cx: &mut Context<Self>) {
        self.refresh(cx);
        let Form::Install(form) = &self.form else {
            return;
        };
        let Some(plan) = form.request(&self.input.read(cx).value()) else {
            self.error = Some(t(if form.remote {
                c::batchInstallRemoteProjectPathHint
            } else {
                c::batchInstallProjectPathRequired
            }));
            cx.notify();
            return;
        };
        self.submit(Change::Install(self.ids(), plan), cx);
    }

    fn pick(&self, window: &mut Window, cx: &mut Context<Self>) {
        let pick = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t(c::batchInstallProjectPathBrowseAria)),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = pick.await;
            this.update_in(cx, |this, w, cx| {
                match result {
                    Ok(Ok(Some(files))) => {
                        if let Some(path) = files.first() {
                            this.input.update(cx, |i, cx| {
                                i.set_value(path.to_string_lossy().into_owned(), w, cx)
                            });
                            this.error = None;
                        }
                    }
                    Ok(Ok(None)) => return,
                    _ => {
                        this.error = Some(t_with(
                            c::batchInstallProjectPathPickerError,
                            &[("error", &t(keys::shell::operationFailed))],
                        ))
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn options(
        cx: &Context<Self>,
        change: impl Fn(&mut Install, bool) + 'static,
    ) -> impl Fn(bool, &mut Window, &mut App) + 'static {
        let this = cx.weak_entity();
        move |enabled, _, cx| {
            this.update(cx, |m, cx| {
                let Form::Install(form) = &mut m.form else {
                    return;
                };
                change(form, enabled);
                m.error = None;
                m.report = None;
                cx.notify();
            })
            .ok();
        }
    }

    pub(super) fn render_install(&self, form: &Install, cx: &Context<Self>) -> Div {
        let busy = self.locked.get();
        let agent = self.source.as_ref().map(|s| s.batch.agent().to_owned());
        let mode = Self::options(cx, move |form, project| {
            form.project = project;
            form.excluded.clear();
            if let Some(agent) = agent.as_deref().filter(|_| !project) {
                form.exclude_source(agent);
            }
            form.symlink = form.allow_link;
        });
        let mut body = stack();
        if let Some(source) = self.source.as_ref().filter(|s| s.selection.is_some()) {
            body = body.child(note(
                t_with(
                    keys::platform::transferDialogDesc,
                    &[
                        ("count", &self.ids().len().to_string()),
                        ("platform", &source.label),
                    ],
                ),
                cx,
            ));
        }
        body = body.child(
            Segmented::new("target-mode", t(c::batchInstallTargetMode))
                .items([
                    t(c::batchInstallTargetPlatforms),
                    t(c::batchInstallTargetProject),
                ])
                .selected(usize::from(form.project))
                .disabled(busy)
                .on_change(move |i, w, cx| mode(i == 1, w, cx)),
        );
        if form.project {
            let mut path = line().child(
                div()
                    .debug_selector(|| "install-project-path".into())
                    .flex_1()
                    .min_w_0()
                    .child(
                        TextInput::new("project-path", &self.input)
                            .label(t(c::batchInstallProjectPath))
                            .disabled(busy),
                    ),
            );
            if !form.remote {
                path = path.child(
                    Button::new("browse", t(c::batchInstallProjectPathBrowse))
                        .accessible_name(t(c::batchInstallProjectPathBrowseAria))
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, w, cx| this.pick(w, cx))),
                );
            }
            body = body.child(path);
            if form.remote {
                body = body.child(note(t(c::batchInstallRemoteProjectPathHint), cx));
            }
        }
        body = body.child(
            line()
                .justify_between()
                .flex_wrap()
                .child(t(c::batchInstallPlatformsLabel))
                .child(
                    div()
                        .debug_selector(|| "central-manage-platforms".into())
                        .child(
                            Button::new("manage-platforms", t(c::batchInstallManagePlatforms))
                                .disabled(busy)
                                .on_click(cx.listener(|m, _, w, cx| {
                                    if let Some(source) =
                                        m.central.read(cx).platform_settings(&m.library.target)
                                    {
                                        m.cancel.focus(w, cx);
                                        crate::shell::settings::open_platform_drawer(
                                            source,
                                            m.platforms.clone(),
                                            w,
                                            cx,
                                        );
                                    }
                                })),
                        ),
                ),
        );
        if form.destinations.is_empty() {
            body = body.child(note(t(c::batchInstallNoPlatforms), cx));
        }
        let mut targets = line().flex_wrap();
        for (i, d) in form.destinations.iter().enumerate() {
            let enabled = d.enabled(form.project);
            let selected = enabled && !form.excluded.contains(&d.id);
            let hint = if !enabled {
                Some(if form.project {
                    c::batchInstallProjectUnsupported
                } else {
                    keys::platformTargets::alwaysIncluded
                })
            } else if !form.project && d.linked {
                Some(keys::installDialog::alreadyLinked)
            } else if !d.detected {
                Some(keys::installDialog::notDetected)
            } else {
                None
            };
            let label = d
                .label
                .clone()
                .map(SharedString::from)
                .unwrap_or_else(|| t(keys::platformTargets::universalLabel));
            let id = d.id.clone();
            let tag = format!("install-target-{id}");
            targets = targets.child(
                line()
                    .child(
                        div().debug_selector(move || tag).child(
                            Checkbox::new(("destination", i), selected)
                                .label(label)
                                .disabled(busy || !enabled)
                                .on_change(Self::options(cx, move |form, on| {
                                    if on {
                                        form.excluded.remove(&id);
                                    } else {
                                        form.excluded.insert(id.clone());
                                    }
                                })),
                        ),
                    )
                    .children(hint.map(|k| note(t(k), cx))),
            );
        }
        let methods = line()
            .flex_wrap()
            .child(
                Radio::new("install-link", form.symlink)
                    .label(t(c::batchInstallSymlink))
                    .disabled(busy || !form.allow_link)
                    .on_change(Self::options(cx, |form, _| form.symlink = true)),
            )
            .child(
                div().debug_selector(|| "install-copy".into()).child(
                    Radio::new("install-copy", !form.symlink)
                        .label(t(c::batchInstallCopy))
                        .disabled(busy)
                        .on_change(Self::options(cx, |form, _| form.symlink = false)),
                ),
            );
        body.child(targets)
            .child(t(c::batchInstallInstallMethod))
            .child(methods)
            .child(note(
                t(if !form.allow_link {
                    keys::targets::symlinkDisabled
                } else if form.symlink {
                    c::batchInstallSymlinkDesc
                } else {
                    c::batchInstallCopyDesc
                }),
                cx,
            ))
    }
}

impl Manage {
    pub(super) fn render_uninstall(&self, plan: &Uninstall, cx: &App) -> Div {
        let summary = t_with(
            c::batchUninstallDesc,
            &[
                ("skillCount", &self.rows.len().to_string()),
                ("installCount", &plan.count().to_string()),
                ("platformCount", &plan.groups.len().to_string()),
            ],
        );
        let mut body = stack()
            .child(summary)
            .child(note(t(c::batchUninstallSafetyDesc), cx));
        if plan.groups.is_empty() {
            body = body.child(t(c::batchUninstallNoRemovableInstalls));
        }
        for (agent, requests) in &plan.groups {
            let label = self
                .platforms
                .read(cx)
                .agents()
                .iter()
                .find(|a| a.id == *agent)
                .map_or(agent, |a| &a.display_name);
            body = body.child(
                line()
                    .justify_between()
                    .child(label.clone())
                    .child(count(c::batchUninstallPlatformCount, requests.len())),
            );
        }
        for (key, items) in [
            (
                c::batchUninstallSharedRoots,
                plan.shared
                    .iter()
                    .map(|(id, a)| format!("{id} ({a})"))
                    .collect::<Vec<_>>(),
            ),
            (
                c::batchUninstallSkipReasons::no_platform_installs,
                plan.no_installs.clone(),
            ),
            (
                c::batchUninstallSkipReasons::shared_root_only,
                plan.only_shared.clone(),
            ),
        ] {
            if !items.is_empty() {
                body = body.child(t(key)).child(note(items.join(", "), cx));
            }
        }
        body
    }
}
