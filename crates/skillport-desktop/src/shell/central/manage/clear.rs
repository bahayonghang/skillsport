//! Target-scoped destructive workflow. The phrase and selected removals
//! belong to one preview, including when a previous clear was cancelled.
use super::*;
use crate::models::central::{
    clear::Cleared,
    progress::{Family, Status},
};
use crate::views::central::actions::Clear;
use c::clearAll as k;
use skillport_core::services::central_skills::{
    ClearCentralPhase, ClearCentralPreview, ClearCentralResult,
};

const CLEAR: &str = "clear-central";

fn tagged_backup(cx: &Context<ClearDialog>, busy: bool) -> Div {
    div().debug_selector(|| "clear-backup".into()).child(
        Button::new("backup", t(k::backupLink))
            .ghost()
            .disabled(busy)
            .on_click(cx.listener(|d, _, w, cx| {
                if d.locked.get() {
                    return;
                }
                ui::close_dialog(CLEAR, w, cx);
                d.page.update(cx, |p, cx| p.portability(w, cx)).ok();
            })),
    )
}

impl CentralPage {
    pub(in crate::shell::central) fn preview_clear(&self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(library) = &self.library else {
            return;
        };
        let state = self.target.read(cx).state();
        let active = state.active();
        if active.id != library.target
            || state.switching().is_some()
            || self.central.read(cx).mutating()
        {
            return;
        }
        let label = match active.kind {
            TargetKind::Local => t(k::targetLocal).to_string(),
            TargetKind::Wsl => active
                .distribution
                .as_ref()
                .filter(|d| !d.is_empty())
                .unwrap_or(&active.label)
                .clone(),
            TargetKind::Ssh => active.label.clone(),
        };
        let input = ui::input_state(t(k::confirmInputLabel), w, cx);
        let cancel = cx.focus_handle().tab_stop(true);
        let locked = Rc::new(Cell::new(false));
        let page = cx.weak_entity();
        let body = cx.new(|cx: &mut Context<ClearDialog>| {
            cx.observe(&self.central, |_, _, cx| cx.notify()).detach();
            cx.observe_in(&self.target, w, |dialog, target, w, cx| {
                if target.read(cx).state().active().id != dialog.target {
                    dialog.locked.set(false);
                    ui::close_dialog(CLEAR, w, cx);
                }
            })
            .detach();
            cx.subscribe(&input, |_, _, _: &InputEvent, cx| cx.notify())
                .detach();
            cx.subscribe_in(&self.central, w, |dialog, _, event: &Cleared, w, cx| {
                dialog.finish(event, w, cx)
            })
            .detach();
            let mut dialog = ClearDialog {
                page: page.clone(),
                paths_scroll: ui::VirtualListScrollHandle::new(),
                central: self.central.clone(),
                target: library.target.clone(),
                input,
                cancel: cancel.clone(),
                locked: locked.clone(),
                preview: None,
                options: Clear::default(),
                details: false,
                result: None,
                error: None,
                load: None,
            };
            dialog.load(w, cx);
            dialog
        });
        Dialog::new(CLEAR, t_with(k::title, &[("target", &label)]))
            .alert(true)
            .width(crate::theme::tokens::palette::PALETTE_W)
            .lock_while(locked)
            .body(body)
            .open(w, cx);
        cancel.focus(w, cx);
    }
}

struct ClearDialog {
    page: gpui::WeakEntity<CentralPage>,
    paths_scroll: ui::VirtualListScrollHandle,
    central: Entity<CentralModel>,
    target: String,
    input: Entity<InputState>,
    cancel: FocusHandle,
    locked: Rc<Cell<bool>>,
    preview: Option<ClearCentralPreview>,
    options: Clear,
    details: bool,
    result: Option<ClearCentralResult>,
    error: Option<SharedString>,
    load: Option<Task<()>>,
}

impl ClearDialog {
    fn load(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.preview = None;
        self.paths_scroll = ui::VirtualListScrollHandle::new();
        self.options = Clear::default();
        self.result = None;
        self.details = false;
        self.error = None;
        self.input
            .update(cx, |input, cx| input.set_value("", w, cx));
        let work = self.central.read(cx).preview_clear(&self.target, cx);
        self.load = Some(cx.spawn_in(w, async move |this, cx| {
            let result = work.await;
            this.update_in(cx, |dialog, w, cx| {
                dialog.load = None;
                match result {
                    Ok(preview) => dialog.preview = Some(preview),
                    Err(e) => {
                        let message = t_with(
                            k::previewError,
                            &[("error", &i18n::format_backend_error(&e))],
                        );
                        Toast::error(message.clone()).push(w, cx);
                        dialog.error = Some(message);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        if self.locked.get() {
            return;
        }
        let Some(p) = self.preview.as_ref() else {
            return;
        };
        let Some(request) =
            self.options
                .request(p, &self.input.read(cx).value(), &t(k::confirmPhrase))
        else {
            return;
        };
        self.error = None;
        let started = self
            .central
            .update(cx, |m, cx| m.clear(&self.target, request, cx));
        self.locked.set(started);
        if !started {
            self.error = Some(t(keys::shell::operationFailed));
        }
        cx.notify();
    }

    fn finish(&mut self, event: &Cleared, w: &mut Window, cx: &mut Context<Self>) {
        if !self.locked.replace(false) {
            return;
        }
        if event.refresh {
            self.input
                .update(cx, |input, cx| input.set_value("", w, cx));
            self.preview = None;
        }
        match &event.result {
            Err(e) => {
                let message = t_with(k::applyError, &[("error", &i18n::format_backend_error(e))]);
                Toast::error(message.clone()).push(w, cx);
                self.error = Some(message);
            }
            Ok(r) => {
                let succeeded = r.succeeded_count();
                if r.cancelled {
                    Toast::info(count(k::cancelledToast, succeeded)).push(w, cx);
                } else if r.failed_count() > 0 || r.recovery.failed > 0 {
                    Toast::error(t_with(
                        k::partialToast,
                        &[
                            ("succeeded", &succeeded.to_string()),
                            ("failed", &r.failed_count().to_string()),
                        ],
                    ))
                    .push(w, cx);
                } else {
                    ui::close_dialog(CLEAR, w, cx);
                    Toast::success(count(k::successToast, succeeded)).push(w, cx);
                    return;
                }
                self.result = Some(r.clone());
            }
        }
        self.cancel.focus(w, cx);
        cx.notify();
    }

    fn summary(&self, p: &ClearCentralPreview, cx: &Context<Self>) -> Div {
        let auto: usize = p.agent_summaries.iter().map(|a| a.link_count).sum();
        let mut body = stack().child(t(k::warning)).child(
            line()
                .child(note(t(k::backupHint), cx))
                .child(tagged_backup(cx, self.locked.get())),
        );
        if !Clear::default().has_work(p) {
            body = body.child(t(k::nothingToClear));
        }
        body = body.child(
            line().flex_wrap().children(
                [
                    (k::statSkills, p.skill_ids.len()),
                    (k::statAgentLinks, auto),
                    (k::statProjectLinks, p.project_link_count),
                    (k::statOrphanLinks, p.orphan_link_count),
                ]
                .into_iter()
                .map(|(key, n)| format!("{}  {n}", t(key))),
            ),
        );
        if !p.agent_summaries.is_empty() {
            body = body.child(t(k::agentTableCaption));
            for (i, a) in p.agent_summaries.iter().enumerate() {
                let view = cx.weak_entity();
                let id = a.agent_id.clone();
                let mut row = line().flex_wrap().child(id.clone());
                for (k, n) in [
                    (k::linkColumn, a.link_count),
                    (k::copyColumn, a.copy_count),
                    (k::orphanColumn, a.orphan_link_count),
                ] {
                    if n > 0 {
                        row = row.child(note(format!("{}  {n}", t(k)), cx));
                    }
                }
                if a.copy_count > 0 {
                    row = row.child(
                        Checkbox::new(("copy", i), self.options.copies.contains(&id))
                            .label(t(k::copyRemoveLabel))
                            .accessible_name(t_with(k::copyRemoveAria, &[("agent", &id)]))
                            .on_change(move |on, _, cx| {
                                view.update(cx, |dialog, cx| {
                                    if on {
                                        dialog.options.copies.insert(id.clone());
                                    } else {
                                        dialog.options.copies.remove(&id);
                                    }
                                    cx.notify();
                                })
                                .ok();
                            }),
                    );
                }
                body = body.child(row);
            }
        } else {
            body = body.child(note(t(k::noAgentRows), cx));
        }
        for (i, (key, n)) in [
            k::toggleProjectLinks,
            k::toggleOrphanLinks,
            k::toggleUntracked,
        ]
        .into_iter()
        .zip(Clear::counts(p))
        .enumerate()
        {
            if n == 0 {
                continue;
            }
            let label = t_with(
                key,
                &[
                    ("count", &n.to_string()),
                    (
                        "dangling",
                        &p.orphan_links
                            .iter()
                            .filter(|p| p.dangling)
                            .count()
                            .to_string(),
                    ),
                ],
            );
            let view = cx.weak_entity();
            body = body.child(
                Checkbox::new(("include", i), self.options.include[i])
                    .label(label)
                    .on_change(move |on, _, cx| {
                        view.update(cx, |m, cx| {
                            m.options.include[i] = on;
                            cx.notify();
                        })
                        .ok();
                    }),
            );
        }
        for (key, n) in [
            (k::skippedUnmanaged, p.skipped_unmanaged_count),
            (k::pendingRecovery, p.pending_recovery_count),
            (k::sweepWarnings, p.sweep_warnings.len()),
            (k::skillPreviewFailed, p.skill_preview_failed.len()),
        ] {
            if n > 0 {
                body = body.child(note(count(key, n), cx));
            }
        }
        let total = Clear::default().residue(p);
        let shown =
            p.project_links.len() + p.orphan_links.len() + p.untracked_central_entries.len();
        if p.truncated && total > shown {
            body = body.child(note(
                t_with(
                    k::pathsTruncated,
                    &[("shown", &shown.to_string()), ("total", &total.to_string())],
                ),
                cx,
            ));
        }
        if shown > 0 || !p.sweep_warnings.is_empty() {
            body = body.child(
                div().debug_selector(|| "clear-details".into()).child(
                    Button::new(
                        "paths",
                        t(if self.details {
                            k::hidePaths
                        } else {
                            k::showPaths
                        }),
                    )
                    .expanded(self.details)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.details = !this.details;
                        cx.notify();
                    })),
                ),
            );
            if self.details {
                let n = shown + p.sweep_warnings.len();
                let mut rows = ui::FixedRows::new(size::NAV_ROW);
                body = body.child(
                    div().h(size::NAV_ROW * (n.min(5) as f32)).child(
                        ui::virtual_list(
                            cx.entity(),
                            "clear-paths",
                            rows.sizes(n),
                            |m, range, _, cx| {
                                let Some(p) = m.preview.as_ref() else {
                                    return Vec::new();
                                };
                                p.project_links
                                    .iter()
                                    .chain(&p.orphan_links)
                                    .chain(&p.untracked_central_entries)
                                    .map(|item| {
                                        if item.dangling {
                                            format!("{}  {}", t(k::danglingBadge), item.path)
                                        } else {
                                            item.path.clone()
                                        }
                                    })
                                    .chain(p.sweep_warnings.iter().map(|w| w.path.clone()))
                                    .enumerate()
                                    .skip(range.start)
                                    .take(range.len())
                                    .map(|(i, path)| {
                                        div()
                                            .debug_selector(move || format!("clear-path-{i}"))
                                            .h(size::NAV_ROW)
                                            .child(ui::with_tooltip(
                                                ("clear-path", i),
                                                path.clone().into(),
                                                note(path, cx).truncate().text_ellipsis_middle(),
                                            ))
                                    })
                                    .collect()
                            },
                        )
                        .track_scroll(&self.paths_scroll)
                        .size_full(),
                    ),
                );
            }
        }
        body
    }

    fn progress(&self, cx: &Context<Self>) -> Div {
        use ClearCentralPhase::*;
        let job = self.central.read(cx).tasks().job(Family::Clear);
        let phase = match job.phase {
            None => k::phaseStarting,
            Some(Recovery) => k::phase::recovery,
            Some(ProjectLinks) => k::phase::projectLinks,
            Some(Skills) => k::phase::skills,
            Some(Untracked) => k::phase::untracked,
            Some(OrphanLinks) => k::phase::orphanLinks,
            Some(Finalize) => k::phase::finalize,
        };
        let cancel = Button::new(
            "cancel-clear",
            t(if job.status == Status::Cancelling {
                k::cancelling
            } else {
                k::cancelRunning
            }),
        )
        .disabled(job.status != Status::Running)
        .on_click(cx.listener(|m, _, _, cx| {
            m.central
                .update(cx, |model, cx| model.cancel_job(Family::Clear, cx))
        }));
        stack()
            .child(line().justify_between().child(t(phase)).child(t_with(
                k::progressCount,
                &[
                    ("completed", &job.completed.to_string()),
                    ("total", &job.total.to_string()),
                ],
            )))
            .child(ui::ProgressBar::new(
                "clear-progress",
                job.ratio(),
                t(k::progressLabel),
            ))
            .child(line().justify_end().child(cancel))
    }

    fn outcome(&self, r: &ClearCentralResult, cx: &App) -> Div {
        let mut rows = stack()
            .child(t(if r.cancelled {
                k::resultTitleCancelled
            } else {
                k::resultTitlePartial
            }))
            .child(count(k::resultSucceeded, r.succeeded_count()))
            .child(count(k::resultFailed, r.failed_count()))
            .child(count(k::resultSkipped, r.skipped_changed))
            .child(t_with(
                k::resultRecovery,
                &[
                    ("recovered", &r.recovery.recovered.to_string()),
                    ("failed", &r.recovery.failed.to_string()),
                ],
            ));
        if r.cancelled {
            rows = rows.child(t(k::resultCancelledHint));
        }
        for label in r
            .skills
            .failed
            .iter()
            .map(|item| &item.skill_id)
            .chain(
                r.project_links
                    .failed
                    .iter()
                    .chain(&r.orphan_links.failed)
                    .chain(&r.untracked_central_entries.failed)
                    .map(|item| &item.path),
            )
            .take(10)
        {
            rows = rows.child(note(format!("{label}  {}", t(k::failedItemFallback)), cx));
        }
        if r.failed_count() > 10 {
            rows = rows.child(note(count(k::listMore, r.failed_count() - 10), cx));
        }
        rows
    }
}

impl Render for ClearDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.locked.get() {
            return self.progress(cx);
        }
        let mut footer = line().justify_end().flex_wrap().child(
            Button::new(
                "cancel",
                t(if self.result.is_some() {
                    k::close
                } else {
                    k::cancel
                }),
            )
            .track_focus(&self.cancel)
            .on_click(|_, w, cx| ui::close_dialog(CLEAR, w, cx)),
        );
        let mut content = stack();
        let mut prompt = None;
        if let Some(p) = &self.preview {
            content = self.summary(p, cx);
            if Clear::default().has_work(p) {
                let phrase = t(k::confirmPhrase);
                let enabled = self
                    .options
                    .can_confirm(p, &self.input.read(cx).value(), &phrase);
                prompt = Some(
                    stack()
                        .child(t_with(k::confirmPrompt, &[("phrase", &phrase)]))
                        .child(
                            div().debug_selector(|| "clear-phrase".into()).child(
                                TextInput::new("clear-input", &self.input)
                                    .label(t(k::confirmInputLabel)),
                            ),
                        ),
                );
                let label = if !p.skill_ids.is_empty() {
                    count(k::confirmSkills, p.skill_ids.len())
                } else if self.options.residue(p) > 0 {
                    count(k::confirmResidue, self.options.residue(p))
                } else {
                    t(k::confirmRecoveryOnly)
                };
                footer = footer.child(
                    div().debug_selector(|| "clear-confirm".into()).child(
                        Button::new("apply", label)
                            .destructive()
                            .disabled(!enabled)
                            .on_click(cx.listener(|m, _, _, cx| m.confirm(cx))),
                    ),
                );
            }
        } else if self.load.is_some() {
            content = content.child(t(k::loadingPreview));
        } else {
            if let Some(r) = &self.result {
                content = self.outcome(r, cx);
            }
            footer = footer.child(
                div().debug_selector(|| "clear-repreview".into()).child(
                    Button::new(
                        "reload",
                        t(if self.result.is_some() {
                            k::rePreview
                        } else {
                            k::retryPreview
                        }),
                    )
                    .on_click(cx.listener(|m, _, w, cx| m.load(w, cx))),
                ),
            );
        }
        stack()
            .child(
                div()
                    .id("clear-content")
                    .max_h(window.viewport_size().height - size::PAGE_HEADER * 5.)
                    .overflow_y_scroll()
                    .child(content),
            )
            .children(self.error.as_ref().map(|error| {
                div()
                    .text_color(theme::tokens(cx).danger)
                    .child(error.clone())
            }))
            .children(prompt)
            .child(footer)
    }
}
