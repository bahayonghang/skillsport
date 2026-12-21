use super::*;
use skillport_core::services::central_updates::inventory::{
    UpdateCenterJobPhase as Phase, UpdateCenterJobProgressPayload,
};
use u::progress as labels;

fn details(d: &UpdateCenterJobProgressPayload, cx: &App) -> Div {
    use labels::phase as p;
    let name = t(match d.phase {
        Phase::Preparing => p::preparing,
        Phase::KeepMissing => p::keep_missing,
        Phase::DeleteMissing => p::delete_missing,
        Phase::SkipAdditions => p::skip_additions,
        Phase::UnskipAdditions => p::unskip_additions,
        Phase::ImportAdditions => p::import_additions,
        Phase::DownloadingSnapshots => p::downloading_snapshots,
        Phase::UpdatingSkills => p::updating_skills,
        Phase::StagingUpdates => p::staging_updates,
        Phase::CommittingUpdates => p::committing_updates,
        Phase::RefreshingCopies => p::refreshing_copies,
        Phase::RemovingDuplicates => p::removing_duplicates,
        Phase::RemovingLeftovers => p::removing_leftovers,
        Phase::PruningInventory => p::pruning_inventory,
    });
    let heading = if d.step_index == 0 || d.step_total == 0 {
        name
    } else {
        t_with(
            labels::stepHeadline,
            &[
                ("step", &d.step_index.to_string()),
                ("totalSteps", &d.step_total.to_string()),
                ("phase", &name),
            ],
        )
    };
    let mut body = stack().child(heading).children(d.current_item.clone());
    if let (Some(i), Some(n)) = (d.batch_index, d.batch_total) {
        body = body.child(note(
            t_with(
                labels::batchCount,
                &[("current", &i.to_string()), ("total", &n.to_string())],
            ),
            cx,
        ));
    }
    if let Some(n) = d.sub_total {
        let label = match d.phase {
            Phase::DownloadingSnapshots => labels::subRepos,
            Phase::RefreshingCopies => labels::subCopies,
            _ => labels::subFiles,
        };
        body = body.child(note(
            t_with(
                label,
                &[
                    (
                        "completed",
                        &d.sub_completed.unwrap_or_default().to_string(),
                    ),
                    ("total", &n.to_string()),
                ],
            ),
            cx,
        ));
    }
    body.child(
        line()
            .child(count(labels::succeeded, d.succeeded))
            .child(count(labels::skipped, d.skipped))
            .child(count(labels::failed, d.failed)),
    )
}

impl Center {
    pub(super) fn progress(&self, cx: &Context<Self>) -> Div {
        use mode::progress as p;
        let mut body = stack().child(self.scope_label());
        use crate::models::central::progress::{Family, Status};
        let task = self.central.read(cx).tasks().job(Family::Update);
        if task.status.active() {
            if task.status == Status::Cancelling {
                body = body.child(t(u::progress::cancelling));
            }
            if let Some(d) = &task.update {
                body = body.child(details(d, cx))
            } else {
                body = body.child(t(u::applyingChanges))
            }
            if task.total > 0 {
                let label = t_with(
                    u::progress::countPercent,
                    &[
                        ("completed", &task.completed.to_string()),
                        ("total", &task.total.to_string()),
                        ("percent", &(task.ratio() * 100.).round().to_string()),
                    ],
                );
                body = body
                    .child(ui::ProgressBar::new(
                        "update-progress",
                        task.ratio(),
                        label.clone(),
                    ))
                    .child(label);
            }
            return body.child(
                Button::new("update-stop", t(u::cancelExecution))
                    .disabled(task.status != Status::Running)
                    .on_click(cx.listener(|m, _, _, cx| {
                        m.central
                            .update(cx, |model, cx| model.cancel_job(Family::Update, cx))
                    })),
            );
        }
        if let Some(current) = self.central.read(cx).tasks().inventory() {
            if current.total > 0 {
                let args = [
                    ("completed", current.completed.to_string()),
                    ("total", current.total.to_string()),
                ];
                let args = args.each_ref().map(|(k, v)| (*k, v.as_str()));
                body = body
                    .child(t_with(p::checking, &args))
                    .child(ui::ProgressBar::new(
                        "inventory-progress",
                        current.completed as f32 / current.total as f32,
                        t_with(p::aria, &args),
                    ));
            } else {
                body = body.child(t(p::preparing))
            }
            if current.finalizing {
                body = body.child(t(p::finalizing))
            } else if !current.active.is_empty() {
                body = body
                    .child(note(t(p::activeRepositories), cx))
                    .children(current.active.values().cloned())
            }
        } else {
            body = body.child(t(u::refreshing))
        }
        body
    }

    pub(super) fn report_has_expanded_errors(&self) -> bool {
        self.expanded && self.report.as_ref().is_some_and(|r| !r.failures.is_empty())
    }

    pub(super) fn result_summary(&self, cx: &Context<Self>) -> Div {
        let Some(r) = &self.report else {
            return stack();
        };
        let message = t_with(
            if r.cancelled {
                u::applyCancelled
            } else if !r.failures.is_empty() {
                u::applyPartialFailure
            } else {
                u::applySuccess
            },
            &[
                ("succeeded", &r.succeeded.to_string()),
                ("count", &r.succeeded.to_string()),
                ("failed", &r.failures.len().to_string()),
            ],
        );
        let summary = line()
            .debug_selector(|| "update-result".into())
            .child(message)
            .child(note(count(u::progress::skipped, r.skipped), cx));

        let n = r.failures.len();
        let mut actions = line();
        if n > 0 {
            actions = actions.child(tagged(
                "view-update-errors",
                Button::new("view-update-errors", count(labels::viewFailures, n)).on_click(
                    cx.listener(|m, _, _, cx| {
                        m.expanded = !m.expanded;
                        if m.expanded {
                            m.errors_scroll = ui::VirtualListScrollHandle::new();
                        }
                        cx.notify()
                    }),
                ),
            ));
        }
        if !self.confirm && self.opener.agents.is_empty() {
            actions = actions.child(
                Button::new("dismiss-updates", t(labels::dismissResult))
                    .ghost()
                    .on_click(cx.listener(|m, _, _, cx| {
                        m.report = None;
                        m.expanded = false;
                        cx.notify()
                    })),
            );
        }
        line()
            .flex_wrap()
            .justify_between()
            .w_full()
            .child(summary)
            .child(actions)
    }

    pub(super) fn result_errors(&mut self, cx: &mut Context<Self>) -> Div {
        let n = self.report.as_ref().map_or(0, |r| r.failures.len());
        let sizes = self.rows.sizes(n);
        let list = ui::virtual_list(cx.entity(), "update-errors", sizes, |m, range, _, cx| {
            range
                .map(|i| {
                    let (label, code) = &m.report.as_ref().unwrap().failures[i];
                    let message = code
                        .as_deref()
                        .map(|code| {
                            i18n::format_backend_error(&skillport_core::ipc_error::IpcError::from(
                                format!("{code}:"),
                            ))
                        })
                        .unwrap_or_else(|| t(keys::shell::operationFailed));
                    div()
                        .debug_selector(move || format!("update-error-{i}"))
                        .flex()
                        .items_center()
                        .h(size::PAGE_HEADER)
                        .truncate()
                        .border_b_1()
                        .border_color(theme::tokens(cx).divider)
                        .text_color(theme::tokens(cx).danger)
                        .child(t_with(
                            u::failureToast,
                            &[("identifier", label), ("error", &message)],
                        ))
                })
                .collect()
        })
        .track_scroll(&self.errors_scroll)
        .size_full();
        div()
            .debug_selector(|| "update-errors-list".into())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .px(spacing::XL)
            .overflow_hidden()
            .child(list)
    }
}
