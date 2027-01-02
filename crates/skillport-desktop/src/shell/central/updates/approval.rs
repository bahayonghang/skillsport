mod rows;

use super::identity;
use super::*;
use crate::theme::tokens::radius;
use crate::ui::{Icon, KubaiIcon, StatusChip, Tone};
use crate::views::central::updates::decision_count;
use rows::ApprovalRow;
use skillport_core::services::central_updates::inventory::SkillUpdateDecisions;
use u::approval as ap;

impl Center {
    pub(super) fn approval_frame(&self, r: &Review, d: &Draft, cx: &Context<Self>) -> BodyFrame {
        if self.pane == Pane::Clear {
            return self.clear_confirmation_frame(cx);
        }
        match self.pane {
            Pane::Cleanup => {
                let Ok(plan) = d.decisions(r, true) else {
                    return BodyFrame::scrollable(stack());
                };
                self.cleanup_approval_frame(plan, cx)
            }
            Pane::Force => self.force_approval_frame(r, d, cx),
            Pane::Mirror => {
                let Some(plan) = &self.mirror else {
                    return BodyFrame::scrollable(stack());
                };
                self.mirror_approval_frame(plan, cx)
            }
            _ => {
                let Ok(plan) = d.decisions(r, false) else {
                    return BodyFrame::scrollable(stack());
                };
                self.apply_approval_frame(r, plan, cx)
            }
        }
    }

    fn clear_confirmation_frame(&self, cx: &App) -> BodyFrame {
        let tokens = theme::tokens(cx);
        let card = identity::modal_card(cx)
            .debug_selector(|| "update-approval-body".into())
            .max_w(size::UPDATE_CLEAR_CARD_MAX_W)
            .p(spacing::XL)
            .gap(spacing::MD)
            .child(
                line()
                    .gap(spacing::MD)
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .justify_center()
                            .size(size::CONTROL_H)
                            .rounded(radius::WELL)
                            .bg(tokens.danger_wash)
                            .child(
                                Icon::new(KubaiIcon::Trash)
                                    .size(size::ICON)
                                    .text_color(tokens.danger),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_role(TextRole::Title)
                            .text_color(tokens.ink)
                            .child(t(ap::clearTitle)),
                    ),
            )
            .child(
                div()
                    .text_role(TextRole::Body)
                    .text_color(tokens.ink)
                    .child(t(u::clearInventory)),
            )
            .child(
                line()
                    .w_full()
                    .p(spacing::MD)
                    .rounded(radius::WELL)
                    .bg(tokens.info_wash)
                    .border_1()
                    .border_color(tokens.surface_hairline(tokens.dialog_ground()))
                    .child(
                        Icon::new(KubaiIcon::Info)
                            .size(size::ICON)
                            .text_color(tokens.info_text),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_role(TextRole::Meta)
                            .text_color(tokens.info_text)
                            .child(t(ap::clearHint)),
                    ),
            );
        BodyFrame {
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
                .py(spacing::LG)
                .child(card)
                .into_any_element(),
        }
    }

    fn apply_approval_frame(
        &self,
        r: &Review,
        plan: SkillUpdateDecisions,
        cx: &Context<Self>,
    ) -> BodyFrame {
        let tokens = theme::tokens(cx);
        let total = decision_count(&plan);
        let updates_n = plan.updates.len();
        let additions_n = plan
            .import_additions
            .iter()
            .map(|g| g.selections.len())
            .sum::<usize>()
            + plan.skip_additions.len()
            + plan.unskip_additions.len();
        let deletes_n = plan.delete_missing.len();
        let removals_n = deletes_n + plan.keep_missing.len();
        let duplicates_n: usize = plan
            .remove_platform_duplicates
            .iter()
            .map(|g| g.paths.len())
            .sum();
        let leftovers_n: usize = plan
            .remove_deleted_platform_copies
            .iter()
            .map(|g| g.paths.len())
            .sum();
        let has_danger = deletes_n > 0 || duplicates_n > 0 || leftovers_n > 0;
        let has_keep = !plan.keep_missing.is_empty();

        let (lead_icon, lead_color, status_chip) = if has_danger {
            (
                KubaiIcon::OctagonAlert,
                tokens.danger,
                StatusChip::new(Tone::Danger, t(ap::dangerBadge)),
            )
        } else if has_keep {
            (
                KubaiIcon::TriangleAlert,
                tokens.warning_text,
                StatusChip::new(Tone::Warning, t(ap::cautionBadge)),
            )
        } else {
            (
                KubaiIcon::CircleArrowUp,
                tokens.accent_text,
                StatusChip::new(Tone::Success, t(ap::safeBadge)),
            )
        };

        let metrics = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .w_full()
            .gap(spacing::MD)
            .pt(spacing::SM)
            .border_t_1()
            .border_color(tokens.divider)
            .child(identity::metric_cell(
                t(ap::metricUpdates),
                updates_n,
                KubaiIcon::CircleArrowUp,
                tokens.accent_text,
                false,
                cx,
            ))
            .child(identity::metric_cell(
                t(ap::metricAdditions),
                additions_n,
                KubaiIcon::Download,
                tokens.info_text,
                true,
                cx,
            ))
            .child(identity::metric_cell(
                t(ap::metricRemovals),
                removals_n,
                KubaiIcon::TriangleAlert,
                if deletes_n > 0 {
                    tokens.danger
                } else {
                    tokens.warning_text
                },
                true,
                cx,
            ))
            .child(identity::metric_cell(
                t(ap::metricDuplicates),
                duplicates_n,
                KubaiIcon::Trash,
                tokens.danger,
                true,
                cx,
            ))
            .child(identity::metric_cell(
                t(ap::metricLeftovers),
                leftovers_n,
                KubaiIcon::BrushCleaning,
                tokens.danger,
                true,
                cx,
            ));

        let mut summary_card = identity::modal_card(cx)
            .debug_selector(|| "update-approval-body".into())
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
                            .child(Icon::new(lead_icon).size(size::ICON).text_color(lead_color))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_role(TextRole::Title)
                                    .text_color(tokens.ink)
                                    .child(t_with(
                                        c::repositorySyncSummaryActions,
                                        &[
                                            ("total", &total.to_string()),
                                            ("deleting", &deletes_n.to_string()),
                                        ],
                                    )),
                            ),
                    )
                    .child(status_chip),
            )
            .child(metrics);

        if has_keep {
            summary_card = summary_card.child(
                line()
                    .w_full()
                    .p(spacing::SM)
                    .rounded(radius::WELL)
                    .bg(tokens.warning_wash)
                    .child(
                        Icon::new(KubaiIcon::TriangleAlert)
                            .size(size::ICON)
                            .text_color(tokens.warning_text),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_role(TextRole::Meta)
                            .text_color(tokens.warning_text)
                            .child(t(u::keepAndDetach)),
                    ),
            );
        }

        let rows = self.build_plan_rows(r, plan, cx);
        self.build_approval_frame(summary_card, rows, cx)
    }

    fn cleanup_approval_frame(&self, plan: SkillUpdateDecisions, cx: &Context<Self>) -> BodyFrame {
        let tokens = theme::tokens(cx);
        let total = decision_count(&plan);
        let summary_card = identity::modal_card(cx)
            .debug_selector(|| "update-approval-body".into())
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
                            .child(
                                Icon::new(KubaiIcon::BrushCleaning)
                                    .size(size::ICON)
                                    .text_color(tokens.danger),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_role(TextRole::Title)
                                    .text_color(tokens.ink)
                                    .child(count(
                                        u::deletedPlatformCopies::cleanupAllConfirm,
                                        total,
                                    )),
                            ),
                    )
                    .child(StatusChip::new(Tone::Danger, t(ap::dangerBadge))),
            );
        let rows = self.build_cleanup_rows(plan, cx);
        self.build_approval_frame(summary_card, rows, cx)
    }

    fn force_approval_frame(&self, r: &Review, d: &Draft, cx: &Context<Self>) -> BodyFrame {
        let tokens = theme::tokens(cx);
        let summary_card = identity::modal_card(cx)
            .debug_selector(|| "update-approval-body".into())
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
                            .child(
                                Icon::new(KubaiIcon::TriangleAlert)
                                    .size(size::ICON)
                                    .text_color(tokens.warning_text),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_role(TextRole::Title)
                                    .text_color(tokens.ink)
                                    .child(count(u::forceUpdateConfirm, d.updates.len())),
                            ),
                    )
                    .child(StatusChip::new(Tone::Warning, t(ap::cautionBadge))),
            );

        let rows = self.build_force_rows(r, d);
        self.build_approval_frame(summary_card, rows, cx)
    }

    fn mirror_approval_frame(&self, plan: &MirrorPlan, cx: &Context<Self>) -> BodyFrame {
        let tokens = theme::tokens(cx);
        let (rows, copies) = self.build_mirror_rows(plan, cx);

        let summary_card = identity::modal_card(cx)
            .debug_selector(|| "update-approval-body".into())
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
                            .child(
                                Icon::new(KubaiIcon::OctagonAlert)
                                    .size(size::ICON)
                                    .text_color(tokens.danger),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_role(TextRole::Title)
                                    .text_color(tokens.ink)
                                    .child(t_with(
                                        u::mirrorPlan,
                                        &[
                                            ("updates", &plan.updates().len().to_string()),
                                            ("additions", &plan.additions().len().to_string()),
                                            ("deletes", &plan.deletions().len().to_string()),
                                            ("copies", &copies.to_string()),
                                        ],
                                    )),
                            ),
                    )
                    .child(StatusChip::new(Tone::Danger, t(ap::dangerBadge))),
            )
            .child(note(plan.repositories().collect::<Vec<_>>().join(", "), cx).truncate());

        self.build_approval_frame(summary_card, rows, cx)
    }

    fn build_approval_frame(
        &self,
        summary_card: Div,
        rows: Vec<ApprovalRow>,
        cx: &Context<Self>,
    ) -> BodyFrame {
        let count_n = rows.len();
        let mut top = vec![summary_card.into_any_element()];
        if count_n == 0 {
            return BodyFrame {
                top,
                middle: div().flex_1().min_h_0().into_any_element(),
            };
        }
        top.push(
            div()
                .text_role(TextRole::Meta)
                .semibold()
                .text_color(theme::tokens(cx).muted)
                .child(count(ap::changesHeading, count_n))
                .into_any_element(),
        );
        let height = list::preview_row_height();
        let sizes = ui::FixedRows::new(height).sizes(count_n);
        let rows = Rc::new(rows);
        let vlist = ui::virtual_list(
            cx.entity(),
            "removal-review",
            sizes,
            move |_, range, _, cx| {
                let tokens = theme::tokens(cx);
                range
                    .map(|i| {
                        let row = &rows[i];
                        let selector = row.selector.clone();
                        let title_color = if row.danger_title {
                            tokens.danger
                        } else {
                            tokens.ink
                        };
                        let mut first_line = line()
                            .w_full()
                            .gap(spacing::SM)
                            .child(identity::action_badge(
                                row.badge_label.clone(),
                                row.badge_tone,
                            ))
                            .child(
                                ui::with_tooltip(
                                    ("review-title", i),
                                    row.title.clone(),
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_role(TextRole::Body)
                                        .semibold()
                                        .text_color(title_color)
                                        .child(row.title.clone()),
                                )
                                .min_w_0()
                                .overflow_hidden(),
                            );
                        if let Some((agent_id, agent_name)) = &row.agent {
                            first_line = first_line.child(identity::platform_pill(
                                agent_id,
                                agent_name.clone(),
                                cx,
                            ));
                        }
                        let mut item = stack()
                            .debug_selector(move || selector.clone())
                            .justify_center()
                            .gap(spacing::XS)
                            .h(height)
                            .border_b_1()
                            .border_color(tokens.divider)
                            .child(first_line);
                        if !row.detail.is_empty() {
                            let detail_text = div()
                                .truncate()
                                .text_role(if row.detail_mono {
                                    TextRole::Code
                                } else {
                                    TextRole::Meta
                                })
                                .text_color(tokens.muted)
                                .child(row.detail.clone());
                            item = item.child(ui::with_tooltip(
                                ("review-path", i),
                                row.detail.clone(),
                                detail_text,
                            ));
                        }
                        item
                    })
                    .collect()
            },
        )
        .track_scroll(&self.review_scroll)
        .size_full();
        BodyFrame {
            top,
            middle: list::list_region("approval-review-list", vlist, cx).into_any_element(),
        }
    }
}
