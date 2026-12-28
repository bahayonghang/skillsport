use super::*;
use crate::views::central::updates::{failure_action, failure_message};
use skillport_core::services::central_updates::inventory::{
    UpdateCenterJobKind, UpdateCenterJobStatus,
};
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
        let body = stack().child(self.scope_label());
        use crate::models::central::progress::{Family, Status};
        let task = self.central.read(cx).tasks().job(Family::Update);
        if !task.status.active() {
            return body.child(t(u::refreshing));
        }
        let mut body = body;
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
        body
    }

    pub(super) fn result_summary(&self, cx: &Context<Self>) -> Div {
        let Some(r) = &self.report else {
            return stack();
        };
        let message = t_with(
            match r.summary().status() {
                UpdateCenterJobStatus::Cancelled => u::applyCancelled,
                UpdateCenterJobStatus::Failed => u::applyFailed,
                UpdateCenterJobStatus::Partial => u::applyPartialFailure,
                _ => u::applySuccess,
            },
            &[
                ("succeeded", &r.succeeded.to_string()),
                ("count", &r.succeeded.to_string()),
                ("failed", &r.failures.len().to_string()),
            ],
        );
        let mut summary = line().flex_wrap().debug_selector(|| "update-result".into());
        if let Some(kind @ (UpdateCenterJobKind::ForceUpdate | UpdateCenterJobKind::ForceMirror)) =
            r.kind
        {
            summary = summary.child(t(if kind == UpdateCenterJobKind::ForceUpdate {
                u::forceAction
            } else {
                u::mirrorAction
            }));
        }
        summary = summary.child(message);
        if r.skipped > 0 {
            summary = summary.child(note(count(u::progress::skipped, r.skipped), cx));
        }
        if r.cancelled {
            summary = summary.child(note(count(u::unstarted, r.unstarted), cx));
        }
        if !r.batch_failures.is_empty() {
            summary = summary.child(t(u::batchFailed));
        }

        let n = r.failures.len() + r.batch_failures.len();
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
        if self.phase != super::Phase::Summary && self.opener.agents.is_empty() {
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
        let Some(report) = &self.report else {
            return div();
        };
        let n = report.failures.len() + report.batch_failures.len();
        let height =
            |f: &skillport_core::services::central_updates::inventory::SkillUpdateApplyFailure| {
                if matches!(
                    f.phase.as_deref(),
                    Some("backup_rename" | "install_new" | "restore_backup")
                ) {
                    size::UPDATE_AUX_ROW_H * 3.
                } else if f.reference.is_some() || f.phase.is_none() {
                    size::UPDATE_AUX_ROW_H * 2.
                } else {
                    size::UPDATE_AUX_ROW_H
                }
            };
        let sizes = if report
            .failures
            .iter()
            .chain(&report.batch_failures)
            .all(|f| height(f) == size::UPDATE_AUX_ROW_H)
        {
            self.aux_rows.sizes(n)
        } else {
            Rc::new(
                report
                    .failures
                    .iter()
                    .chain(&report.batch_failures)
                    .map(|f| gpui::size(Pixels::ZERO, height(f)))
                    .collect(),
            )
        };
        let list = ui::virtual_list(
            cx.entity(),
            "update-errors",
            sizes,
            move |m, range, _, cx| {
                let report = m.report.as_ref().unwrap();
                range
                    .map(|i| {
                        let (f, label) = if let Some(f) = report.failures.get(i) {
                            (f, format!("{} · {}", failure_action(&f.step), f.identifier))
                        } else {
                            (
                                &report.batch_failures[i - report.failures.len()],
                                t(u::batchFailed).to_string(),
                            )
                        };
                        let message = failure_message(f);
                        let row = div()
                            .debug_selector(move || format!("update-error-{i}"))
                            .flex()
                            .flex_col()
                            .justify_center()
                            .min_w_0()
                            .w_full()
                            .h(height(f))
                            .border_b_1()
                            .border_color(theme::tokens(cx).divider)
                            .text_color(theme::tokens(cx).danger);
                        if height(f) == size::UPDATE_AUX_ROW_H {
                            row.child(t_with(
                                u::failureToast,
                                &[("identifier", &label), ("error", &message)],
                            ))
                        } else {
                            row.child(note(label, cx).truncate())
                                .child(div().w_full().child(message))
                        }
                    })
                    .collect()
            },
        )
        .track_scroll(&self.errors_scroll)
        .size_full();
        list::list_region("update-errors-list", list, cx)
    }
}
