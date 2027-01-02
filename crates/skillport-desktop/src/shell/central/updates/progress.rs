use super::identity;
use super::*;
use crate::theme::tokens::radius;
use crate::ui::{Badge, Icon, KubaiIcon, Spinner, StatusChip, Tone};
use crate::views::central::updates::{failure_action, failure_message};
use skillport_core::services::central_updates::inventory::{
    SkillUpdateApplyFailure, UpdateCenterJobKind, UpdateCenterJobStatus,
};
use skillport_core::services::central_updates::inventory::{
    UpdateCenterJobPhase as Phase, UpdateCenterJobProgressPayload,
};
use u::progress as labels;

fn phase_label(phase: Phase) -> SharedString {
    use labels::phase as p;
    t(match phase {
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
    })
}

fn sub_detail_text(d: &UpdateCenterJobProgressPayload) -> Option<SharedString> {
    let mut parts = Vec::new();
    if let (Some(i), Some(n)) = (d.batch_index, d.batch_total) {
        parts.push(
            t_with(
                labels::batchCount,
                &[("current", &i.to_string()), ("total", &n.to_string())],
            )
            .to_string(),
        );
    }
    if let Some(n) = d.sub_total {
        let label = match d.phase {
            Phase::DownloadingSnapshots => labels::subRepos,
            Phase::RefreshingCopies => labels::subCopies,
            _ => labels::subFiles,
        };
        parts.push(
            t_with(
                label,
                &[
                    (
                        "completed",
                        &d.sub_completed.unwrap_or_default().to_string(),
                    ),
                    ("total", &n.to_string()),
                ],
            )
            .to_string(),
        );
    }
    (!parts.is_empty()).then(|| parts.join(" · ").into())
}

impl Center {
    pub(super) fn progress_frame(&self, cx: &Context<Self>) -> BodyFrame {
        use crate::models::central::progress::{Family, Status};
        let tokens = theme::tokens(cx);
        let task = self.central.read(cx).tasks().job(Family::Update);
        if !task.status.active() {
            let loading_card = identity::modal_card(cx)
                .max_w(size::EMPTY_MAX_W)
                .p(spacing::XL)
                .gap(spacing::SM)
                .items_center()
                .child(Spinner::new())
                .child(
                    div()
                        .text_role(TextRole::Title)
                        .text_color(tokens.ink)
                        .child(t(u::refreshing)),
                )
                .child(note(self.scope_label(), cx));
            return BodyFrame {
                top: Vec::new(),
                middle: div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .items_center()
                    .justify_center()
                    .px(spacing::XL)
                    .child(loading_card)
                    .into_any_element(),
            };
        }

        let cancelling = task.status == Status::Cancelling;
        let phase_text = task
            .update
            .as_ref()
            .map(|d| phase_label(d.phase))
            .unwrap_or_else(|| t(u::applyingChanges));
        let step_badge = task.update.as_ref().and_then(|d| {
            (d.step_index > 0 && d.step_total > 0).then(|| {
                Badge::new(t_with(
                    labels::stepBadge,
                    &[
                        ("step", &d.step_index.to_string()),
                        ("totalSteps", &d.step_total.to_string()),
                    ],
                ))
                .tone(Tone::Info)
            })
        });

        let mut header_badges = line().flex_shrink_0().gap(spacing::XS);
        if cancelling {
            header_badges =
                header_badges.child(StatusChip::new(Tone::Warning, t(u::progress::cancelling)));
        }
        if let Some(badge) = step_badge {
            header_badges = header_badges.child(badge);
        }

        let mut hero = identity::modal_card(cx)
            .debug_selector(|| "update-progress-hero".into())
            .child(
                line()
                    .justify_between()
                    .flex_wrap()
                    .w_full()
                    .child(
                        line()
                            .flex_1()
                            .min_w_0()
                            .gap(spacing::SM)
                            .child(Spinner::new().color(if cancelling {
                                tokens.warning_text
                            } else {
                                tokens.accent
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_role(TextRole::Title)
                                    .text_color(tokens.ink)
                                    .child(phase_text),
                            ),
                    )
                    .child(header_badges),
            )
            .child(note(self.scope_label(), cx).truncate());

        let percent_label = (task.total > 0).then(|| {
            t_with(
                u::progress::countPercent,
                &[
                    ("completed", &task.completed.to_string()),
                    ("total", &task.total.to_string()),
                    ("percent", &(task.ratio() * 100.).round().to_string()),
                ],
            )
        });
        if let Some(label) = &percent_label {
            hero = hero.child(
                ui::ProgressBar::new("update-progress", task.ratio(), label.clone())
                    .height(size::PROGRESS_HERO_H),
            );
        }

        let current_item = task
            .update
            .as_ref()
            .and_then(|d| d.current_item.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|id| self.skill_label(id));
        let sub_detail = task.update.as_ref().and_then(sub_detail_text);
        if current_item.is_some() || sub_detail.is_some() || percent_label.is_some() {
            let mut left = line().flex_1().min_w_0().overflow_hidden().gap(spacing::SM);
            if let Some(item) = current_item {
                left = left
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_role(TextRole::Meta)
                            .text_color(tokens.muted)
                            .child(t(labels::currentItemLabel)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .px(spacing::SM)
                            .rounded(radius::CHECK)
                            .bg(tokens.tile_surface(tokens.tile_bg))
                            .border_1()
                            .border_color(tokens.surface_hairline(tokens.dialog_ground()))
                            .text_role(TextRole::Meta)
                            .semibold()
                            .text_color(tokens.ink)
                            .child(item),
                    );
            }
            if let Some(detail) = sub_detail {
                left = left.child(note(detail, cx).truncate());
            }
            let mut status_row = line().justify_between().w_full().child(left);
            if let Some(label) = percent_label {
                status_row = status_row.child(
                    div()
                        .flex_shrink_0()
                        .text_role(TextRole::Meta)
                        .semibold()
                        .text_color(tokens.ink)
                        .child(label),
                );
            }
            hero = hero.child(status_row);
        }

        let (succeeded, skipped, failed) = match &task.update {
            Some(d) => (d.succeeded, d.skipped, d.failed),
            None => (task.succeeded, task.skipped, task.failed),
        };
        let metrics = identity::modal_card(cx)
            .debug_selector(|| "update-progress-metrics".into())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .w_full()
                    .gap(spacing::MD)
                    .child(identity::metric_cell(
                        t(labels::succeededLabel),
                        succeeded,
                        KubaiIcon::CircleCheck,
                        tokens.accent_text,
                        false,
                        cx,
                    ))
                    .child(identity::metric_cell(
                        t(labels::skippedLabel),
                        skipped,
                        KubaiIcon::Info,
                        tokens.warning_text,
                        true,
                        cx,
                    ))
                    .child(identity::metric_cell(
                        t(labels::failedLabel),
                        failed,
                        KubaiIcon::CircleX,
                        tokens.danger,
                        true,
                        cx,
                    )),
            );

        let activity_list = if task.activity.is_empty() {
            div().child(note(t(labels::activityEmpty), cx))
        } else {
            let mut rows = div().flex().flex_col().w_full().gap(spacing::XS);
            for (idx, entry) in task.activity.iter().rev().enumerate() {
                let is_current = idx == 0;
                let phase_name = phase_label(entry.phase);
                let title = entry
                    .item
                    .as_deref()
                    .map(|id| self.skill_label(id))
                    .unwrap_or_else(|| phase_name.clone());
                let trailing = if is_current {
                    phase_name
                } else {
                    t(labels::activityProcessed)
                };
                let leading: gpui::AnyElement = if is_current {
                    Spinner::new()
                        .size(size::UPDATE_ACTIVITY_ICON)
                        .color(if cancelling {
                            tokens.warning_text
                        } else {
                            tokens.accent
                        })
                        .into_any_element()
                } else {
                    Icon::new(KubaiIcon::CircleCheck)
                        .size(size::UPDATE_ACTIVITY_ICON)
                        .text_color(tokens.muted)
                        .into_any_element()
                };
                let row = line()
                    .justify_between()
                    .w_full()
                    .py(spacing::XS)
                    .when(idx > 0, |el| el.border_t_1().border_color(tokens.divider))
                    .child(
                        line()
                            .flex_1()
                            .min_w_0()
                            .gap(spacing::SM)
                            .child(div().flex_shrink_0().child(leading))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_role(TextRole::Meta)
                                    .when(is_current, |el| el.semibold())
                                    .text_color(if is_current { tokens.ink } else { tokens.muted })
                                    .child(title),
                            ),
                    )
                    .child(note(trailing, cx).flex_shrink_0());
                rows = rows.child(row);
            }
            rows
        };

        let activity_card = div()
            .debug_selector(|| "update-progress-activity".into())
            .flex()
            .flex_col()
            .flex_1()
            .min_h(size::UPDATE_LIST_MIN_H)
            .w_full()
            .px(spacing::XL)
            .pb(spacing::SM)
            .child(
                identity::modal_card(cx)
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_role(TextRole::Meta)
                            .semibold()
                            .text_color(tokens.muted)
                            .child(t(labels::activityHeading)),
                    )
                    .child(
                        div()
                            .id("update-activity-scroll")
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .overflow_y_scroll()
                            .child(activity_list),
                    ),
            );

        BodyFrame {
            top: vec![hero.into_any_element(), metrics.into_any_element()],
            middle: activity_card.into_any_element(),
        }
    }

    pub(super) fn open_result(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.clear_holders(cx);
        self.expanded = true;
        self.errors_scroll = ui::VirtualListScrollHandle::new();
        self.result_view.invalidate_details();
        self.result_view.hidden = std::sync::Weak::new();
        self.result_view.current = index;
        self.result_view.toggle.focus(w, cx);
        self.result_view
            .detail_scroll
            .set_offset(Default::default());
        self.errors_scroll
            .scroll_to_item(index, gpui::ScrollStrategy::Top);
        cx.notify();
    }

    fn result_key(&mut self, event: &gpui::KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.expanded || event.keystroke.modifiers.modified() {
            return;
        }
        let Some(report) = &self.report else {
            return;
        };
        let last = report.failures.len() + report.batch_failures.len() - 1;
        let current = self.result_view.current;
        let next = match event.keystroke.key.as_str() {
            "up" => current.saturating_sub(1),
            "down" => (current + 1).min(last),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        cx.stop_propagation();
        self.result_view.current = next;
        self.errors_scroll
            .scroll_to_item(next, gpui::ScrollStrategy::Nearest);
        cx.notify();
    }

    pub(super) fn result_summary(&self, cx: &Context<Self>) -> Div {
        let Some(r) = &self.report else {
            return stack();
        };
        let tokens = theme::tokens(cx);
        let hidden = !self.is_locked()
            && self
                .review
                .as_ref()
                .is_some_and(|review| self.result_view.hidden.as_ptr() == Arc::as_ptr(review));
        let mut summary_state = r.summary();
        summary_state.failed = summary_state.failed.saturating_sub(self.retry.earlier);
        let (wash, fg, icon) = match summary_state.status() {
            UpdateCenterJobStatus::Cancelled | UpdateCenterJobStatus::Partial => (
                tokens.warning_wash,
                tokens.warning_text,
                KubaiIcon::TriangleAlert,
            ),
            UpdateCenterJobStatus::Failed => {
                (tokens.danger_wash, tokens.danger, KubaiIcon::CircleX)
            }
            _ => (
                tokens.accent_wash,
                tokens.accent_text,
                KubaiIcon::CircleCheck,
            ),
        };
        let mut strip = line().w_full().flex_wrap().justify_between();
        if !hidden {
            let message = result_message(r, self.retry.earlier);
            strip = strip
                .px(spacing::MD)
                .py(spacing::SM)
                .rounded(radius::WELL)
                .bg(wash)
                .border_1()
                .border_color(tokens.surface_hairline(tokens.dialog_ground()))
                .child(
                    line()
                        .flex_1()
                        .min_w_0()
                        .gap(spacing::SM)
                        .child(Icon::new(icon).size(size::ICON).text_color(fg))
                        .child(
                            div()
                                .id("update-write-summary")
                                .debug_selector(|| "update-result".into())
                                .role(Role::Label)
                                .aria_value(message.clone())
                                .text_role(TextRole::Body)
                                .semibold()
                                .text_color(fg)
                                .flex_1()
                                .min_w_0()
                                .max_w_full()
                                .child(message),
                        ),
                );
        }

        let mut actions = line().flex_wrap().children(self.retry_batch(r, cx));
        if !r.failures.is_empty() || !r.batch_failures.is_empty() {
            let label = if !self.expanded {
                labels::viewResults
            } else if self.phase == super::Phase::Summary {
                u::backToSummary
            } else {
                u::backToList
            };
            actions = actions.child(
                tagged(
                    "view-update-errors",
                    Button::new("view-update-errors", t(label))
                        .track_focus(&self.result_view.toggle)
                        .expanded(self.expanded)
                        .on_click(cx.listener(|m, _, w, cx| {
                            if m.expanded {
                                m.clear_holders(cx);
                                m.expanded = false;
                                cx.notify();
                            } else {
                                m.open_result(0, w, cx);
                            }
                        })),
                )
                .on_key_down(cx.listener(Self::result_key)),
            );
        }
        if !self.expanded && !self.is_locked() && matches!(self.phase, super::Phase::Inventory(_)) {
            let label = if hidden {
                u::showSummary
            } else {
                labels::dismissResult
            };
            actions = actions.child(tagged(
                "dismiss-updates",
                Button::new("dismiss-updates", t(label))
                    .ghost()
                    .on_click(cx.listener(move |m, _, _, cx| {
                        m.result_view.hidden = if hidden {
                            std::sync::Weak::new()
                        } else {
                            m.review.as_ref().map(Arc::downgrade).unwrap_or_default()
                        };
                        cx.notify();
                    })),
            ));
        }
        strip.child(actions)
    }

    pub(super) fn result_errors(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(report) = &self.report else {
            return div();
        };
        let measure = list::Measure::new(window);
        let cache = &mut self.result_view.details;
        if cache
            .as_ref()
            .is_some_and(|(key, _)| !key.same_as(&measure))
        {
            *cache = None;
        }
        if cache.is_none() {
            let sizes = (0..report.failures.len() + report.batch_failures.len())
                .map(|index| {
                    let label = detail_text(report, index, self.retry.earlier);
                    let height = measure.height(self.detail_row(index, label, cx), window, cx);
                    gpui::size(
                        Pixels::ZERO,
                        size::UPDATE_AUX_ROW_H.max(height + spacing::SM),
                    )
                })
                .collect();
            self.result_view.details = Some((measure, Rc::new(sizes)));
        }
        let sizes = self.result_view.details.as_ref().unwrap().1.clone();
        let list = ui::virtual_list(
            cx.entity(),
            "update-errors",
            sizes.clone(),
            move |m, range, _, cx| {
                let report = m.report.as_ref().unwrap();
                range
                    .map(|index| {
                        let label = detail_text(report, index, m.retry.earlier);
                        let mut row = div()
                            .id(SharedString::from(format!("update-error-{index}")))
                            .debug_selector(move || format!("update-error-{index}"))
                            .role(Role::ListItem)
                            .aria_label(label.clone())
                            .flex()
                            .flex_col()
                            .justify_center()
                            .w_full()
                            .h(sizes[index].height)
                            .border_b_1()
                            .border_color(theme::tokens(cx).divider)
                            .child(m.detail_row(index, label, cx));
                        if index == m.result_view.current {
                            row = row.bg(theme::tokens(cx).selection);
                        }
                        row
                    })
                    .collect()
            },
        )
        .track_scroll(&self.errors_scroll)
        .size_full();
        list::list_region("update-errors-list", list, cx)
    }
}

pub(super) struct ResultView {
    toggle: FocusHandle,
    inventory_scroll: gpui::ScrollHandle,
    detail_scroll: gpui::ScrollHandle,
    current: usize,
    hidden: std::sync::Weak<Review>,
    details: Option<(list::Measure, list::Sizes)>,
}

impl ResultView {
    pub(super) fn invalidate_details(&mut self) {
        self.details = None;
    }
    pub(super) fn new(cx: &App) -> Self {
        Self {
            toggle: cx.focus_handle(),
            inventory_scroll: gpui::ScrollHandle::new(),
            detail_scroll: gpui::ScrollHandle::new(),
            current: 0,
            hidden: std::sync::Weak::new(),
            details: None,
        }
    }

    pub(super) fn body_scroll(&self, expanded: bool) -> &gpui::ScrollHandle {
        if expanded {
            &self.detail_scroll
        } else {
            &self.inventory_scroll
        }
    }
}

fn result_message(report: &Report, earlier: usize) -> SharedString {
    let mut summary = report.summary();
    summary.failed -= earlier;
    let action = t(match report.kind {
        Some(UpdateCenterJobKind::Apply) => u::writeAction,
        Some(UpdateCenterJobKind::ForceUpdate) => u::forceAction,
        Some(UpdateCenterJobKind::ForceMirror) => u::mirrorAction,
        Some(UpdateCenterJobKind::CleanupLeftovers) => u::cleanupAction,
        None => u::changesAction,
    });
    let status = t_with(
        match summary.status() {
            UpdateCenterJobStatus::Cancelled => u::applyCancelled,
            UpdateCenterJobStatus::Failed => u::applyFailed,
            UpdateCenterJobStatus::Partial => u::applyPartialFailure,
            _ => u::applySuccess,
        },
        &[("action", &action)],
    );
    let counts = t_with(
        u::writeCounts,
        &[
            ("succeeded", &report.succeeded.to_string()),
            ("failed", &summary.failed.to_string()),
            ("skipped", &report.skipped.to_string()),
        ],
    );
    let mut text = format!("{status} · {counts}");
    if earlier > 0 {
        text.push_str(" · ");
        text.push_str(&count(u::earlierFailures, earlier));
    }
    if report.cancelled || report.unstarted > 0 {
        text.push_str(" · ");
        text.push_str(&count(u::unstarted, report.unstarted));
    }
    if !report.batch_failures.is_empty() {
        text.push_str(" · ");
        text.push_str(&t(u::batchFailed));
    }
    text.into()
}

fn detail_text(report: &Report, index: usize, earlier: usize) -> SharedString {
    let (failure, label) = if let Some(f) = report.failures.get(index) {
        let label = item_label(f);
        if index >= report.failures.len() - earlier {
            (f, format!("{} · {label}", t(u::earlierFailure)).into())
        } else {
            (f, label)
        }
    } else {
        (
            &report.batch_failures[index - report.failures.len()],
            t(u::batchFailed),
        )
    };
    t_with(
        u::failureToast,
        &[("identifier", &label), ("error", &failure_message(failure))],
    )
}

fn item_label(failure: &SkillUpdateApplyFailure) -> SharedString {
    let action = failure_action(&failure.step);
    let id = &failure.identifier;
    if id.is_empty() || id == "batch" {
        return action;
    }
    format!("{action} · {id}").into()
}

impl Center {
    fn detail_row(&self, index: usize, label: SharedString, cx: &Context<Self>) -> Div {
        let body = detail_body(label, cx);
        match self.retry_controls(index, cx) {
            Some(controls) => stack().gap(spacing::XS).child(body).child(controls),
            None => body,
        }
    }
}

fn detail_body(label: SharedString, cx: &App) -> Div {
    div()
        .text_role(TextRole::Body)
        .text_color(theme::tokens(cx).danger)
        .w_full()
        .flex_shrink_0()
        .child(label)
}
