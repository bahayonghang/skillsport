//! 5-group frosted glass Review & Execute modal for Local Skill Audit
//! (SkillPort 2.11, SA-05).
//!
//! Uses `ui::Dialog` (with `dialog_glass_surface` / `dialog_surface` fallback,
//! `fixed_height()`, and `lock_while`) and internal cards styled with
//! `modal_card_surface()` + `Tokens::surface_hairline(dialog_ground())`.
//! Displays verbatim `simulate_batch_plan` net deltas, groups items into the 5
//! explicit safety buckets, transitions into an execution Result Phase with
//! TOCTOU `SkippedDrift` explanation and per-item Retry, and returns focus to
//! the trigger button upon closing.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    div, App, AppContext as _, Context, Div, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window,
};
use skillport_core::services::skill_audit::{
    AuditBatchPlan, AuditBatchPlanItem, AuditBatchResult, AuditExecutionItemResult,
    AuditExecutionStatus, AuditLinkType, AuditOptimizationAction,
};

use super::{
    muted,
    review_reasons::{blocked_reason_chip, execution_item_detail},
    row, spoken, stack,
};
use crate::{
    i18n::{keys::common, keys::skillAudit as k, t, t_with},
    models::skill_audit::{can_deduplicate_to_symlink, SkillAuditModel},
    theme::{
        self,
        tokens::{radius, size, skill_audit as geo, spacing},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{self, Badge, Button, Dialog, Icon, IconName, StatusChip, Tone},
    views::skill_audit::format::{
        format_bytes, format_count, format_signed_bytes, format_signed_count, ACTION_GROUP_ORDER,
    },
};

pub(super) const REVIEW_DIALOG_KEY: &str = "audit-review-dialog";

pub(super) fn action_group_selector(action: AuditOptimizationAction) -> &'static str {
    match action {
        AuditOptimizationAction::RepairBrokenLinkToCentral => "audit-review-group-repair",
        AuditOptimizationAction::UnlinkCentralBacked => "audit-review-group-unlink",
        AuditOptimizationAction::ArchiveAndRemove => "audit-review-group-archive",
        AuditOptimizationAction::DeduplicateToSymlink => "audit-review-group-dedup",
        AuditOptimizationAction::CleanBrokenLink => "audit-review-group-clean",
    }
}

pub(super) fn action_group_title(action: AuditOptimizationAction) -> SharedString {
    t(match action {
        AuditOptimizationAction::RepairBrokenLinkToCentral => k::actions::repairTitle,
        AuditOptimizationAction::UnlinkCentralBacked => k::actions::unlinkTitle,
        AuditOptimizationAction::ArchiveAndRemove => k::actions::archiveTitle,
        AuditOptimizationAction::DeduplicateToSymlink => k::actions::dedupTitle,
        AuditOptimizationAction::CleanBrokenLink => k::actions::cleanTitle,
    })
}

pub(super) fn action_short_label(action: AuditOptimizationAction) -> SharedString {
    t(match action {
        AuditOptimizationAction::RepairBrokenLinkToCentral => k::actions::repairShort,
        AuditOptimizationAction::UnlinkCentralBacked => k::actions::unlinkShort,
        AuditOptimizationAction::ArchiveAndRemove => k::actions::archiveShort,
        AuditOptimizationAction::DeduplicateToSymlink => k::actions::dedupShort,
        AuditOptimizationAction::CleanBrokenLink => k::actions::cleanShort,
    })
}

fn action_group_note(action: AuditOptimizationAction) -> SharedString {
    t(match action {
        AuditOptimizationAction::RepairBrokenLinkToCentral => k::actions::repairNote,
        AuditOptimizationAction::UnlinkCentralBacked => k::actions::unlinkNote,
        AuditOptimizationAction::ArchiveAndRemove => k::actions::archiveNote,
        AuditOptimizationAction::DeduplicateToSymlink => k::actions::dedupNote,
        AuditOptimizationAction::CleanBrokenLink => k::actions::cleanNote,
    })
}

fn action_group_tone(action: AuditOptimizationAction) -> Tone {
    match action {
        AuditOptimizationAction::RepairBrokenLinkToCentral => Tone::Info,
        AuditOptimizationAction::UnlinkCentralBacked => Tone::Neutral,
        AuditOptimizationAction::ArchiveAndRemove => Tone::Warning,
        AuditOptimizationAction::DeduplicateToSymlink => Tone::Success,
        AuditOptimizationAction::CleanBrokenLink => Tone::Danger,
    }
}

fn modal_card(cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    stack()
        .w_full()
        .p(spacing::MD)
        .gap(spacing::SM)
        .rounded(radius::WELL)
        .border_1()
        .border_color(tokens.surface_hairline(tokens.dialog_ground()))
        .bg(tokens.modal_card_surface())
        .shadow_none()
}

pub(super) fn open_review_dialog(
    model: Entity<SkillAuditModel>,
    window: &mut Window,
    cx: &mut App,
) {
    model.update(cx, |m, cx| m.clear_last_execution(cx));
    let locked = Rc::new(Cell::new(model.read(cx).is_executing()));
    let locked_for_view = locked.clone();
    let model_for_close = model.clone();
    let view = cx.new(|cx| ReviewDialogView::new(model, locked_for_view, window, cx));

    Dialog::new(REVIEW_DIALOG_KEY, t(k::review::title))
        .fixed_height()
        .width(geo::REVIEW_DIALOG_W)
        .max_height(geo::REVIEW_DIALOG_H)
        .lock_while(locked)
        .body(view)
        .on_close(move |_, cx| {
            model_for_close.update(cx, |m, cx| m.clear_last_execution(cx));
        })
        .open(window, cx);
}

struct ReviewDialogView {
    model: Entity<SkillAuditModel>,
    locked: Rc<Cell<bool>>,
    scroll: ScrollHandle,
    feedback: ui::ActionFeedback,
    reported_exec_gen: u64,
}

impl ReviewDialogView {
    fn new(
        model: Entity<SkillAuditModel>,
        locked: Rc<Cell<bool>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let initial_exec_gen = model.read(cx).exec_generation();
        cx.observe_in(&model, window, |this, model, window, cx| {
            let (busy, exec_gen, last_exec) = {
                let m = model.read(cx);
                (
                    m.is_executing(),
                    m.exec_generation(),
                    m.last_execution().cloned(),
                )
            };
            if this.locked.get() != busy {
                this.locked.set(busy);
                ui::notify_modal(window, cx);
            }
            match last_exec {
                Some(Ok(_)) => {
                    this.feedback.succeed();
                    this.reported_exec_gen = exec_gen;
                }
                Some(Err(err_msg)) if this.reported_exec_gen != exec_gen => {
                    this.reported_exec_gen = exec_gen;
                    let text = t_with(k::review::execFailed, &[("error", err_msg.as_str())]);
                    ui::report_failure(&mut this.feedback, text, window, cx);
                }
                None if !busy => {
                    this.feedback.reset();
                }
                _ => {}
            }
            cx.notify();
        })
        .detach();
        Self {
            model,
            locked,
            scroll: ScrollHandle::new(),
            feedback: ui::ActionFeedback::default(),
            reported_exec_gen: initial_exec_gen,
        }
    }

    fn render_preview(&self, plan: &AuditBatchPlan, cx: &Context<Self>) -> Div {
        let mut content = stack()
            .gap(spacing::MD)
            .child(self.preview_summary_card(plan, cx));

        for action in ACTION_GROUP_ORDER {
            let group_items: Vec<&AuditBatchPlanItem> = plan
                .items
                .iter()
                .filter(|item| item.action == action)
                .collect();
            if !group_items.is_empty() {
                content = content.child(self.preview_group_card(action, &group_items, cx));
            }
        }

        if !plan.blocked.is_empty() {
            content = content.child(self.preview_blocked_card(plan, cx));
        }

        content
    }

    fn preview_summary_card(&self, plan: &AuditBatchPlan, cx: &Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let net_disk = format_signed_bytes(plan.net_physical_disk_delta_bytes);
        let metrics = row()
            .flex_wrap()
            .gap(spacing::XL)
            .child(
                stack()
                    .gap(spacing::XS)
                    .child(muted(t(k::review::removedBytes), cx))
                    .child(
                        div()
                            .semibold()
                            .text_color(tokens.ink)
                            .child(format_bytes(plan.removed_mount_bytes)),
                    ),
            )
            .child(
                stack()
                    .gap(spacing::XS)
                    .child(muted(t(k::review::archiveAdded), cx))
                    .child(
                        div()
                            .semibold()
                            .text_color(tokens.ink)
                            .child(format!("+{}", format_bytes(plan.archive_added_bytes))),
                    ),
            )
            .child(
                stack()
                    .gap(spacing::XS)
                    .child(muted(t(k::review::netPhysical), cx))
                    .child(
                        spoken("audit-review-net-disk", Role::Label, net_disk.into())
                            .semibold()
                            .text_color(tokens.ink),
                    ),
            );

        let agent_deltas = (!plan.agent_catalog_deltas.is_empty()).then(|| {
            let rows = plan
                .agent_catalog_deltas
                .iter()
                .enumerate()
                .map(|(i, delta)| {
                    let signed = format_signed_count(delta.net_catalog_tokens_delta);
                    let summary = t_with(
                        k::review::agentDeltaRow,
                        &[
                            ("before", &format_count(delta.before_catalog_tokens)),
                            ("after", &format_count(delta.after_catalog_tokens)),
                            ("delta", &signed),
                        ],
                    );
                    let delta_color = if delta.net_catalog_tokens_delta > 0 {
                        tokens.warning_text
                    } else if delta.net_catalog_tokens_delta < 0 {
                        tokens.accent_text
                    } else {
                        tokens.muted
                    };
                    let risk_chip = if delta.before_truncation_risk && !delta.after_truncation_risk
                    {
                        Some(StatusChip::new(
                            Tone::Success,
                            t(k::review::truncationCleared),
                        ))
                    } else if !delta.before_truncation_risk && delta.after_truncation_risk {
                        Some(StatusChip::new(Tone::Danger, t(k::review::truncationAdded)))
                    } else {
                        None
                    };
                    row()
                        .debug_selector(move || format!("audit-review-agent-delta-{i}"))
                        .justify_between()
                        .flex_wrap()
                        .gap(spacing::SM)
                        .child(div().semibold().child(delta.display_name.clone()))
                        .child(
                            row().gap(spacing::SM).children(risk_chip).child(
                                div()
                                    .id(("audit-review-delta-val", i))
                                    .role(Role::Label)
                                    .aria_value(summary.clone())
                                    .text_role(TextRole::Meta)
                                    .semibold()
                                    .text_color(delta_color)
                                    .child(summary),
                            ),
                        )
                });
            stack()
                .debug_selector(|| "audit-review-agent-deltas".into())
                .pt(spacing::SM)
                .border_t_1()
                .border_color(tokens.divider)
                .gap(spacing::XS)
                .child(muted(t(k::review::agentCatalogTitle), cx))
                .children(rows)
        });

        modal_card(cx)
            .debug_selector(|| "audit-review-summary".into())
            .child(
                div()
                    .text_role(TextRole::Title)
                    .text_color(tokens.ink)
                    .child(t(k::review::summaryTitle)),
            )
            .child(metrics)
            .children(agent_deltas)
    }

    fn preview_group_card(
        &self,
        action: AuditOptimizationAction,
        items: &[&AuditBatchPlanItem],
        cx: &Context<Self>,
    ) -> Div {
        let tokens = theme::tokens(cx);
        let selector = action_group_selector(action);
        let report = self.model.read(cx).report().cloned();
        let executing = self.model.read(cx).is_executing();

        let header = row().justify_between().gap(spacing::SM).child(
            row()
                .gap(spacing::SM)
                .child(
                    div()
                        .semibold()
                        .text_color(tokens.ink)
                        .child(action_group_title(action)),
                )
                .child(Badge::count(items.len()).tone(action_group_tone(action))),
        );

        let rows = items.iter().enumerate().map(|(idx, item)| {
            let matching_skill = report
                .as_ref()
                .and_then(|rep| rep.skills.iter().find(|s| s.mount_key == item.mount_key));
            let can_toggle_dedup = matching_skill.is_some_and(|s| {
                s.link_type == AuditLinkType::Copy && can_deduplicate_to_symlink(s)
            });
            let default_is_unlink = matching_skill.is_some_and(|s| {
                s.central_backed
                    && s.central_content_matches == Some(true)
                    && !s.is_platform_leftover
            });
            let toggle_btn = can_toggle_dedup.then(|| {
                let mk = item.mount_key.clone();
                let next_action = if item.action == AuditOptimizationAction::DeduplicateToSymlink {
                    None
                } else {
                    Some(AuditOptimizationAction::DeduplicateToSymlink)
                };
                let label = t(if next_action.is_some() {
                    k::review::switchToDedup
                } else if default_is_unlink {
                    k::review::switchToUnlink
                } else {
                    k::review::switchToArchive
                });
                Button::new(("review-toggle-dedup", idx), label)
                    .ghost()
                    .disabled(executing)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.model
                            .update(cx, |m, cx| m.set_mount_action(&mk, next_action, cx));
                    }))
            });

            let agents_text = t_with(
                k::review::affectedAgentsLabel,
                &[("agents", &item.affected_agents.join(", "))],
            );
            let agent_badges = item
                .affected_agents
                .iter()
                .map(|a| Badge::new(a.clone()).tone(Tone::Neutral));

            stack()
                .pt(spacing::SM)
                .border_t_1()
                .border_color(tokens.divider)
                .gap(spacing::XS)
                .child(
                    row()
                        .justify_between()
                        .flex_wrap()
                        .gap(spacing::SM)
                        .child(
                            row()
                                .gap(spacing::SM)
                                .child(div().semibold().child(item.skill_name.clone()))
                                .child(muted(format_bytes(item.disk_bytes), cx)),
                        )
                        .children(toggle_btn),
                )
                .child(
                    div()
                        .text_role(TextRole::Code)
                        .text_color(tokens.muted)
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(item.path.clone()),
                )
                .child(
                    row()
                        .id(("review-agents", idx))
                        .role(Role::Label)
                        .aria_value(agents_text)
                        .flex_wrap()
                        .gap(spacing::XS)
                        .children(agent_badges),
                )
                .child(muted(item.reason.clone(), cx))
        });

        modal_card(cx)
            .debug_selector(move || selector.into())
            .child(header)
            .child(muted(action_group_note(action), cx))
            .children(rows)
    }

    fn preview_blocked_card(&self, plan: &AuditBatchPlan, cx: &Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let title = t_with(
            k::review::blockedTitle,
            &[("count", &plan.blocked.len().to_string())],
        );
        let rows = plan.blocked.iter().map(|b| {
            stack()
                .pt(spacing::XS)
                .border_t_1()
                .border_color(tokens.divider)
                .gap(spacing::XS)
                .child(
                    row()
                        .justify_between()
                        .child(div().semibold().child(b.slug.clone()))
                        .child(StatusChip::new(
                            Tone::Warning,
                            blocked_reason_chip(&b.reason_code),
                        )),
                )
                .child(muted(b.message.clone(), cx))
        });
        modal_card(cx)
            .debug_selector(|| "audit-review-blocked".into())
            .child(
                div()
                    .semibold()
                    .text_color(tokens.warning_text)
                    .child(title),
            )
            .children(rows)
    }

    fn render_results(&self, result: &AuditBatchResult, cx: &Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let counts_text = t_with(
            k::review::resultCounts,
            &[
                ("succeeded", &result.succeeded_count.to_string()),
                ("drifted", &result.skipped_drift_count.to_string()),
                ("blocked", &result.blocked_count.to_string()),
                ("failed", &result.failed_count.to_string()),
            ],
        );
        let summary_card = modal_card(cx)
            .debug_selector(|| "audit-review-result-summary".into())
            .child(
                div()
                    .text_role(TextRole::Title)
                    .text_color(tokens.ink)
                    .child(t(k::review::resultTitle)),
            )
            .child(
                spoken("audit-review-result-counts", Role::Label, counts_text)
                    .text_role(TextRole::Meta)
                    .text_color(tokens.muted),
            );

        let drift_callout = (result.skipped_drift_count > 0).then(|| {
            row()
                .debug_selector(|| "audit-review-drift-notice".into())
                .p(spacing::MD)
                .rounded(radius::WELL)
                .bg(tokens.warning_wash)
                .border_1()
                .border_color(tokens.surface_hairline(tokens.dialog_ground()))
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .size(size::ICON)
                        .text_color(tokens.warning_text),
                )
                .child(
                    spoken(
                        "audit-review-drift-text",
                        Role::Status,
                        t(k::review::driftNotice),
                    )
                    .flex_1()
                    .min_w_0()
                    .text_role(TextRole::Meta)
                    .text_color(tokens.warning_text),
                )
        });

        let rows = result
            .items
            .iter()
            .enumerate()
            .map(|(idx, item)| self.result_item_card(idx, item, cx));

        stack()
            .gap(spacing::MD)
            .child(summary_card)
            .children(drift_callout)
            .children(rows)
    }

    fn result_item_card(
        &self,
        idx: usize,
        item: &AuditExecutionItemResult,
        cx: &Context<Self>,
    ) -> Div {
        let tokens = theme::tokens(cx);
        let (status_tone, status_label) = match item.status {
            AuditExecutionStatus::Succeeded => (Tone::Success, t(k::review::statusSucceeded)),
            AuditExecutionStatus::SkippedDrift => (Tone::Warning, t(k::review::statusDrifted)),
            AuditExecutionStatus::Blocked => (Tone::Secondary, t(k::review::statusBlocked)),
            AuditExecutionStatus::Failed => (Tone::Danger, t(k::review::statusFailed)),
        };
        let can_retry = matches!(
            item.status,
            AuditExecutionStatus::SkippedDrift | AuditExecutionStatus::Failed
        );
        let model = self.model.read(cx);
        let busy = model.is_executing();
        let retrying_this = model.retrying_mount() == Some(item.mount_key.as_str());

        let retry_btn = can_retry.then(|| {
            let mk = item.mount_key.clone();
            let action = item.action;
            div()
                .debug_selector(move || format!("audit-review-retry-{idx}"))
                .child(
                    Button::new(("audit-review-retry-btn", idx), t(k::review::retryItem))
                        .icon(IconName::RefreshCw)
                        .loading(retrying_this)
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.model
                                .update(cx, |m, cx| m.retry_execution_item(mk.clone(), action, cx));
                        })),
                )
        });

        let agents = item
            .affected_agents
            .iter()
            .map(|a| Badge::new(a.clone()).tone(Tone::Neutral));
        let archive_note = item
            .archive_id
            .as_deref()
            .map(|id| t_with(k::review::archiveCreated, &[("id", id)]));

        modal_card(cx)
            .debug_selector(move || format!("audit-review-result-row-{idx}"))
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .gap(spacing::SM)
                    .child(
                        row()
                            .flex_wrap()
                            .gap(spacing::SM)
                            .child(div().semibold().child(item.slug.clone()))
                            .child(Badge::new(action_short_label(item.action)).tone(Tone::Neutral))
                            .child(StatusChip::new(status_tone, status_label)),
                    )
                    .children(retry_btn),
            )
            .child(
                div()
                    .text_role(TextRole::Code)
                    .text_color(tokens.muted)
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(item.path.clone()),
            )
            .child(row().flex_wrap().gap(spacing::XS).children(agents))
            .children(archive_note.map(|note| muted(note, cx)))
            .child(muted(execution_item_detail(item), cx))
    }
}

impl Render for ReviewDialogView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let model = self.model.read(cx);
        let executing = model.is_executing();
        let simulating = model.is_simulating();
        let last_exec = model.last_execution().cloned();
        let plan_opt = model.staged_plan().cloned();

        let (body, footer) = match last_exec {
            Some(Ok(result)) => {
                let body = self.render_results(&result, cx);
                let close = div().debug_selector(|| "audit-review-close".into()).child(
                    Button::new("audit-review-close-btn", t(k::review::close))
                        .primary()
                        .disabled(executing)
                        .on_click(|_, window, cx| {
                            ui::close_dialog(REVIEW_DIALOG_KEY, window, cx);
                        }),
                );
                (body, row().justify_end().child(close))
            }
            other => {
                let inline_err = self.feedback.error().cloned().or_else(|| match other {
                    Some(Err(err_msg)) => Some(t_with(
                        k::review::execFailed,
                        &[("error", err_msg.as_str())],
                    )),
                    _ => None,
                });
                let has_error = inline_err.is_some();
                let err_banner = inline_err.map(|text| {
                    row()
                        .debug_selector(|| "audit-review-exec-error".into())
                        .p(spacing::MD)
                        .rounded(radius::WELL)
                        .bg(tokens.danger_wash)
                        .border_1()
                        .border_color(tokens.surface_hairline(tokens.dialog_ground()))
                        .child(
                            Icon::new(IconName::TriangleAlert)
                                .size(size::ICON)
                                .text_color(tokens.danger),
                        )
                        .child(
                            spoken("audit-review-exec-error-text", Role::Status, text)
                                .flex_1()
                                .min_w_0()
                                .text_role(TextRole::Meta)
                                .text_color(tokens.danger),
                        )
                });

                let count = plan_opt.as_ref().map_or(0, |p| p.items.len());
                let preview = match &plan_opt {
                    Some(plan) => self.render_preview(plan, cx),
                    None => modal_card(cx).child(muted(t(k::empty::filteredTitle), cx)),
                };
                let body = stack().gap(spacing::MD).children(err_banner).child(preview);
                let cancel = div().debug_selector(|| "audit-review-cancel".into()).child(
                    Button::new("audit-review-cancel-btn", t(common::cancel))
                        .disabled(executing)
                        .on_click(|_, window, cx| {
                            ui::close_dialog(REVIEW_DIALOG_KEY, window, cx);
                        }),
                );
                let confirm_label = if executing {
                    t(k::review::executing)
                } else if has_error {
                    t(k::error::retry)
                } else {
                    t_with(k::review::confirm, &[("count", &count.to_string())])
                };
                let plan_for_exec = plan_opt.clone();
                let confirm = div()
                    .debug_selector(|| "audit-review-confirm".into())
                    .child(
                        Button::new("audit-review-confirm-btn", confirm_label)
                            .primary()
                            .loading(executing)
                            .disabled(executing || simulating || count == 0)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(plan) = plan_for_exec.clone() {
                                    this.feedback.begin();
                                    this.model.update(cx, |m, cx| m.execute_plan(plan, cx));
                                }
                            })),
                    );
                (
                    body,
                    row()
                        .justify_end()
                        .gap(spacing::SM)
                        .child(cancel)
                        .child(confirm),
                )
            }
        };

        stack()
            .size_full()
            .gap_0()
            .child(
                div()
                    .id("audit-review-scroll")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p(spacing::XL)
                    .child(body),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px(spacing::XL)
                    .py(spacing::LG)
                    .border_t_1()
                    .border_color(tokens.divider)
                    .child(footer),
            )
    }
}
