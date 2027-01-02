//! Skill Audit Inspector panel (SA-04): three-tier static breakdown,
//! five-state visibility + source, ownership & write guard, mounted / shared
//! agents & shadowing relationships, triggered diagnostic reasons, and Top 5
//! largest files.

use gpui::{
    div, App, ClipboardItem, Context, Div, InteractiveElement as _, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _,
};
use skillport_core::services::skill_audit::{
    AuditOptimizationAction, AuditSkillItem, SkillOwnership, UsageCoverage,
};

use super::{
    card,
    columns::{mount_badge_label, mount_badge_tone, write_block_reason_label},
    issue_name, issue_tone, muted, row, spoken, stack, token_est_label, visibility_label,
    visibility_tone, Page,
};
use crate::{
    i18n::{keys::skillAudit as k, t, t_with},
    models::skill_audit::{can_deduplicate_to_symlink, is_item_writable},
    theme::{
        self,
        tokens::{radius, skill_audit as geo, spacing},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{self, Badge, Button, IconName, KubaiIcon, Skeleton, StatusChip, Toast, Tone},
    views::skill_audit::{
        compare_issue_priority,
        format::{format_bytes, format_count},
        primary_mount_badge,
        prompt::{build_optimization_prompt, is_prompt_eligible},
    },
};

fn section_heading(title: SharedString, cx: &App) -> Div {
    div()
        .text_role(TextRole::Title)
        .text_color(theme::tokens(cx).ink)
        .child(title)
}

fn fact_row(label: SharedString, value: SharedString, cx: &App) -> Div {
    row()
        .justify_between()
        .flex_wrap()
        .gap(spacing::SM)
        .child(muted(label, cx))
        .child(
            div()
                .text_role(TextRole::Meta)
                .text_color(theme::tokens(cx).ink)
                .child(value),
        )
}

fn code_fact(label: SharedString, value: &str, cx: &App) -> Div {
    stack().gap(spacing::XS).child(muted(label, cx)).child(
        div()
            .text_role(TextRole::Code)
            .text_color(theme::tokens(cx).ink)
            .overflow_hidden()
            .text_ellipsis()
            .child(value.to_owned()),
    )
}

fn ownership_label(ownership: SkillOwnership) -> SharedString {
    t(match ownership {
        SkillOwnership::ManagedCentral => k::ownership::managedCentral,
        SkillOwnership::ManagedLocal => k::ownership::managedLocal,
        SkillOwnership::SkillsCliManaged => k::ownership::skillsCliManaged,
        SkillOwnership::ReadOnlyPlugin => k::ownership::readOnlyPlugin,
        SkillOwnership::ParentAlias => k::ownership::parentAlias,
        SkillOwnership::Unknown => k::ownership::unknown,
    })
}

fn usage_coverage_text(item: &AuditSkillItem) -> SharedString {
    match item.usage_coverage {
        UsageCoverage::Available => t_with(
            k::inspector::usageAvailable,
            &[("calls", &format_count(item.call_count.unwrap_or(0)))],
        ),
        UsageCoverage::Unavailable => t(k::inspector::usageUnavailable),
        UsageCoverage::Ambiguous => t(k::inspector::usageAmbiguous),
    }
}

impl Page {
    pub(super) fn inspector_loading_card(&self, cx: &Context<Self>) -> Div {
        card(cx)
            .debug_selector(|| "audit-inspector".into())
            .child(Skeleton::new(geo::INSPECTOR_SKELETON_H))
    }

    pub(super) fn inspector_panel(&self, narrow: bool, cx: &Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let back_button = narrow.then(|| {
            div()
                .debug_selector(|| "audit-inspector-close".into())
                .child(
                    Button::new("audit-inspector-close-btn", t(k::inspector::backToList))
                        .ghost()
                        .icon(IconName::ArrowLeft)
                        .track_focus(&self.close_inspector_focus)
                        .on_click(cx.listener(|page, _, w, cx| {
                            page.close_narrow_inspector(w, cx);
                        })),
                )
        });

        let header = row().justify_between().children(back_button).child(
            div()
                .flex_1()
                .min_w_0()
                .child(section_heading(t(k::inspector::title), cx)),
        );

        let Some(item) = self.selected_item() else {
            return card(cx)
                .debug_selector(|| "audit-inspector".into())
                .child(header)
                .child(muted(t(k::inspector::selectPrompt), cx));
        };

        let title_block = stack()
            .gap(spacing::XS)
            .child(
                spoken(
                    "audit-inspector-skill",
                    Role::Label,
                    item.name.clone().into(),
                )
                .text_role(TextRole::Title)
                .text_color(tokens.ink),
            )
            .child(
                row()
                    .flex_wrap()
                    .gap(spacing::XS)
                    .child(Badge::new(item.agent_label.clone()).tone(Tone::Info))
                    .child(
                        Badge::new(visibility_label(item.visibility))
                            .tone(visibility_tone(item.visibility)),
                    )
                    .child(
                        Badge::new(mount_badge_label(primary_mount_badge(item)))
                            .tone(mount_badge_tone(primary_mount_badge(item))),
                    ),
            );

        let body = stack()
            .gap(spacing::LG)
            .child(title_block)
            .children(self.inspector_actions(item, cx))
            .child(self.inspector_tiers(item, cx))
            .child(self.inspector_visibility(item, cx))
            .child(self.inspector_mounts(item, cx))
            .child(self.inspector_issues(item, cx))
            .child(self.inspector_top_files(item, cx));

        let scroll = div()
            .id("audit-inspector-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.inspector_scroll)
            .child(body);

        card(cx)
            .debug_selector(|| "audit-inspector".into())
            .child(header)
            .child(scroll)
    }

    fn inspector_tiers(&self, item: &AuditSkillItem, cx: &App) -> Div {
        let tokens = theme::tokens(cx);
        let body_text = match item.body_tokens {
            Some(tok) => t_with(
                k::inspector::bodyValue,
                &[
                    ("tokens", &format_count(tok)),
                    ("lines", &format_count(item.body_lines as i64)),
                ],
            ),
            None => t(k::unused::unavailable),
        };
        let disk_text = t_with(
            k::inspector::diskValue,
            &[
                ("bytes", &format_bytes(item.disk_bytes)),
                ("files", &format_count(item.file_count as i64)),
            ],
        );

        stack()
            .debug_selector(|| "audit-inspector-tiers".into())
            .pt(spacing::SM)
            .border_t_1()
            .border_color(tokens.divider)
            .gap(spacing::XS)
            .child(section_heading(t(k::inspector::tiersTitle), cx))
            .child(fact_row(
                t(k::inspector::effectiveCatalog),
                token_est_label(item.effective_catalog_tokens),
                cx,
            ))
            .children(
                item.raw_catalog_tokens
                    .map(|raw| fact_row(t(k::inspector::rawCatalog), token_est_label(raw), cx)),
            )
            .child(fact_row(t(k::inspector::bodyLabel), body_text, cx))
            .child(fact_row(t(k::inspector::diskLabel), disk_text, cx))
            .children(item.disk_truncated.then(|| {
                div()
                    .text_role(TextRole::Meta)
                    .text_color(tokens.warning_text)
                    .child(t(k::inspector::diskTruncated))
            }))
            .child(muted(t(k::staticEstimateNote), cx))
    }

    fn inspector_visibility(&self, item: &AuditSkillItem, cx: &App) -> Div {
        let tokens = theme::tokens(cx);
        stack()
            .debug_selector(|| "audit-inspector-visibility".into())
            .pt(spacing::SM)
            .border_t_1()
            .border_color(tokens.divider)
            .gap(spacing::XS)
            .child(section_heading(t(k::inspector::visibilityTitle), cx))
            .child(fact_row(
                t(k::inspector::visibilityState),
                visibility_label(item.visibility),
                cx,
            ))
            .child(fact_row(
                t(k::inspector::visibilitySource),
                item.visibility_source.clone().into(),
                cx,
            ))
            .child(fact_row(
                t(k::inspector::ownership),
                ownership_label(item.ownership),
                cx,
            ))
            .children(item.write_block_reason.as_deref().map(|_| {
                let localized = write_block_reason_label(item);
                row()
                    .justify_between()
                    .flex_wrap()
                    .gap(spacing::SM)
                    .child(muted(t(k::inspector::readOnlyReason), cx))
                    .child(
                        spoken("audit-inspector-block-reason", Role::Label, localized)
                            .text_role(TextRole::Meta)
                            .text_color(tokens.warning_text),
                    )
            }))
            .child(fact_row(
                t(k::inspector::usageCoverage),
                usage_coverage_text(item),
                cx,
            ))
    }

    fn inspector_mounts(&self, item: &AuditSkillItem, cx: &App) -> Div {
        let tokens = theme::tokens(cx);
        let agent_badges = item
            .affected_agents
            .iter()
            .map(|a| Badge::new(a.clone()).tone(Tone::Neutral));
        stack()
            .debug_selector(|| "audit-inspector-mounts".into())
            .pt(spacing::SM)
            .border_t_1()
            .border_color(tokens.divider)
            .gap(spacing::XS)
            .child(section_heading(t(k::inspector::mountsTitle), cx))
            .child(
                stack()
                    .gap(spacing::XS)
                    .child(muted(t(k::inspector::affectedAgents), cx))
                    .child(row().flex_wrap().gap(spacing::XS).children(agent_badges)),
            )
            .child(code_fact(t(k::inspector::mountPath), &item.path, cx))
            .children(
                item.physical_key
                    .as_deref()
                    .map(|p| code_fact(t(k::inspector::physicalPath), p, cx)),
            )
            .children(
                item.symlink_target
                    .as_deref()
                    .map(|p| code_fact(t(k::inspector::symlinkTarget), p, cx)),
            )
            .children(item.shadowed_by.as_deref().map(|winner| {
                stack()
                    .gap(spacing::XS)
                    .child(
                        div()
                            .text_role(TextRole::Meta)
                            .text_color(tokens.warning_text)
                            .child(t(k::inspector::shadowedBy)),
                    )
                    .child(
                        div()
                            .text_role(TextRole::Code)
                            .text_color(tokens.ink)
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(winner.to_owned()),
                    )
            }))
            .children((!item.shadows.is_empty()).then(|| {
                stack()
                    .gap(spacing::XS)
                    .child(muted(t(k::inspector::shadows), cx))
                    .children(item.shadows.iter().map(|s| {
                        div()
                            .text_role(TextRole::Code)
                            .text_color(tokens.muted)
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(s.clone())
                    }))
            }))
            .children(item.repairable_central_uid.as_deref().map(|uid| {
                row()
                    .justify_between()
                    .gap(spacing::SM)
                    .child(StatusChip::new(
                        Tone::Info,
                        t(k::inspector::repairableCentral),
                    ))
                    .child(
                        div()
                            .text_role(TextRole::Code)
                            .text_color(tokens.muted)
                            .child(uid.to_owned()),
                    )
            }))
    }

    fn inspector_issues(&self, item: &AuditSkillItem, cx: &App) -> Div {
        let tokens = theme::tokens(cx);
        let mut sorted_issues = item.issues.clone();
        sorted_issues.sort_by(|a, b| compare_issue_priority(*a, *b));

        let mut section = stack()
            .debug_selector(|| "audit-inspector-issues".into())
            .pt(spacing::SM)
            .border_t_1()
            .border_color(tokens.divider)
            .gap(spacing::XS)
            .child(section_heading(t(k::inspector::issuesTitle), cx));

        if sorted_issues.is_empty() {
            return section.child(muted(t(k::inspector::noIssues), cx));
        }
        section = section.child(
            row().flex_wrap().gap(spacing::XS).children(
                sorted_issues
                    .into_iter()
                    .map(|kind| StatusChip::new(issue_tone(kind), issue_name(kind))),
            ),
        );
        section.children(item.issue_details.iter().map(|detail| {
            div()
                .text_role(TextRole::Meta)
                .text_color(tokens.ink)
                .child(detail.clone())
        }))
    }

    fn inspector_top_files(&self, item: &AuditSkillItem, cx: &App) -> Div {
        let tokens = theme::tokens(cx);
        let section = stack()
            .debug_selector(|| "audit-inspector-top-files".into())
            .pt(spacing::SM)
            .border_t_1()
            .border_color(tokens.divider)
            .gap(spacing::XS)
            .child(section_heading(t(k::inspector::topFilesTitle), cx));

        if item.top_files.is_empty() {
            return section.child(muted(t(k::inspector::noTopFiles), cx));
        }
        let max_bytes = item
            .top_files
            .iter()
            .map(|f| f.bytes)
            .max()
            .unwrap_or(1)
            .max(1);
        let track_bg = tokens.pressed.over(tokens.chart_canvas());
        section.children(item.top_files.iter().take(5).map(|file| {
            let ratio = (file.bytes as f32 / max_bytes as f32).clamp(0.0, 1.0);
            stack()
                .gap(spacing::XS)
                .child(
                    row()
                        .justify_between()
                        .gap(spacing::SM)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_role(TextRole::Code)
                                .text_color(tokens.ink)
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(file.rel_path.clone()),
                        )
                        .child(muted(format_bytes(file.bytes), cx)),
                )
                .child(
                    div()
                        .w_full()
                        .h(geo::FILE_BAR_H)
                        .rounded(radius::PILL)
                        .overflow_hidden()
                        .bg(track_bg)
                        .child(
                            div()
                                .h_full()
                                .min_w(geo::FILE_BAR_MIN_W)
                                .w(gpui::relative(ratio))
                                .rounded(radius::PILL)
                                .bg(tokens.accent),
                        ),
                )
        }))
    }

    pub(super) fn inspector_actions(
        &self,
        item: &AuditSkillItem,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let tokens = theme::tokens(cx);
        let model = self.model.read(cx);
        let writable = is_item_writable(item);
        let staged = model.is_mount_staged(&item.mount_key);
        let is_dedup_override = model.staged_requested_action(&item.mount_key)
            == Some(AuditOptimizationAction::DeduplicateToSymlink);
        let can_dedup = can_deduplicate_to_symlink(item);
        let show_prompt = is_prompt_eligible(item);

        let mk_stage = item.mount_key.clone();
        let dk_stage = item.display_key.clone();
        let stage_el = if writable {
            let label = t(if staged {
                k::staging::unstageAction
            } else {
                k::staging::stageAction
            });
            let mut btn = Button::new("audit-inspector-stage-btn", label)
                .icon(if staged {
                    IconName::Minus
                } else {
                    IconName::Plus
                })
                .on_click(cx.listener(move |page, _, window, cx| {
                    page.model.update(cx, |m, cx| {
                        m.toggle_stage_mount(&mk_stage, Some(dk_stage.clone()), cx)
                    });
                    page.sync_toast_offset(window, cx);
                }));
            if !staged {
                btn = btn.primary();
            }
            div()
                .debug_selector(|| "audit-inspector-stage".into())
                .child(btn)
        } else {
            let reason = write_block_reason_label(item);
            let aria = t_with(
                k::staging::disabledRow,
                &[("name", item.name.as_str()), ("reason", reason.as_ref())],
            );
            let btn = Button::new("audit-inspector-stage-btn", t(k::staging::stageAction))
                .disabled(true)
                .accessible_name(aria);
            div()
                .debug_selector(|| "audit-inspector-stage".into())
                .child(ui::with_tooltip("audit-inspector-stage-tip", reason, btn))
        };

        let dedup_el = can_dedup.then(|| {
            let mk_dedup = item.mount_key.clone();
            let next_action = if is_dedup_override {
                None
            } else {
                Some(AuditOptimizationAction::DeduplicateToSymlink)
            };
            let label = t(if is_dedup_override {
                k::staging::defaultAction
            } else {
                k::staging::dedupAction
            });
            div()
                .debug_selector(|| "audit-inspector-dedup".into())
                .child(
                    Button::new("audit-inspector-dedup-btn", label)
                        .ghost()
                        .on_click(cx.listener(move |page, _, window, cx| {
                            page.model
                                .update(cx, |m, cx| m.set_mount_action(&mk_dedup, next_action, cx));
                            page.sync_toast_offset(window, cx);
                        })),
                )
        });

        let prompt_el = show_prompt.then(|| {
            let copied = self.copied_prompt_key.as_deref() == Some(item.display_key.as_str());
            let item_clone = item.clone();
            let label = t(if copied {
                k::prompt::copiedButton
            } else {
                k::prompt::copyButton
            });
            let glyph = if copied {
                KubaiIcon::Check
            } else {
                KubaiIcon::Copy
            };
            div()
                .debug_selector(|| "audit-inspector-copy-prompt".into())
                .child(
                    Button::new("audit-inspector-copy-prompt-btn", label)
                        .icon(glyph)
                        .on_click(cx.listener(move |page, _, window, cx| {
                            let home = skillport_core::paths::resolve_home_dir();
                            let prompt = build_optimization_prompt(&item_clone, Some(&home));
                            cx.write_to_clipboard(ClipboardItem::new_string(prompt));
                            page.copied_prompt_key = Some(item_clone.display_key.clone());
                            Toast::success(t(k::prompt::copiedToast)).push(window, cx);
                            cx.notify();
                        })),
                )
        });

        Some(
            stack()
                .debug_selector(|| "audit-inspector-actions".into())
                .pt(spacing::SM)
                .border_t_1()
                .border_color(tokens.divider)
                .gap(spacing::SM)
                .child(section_heading(t(k::prompt::actionsTitle), cx))
                .child(
                    row()
                        .flex_wrap()
                        .gap(spacing::SM)
                        .child(stage_el)
                        .children(dedup_el)
                        .children(prompt_el),
                ),
        )
    }
}
