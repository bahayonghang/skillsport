//! Agent Scope Strip (with `> 8 KB` host truncation risk badge), 6-issue
//! diagnostic filter bar, `30/60/90d` stale window toggle, read-only projects
//! switch, collapsible Global Instructions summary, and non-fatal warnings strip.

use gpui::{
    div, Context, Div, InteractiveElement as _, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _,
};
use skillport_core::services::skill_audit::{
    AuditAgentSummary, AuditIssueKind, BudgetTier, SkillAuditReport,
};

use super::{muted, row, spoken, stack, Page};
use crate::{
    i18n::{keys::skillAudit as k, t, t_with},
    theme::{
        self,
        tokens::{radius, size, skill_audit as geo, spacing},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{self, Button, Checkbox, Icon, IconName, Segmented, Skeleton, StatusChip, Tone},
    views::skill_audit::{
        format::{format_bytes, format_count, global_instructions_totals},
        issue_count_for, scoped_skill_count, ALL_ISSUE_KINDS,
    },
};

fn issue_selector(kind: AuditIssueKind) -> &'static str {
    match kind {
        AuditIssueKind::Stale => "audit-issue-stale",
        AuditIssueKind::HeavyCatalog => "audit-issue-heavy-catalog",
        AuditIssueKind::HeavyBody => "audit-issue-heavy-body",
        AuditIssueKind::HeavyDisk => "audit-issue-heavy-disk",
        AuditIssueKind::DuplicateOrShadow => "audit-issue-duplicate",
        AuditIssueKind::BrokenOrLeftover => "audit-issue-broken",
    }
}

fn issue_filter_label(kind: AuditIssueKind, count: usize) -> SharedString {
    let key = match kind {
        AuditIssueKind::Stale => k::filters::stale,
        AuditIssueKind::HeavyCatalog => k::filters::heavyCatalog,
        AuditIssueKind::HeavyBody => k::filters::heavyBody,
        AuditIssueKind::HeavyDisk => k::filters::heavyDisk,
        AuditIssueKind::DuplicateOrShadow => k::filters::duplicateOrShadow,
        AuditIssueKind::BrokenOrLeftover => k::filters::brokenOrLeftover,
    };
    t_with(key, &[("count", &count.to_string())])
}

fn agent_budget_tone(agent: &AuditAgentSummary) -> Option<Tone> {
    if agent.host_truncation_risk || agent.budget_tier == BudgetTier::Danger {
        Some(Tone::Danger)
    } else if agent.budget_tier == BudgetTier::Warning {
        Some(Tone::Warning)
    } else {
        None
    }
}

impl Page {
    pub(super) fn filter_section(&self, report: &SkillAuditReport, cx: &Context<Self>) -> Div {
        stack()
            .gap(spacing::MD)
            .child(self.agent_scope_strip(report, cx))
            .child(self.diagnostic_filter_bar(report, cx))
    }

    fn agent_scope_strip(&self, report: &SkillAuditReport, cx: &Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let selected_agent = self.filter.agent_id.as_deref();
        let all_label = t_with(
            k::scope::allAgents,
            &[("count", &report.skills.len().to_string())],
        );
        let all_btn = Button::new("audit-agent-all-btn", all_label).on_click(cx.listener(
            |page, _, _, cx| {
                if page.filter.agent_id.take().is_some() {
                    page.reproject(cx);
                }
            },
        ));
        let all_pill =
            div()
                .debug_selector(|| "audit-agent-all".into())
                .child(if selected_agent.is_none() {
                    all_btn.primary()
                } else {
                    all_btn.ghost()
                });

        let agent_pills = report.agents.iter().enumerate().map(|(idx, agent)| {
            let is_selected = selected_agent == Some(agent.agent_id.as_str());
            let agent_id = agent.agent_id.clone();
            let selector = format!("audit-agent-{}", agent.agent_id);
            let tokens_str = format_count(agent.catalog_tokens_estimate);
            let label = t_with(
                k::scope::agentPill,
                &[
                    ("name", agent.display_name.as_str()),
                    ("tokens", tokens_str.as_str()),
                ],
            );
            let vis_breakdown = t_with(
                k::kpi::visibilitySummary,
                &[
                    ("auto", &agent.automatic_count.to_string()),
                    ("name", &agent.name_only_count.to_string()),
                    ("manual", &agent.manual_or_conditional_count.to_string()),
                    ("disabled", &agent.disabled_count.to_string()),
                ],
            );
            let pill_aria = t_with(
                k::scope::agentPillAria,
                &[
                    ("name", agent.display_name.as_str()),
                    ("tokens", tokens_str.as_str()),
                    ("visibility", vis_breakdown.as_ref()),
                ],
            );
            let pill_tip = t_with(
                k::scope::agentPillTooltip,
                &[
                    ("name", agent.display_name.as_str()),
                    ("count", &agent.skill_count.to_string()),
                    ("tokens", tokens_str.as_str()),
                    ("visibility", vis_breakdown.as_ref()),
                ],
            );
            let dot = agent_budget_tone(agent).map(|tone| {
                let color = match tone {
                    Tone::Danger => tokens.danger,
                    Tone::Warning => tokens.warning_text,
                    _ => tokens.accent,
                };
                div().size(size::STATUS_DOT).rounded(radius::PILL).bg(color)
            });
            let mut btn = Button::new(("audit-agent-btn", idx), label)
                .accessible_name(pill_aria)
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.filter.agent_id = Some(agent_id.clone());
                    page.reproject(cx);
                }));
            if !is_selected {
                if let Some(dot) = dot {
                    btn = btn.leading(dot);
                }
            }
            let btn = if is_selected {
                btn.primary()
            } else {
                btn.ghost()
            };

            let truncation = agent.host_truncation_risk.then(|| {
                let badge_sel = format!("audit-truncation-{}", agent.agent_id);
                let tip = t_with(
                    k::scope::truncationTooltip,
                    &[
                        ("bytes", &format_bytes(agent.estimated_catalog_bytes)),
                        (
                            "limit",
                            &format_bytes(agent.host_catalog_byte_limit.unwrap_or(8_000)),
                        ),
                        ("included", &agent.included_count.unwrap_or(0).to_string()),
                    ],
                );
                ui::with_tooltip(
                    ("audit-trunc-tip", idx),
                    tip,
                    div()
                        .debug_selector(move || badge_sel.clone())
                        .child(StatusChip::new(Tone::Danger, t(k::scope::truncationBadge))),
                )
            });

            row()
                .flex_wrap()
                .gap(spacing::XS)
                .child(
                    div()
                        .debug_selector(move || selector.clone())
                        .child(ui::with_tooltip(("audit-agent-tip", idx), pill_tip, btn)),
                )
                .children(truncation)
        });

        row()
            .debug_selector(|| "audit-agent-strip".into())
            .flex_wrap()
            .gap(spacing::SM)
            .child(all_pill)
            .children(agent_pills)
    }

    fn diagnostic_filter_bar(&self, report: &SkillAuditReport, cx: &Context<Self>) -> Div {
        let active_agent = self.filter.agent_id.as_deref();
        let scoped_total = scoped_skill_count(report, active_agent);
        let all_issues_btn = Button::new(
            "audit-issue-all-btn",
            t_with(
                k::filters::allIssues,
                &[("count", &scoped_total.to_string())],
            ),
        )
        .on_click(cx.listener(|page, _, _, cx| {
            if page.filter.issue.take().is_some() {
                page.reproject(cx);
            }
        }));
        let all_issues = div().debug_selector(|| "audit-issue-all".into()).child(
            if self.filter.issue.is_none() {
                all_issues_btn.primary()
            } else {
                all_issues_btn.ghost()
            },
        );

        let issue_pills = ALL_ISSUE_KINDS.iter().enumerate().map(|(idx, &kind)| {
            let count = issue_count_for(report, active_agent, kind);
            let selected = self.filter.issue == Some(kind);
            let selector = issue_selector(kind);
            let btn = Button::new(("audit-issue-btn", idx), issue_filter_label(kind, count))
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.filter.issue = if page.filter.issue == Some(kind) {
                        None
                    } else {
                        Some(kind)
                    };
                    page.reproject(cx);
                }));
            div()
                .debug_selector(move || selector.into())
                .child(if selected { btn.primary() } else { btn.ghost() })
        });

        let model = self.model.read(cx);
        let days_idx = match model.unused_days() {
            60 => 1,
            90 => 2,
            _ => 0,
        };
        let include_projects = model.include_projects();
        let busy = model.is_refreshing();
        let page_entity = cx.entity();
        let unused_days = Segmented::new("audit-unused-days", t(k::filters::unusedDaysLabel))
            .items([
                t(k::filters::days30),
                t(k::filters::days60),
                t(k::filters::days90),
            ])
            .selected(days_idx)
            .disabled(busy)
            .on_change(move |i, _, cx| {
                let days = [30, 60, 90][i];
                page_entity.update(cx, |page, cx| {
                    page.model.update(cx, |m, cx| m.set_unused_days(days, cx));
                });
            });

        let model_for_projects = self.model.clone();
        let projects_toggle = div()
            .debug_selector(|| "audit-include-projects".into())
            .child(
                Checkbox::new("audit-include-projects-cb", include_projects)
                    .label(t(k::filters::includeProjects))
                    .disabled(busy)
                    .on_change(move |checked, _, cx| {
                        model_for_projects.update(cx, |m, cx| m.set_include_projects(checked, cx));
                    }),
            );

        let search = div()
            .debug_selector(|| "audit-search".into())
            .min_w(geo::SEARCH_MIN_W)
            .max_w(geo::SEARCH_MAX_W)
            .flex_1()
            .child(ui::search_input("audit-search-input", &self.search_input));

        let count_note = muted(
            t_with(
                k::filters::showingCount,
                &[
                    ("count", &format_count(self.rows.len() as i64)),
                    ("total", &format_count(report.skills.len() as i64)),
                ],
            ),
            cx,
        );

        stack()
            .gap(spacing::SM)
            .child(
                row()
                    .flex_wrap()
                    .gap(spacing::XS)
                    .child(all_issues)
                    .children(issue_pills),
            )
            .child(
                row()
                    .flex_wrap()
                    .justify_between()
                    .gap(spacing::MD)
                    .child(
                        row()
                            .flex_wrap()
                            .gap(spacing::MD)
                            .child(unused_days)
                            .child(projects_toggle),
                    )
                    .child(row().gap(spacing::MD).child(count_note).child(search)),
            )
    }

    pub(super) fn warnings_strip(
        &self,
        report: &SkillAuditReport,
        cx: &Context<Self>,
    ) -> Option<Div> {
        if report.warnings.is_empty() {
            return None;
        }
        let tokens = theme::tokens(cx);
        let detail = report
            .warnings
            .iter()
            .take(3)
            .map(|w| format!("{}: {}", w.source, w.message))
            .collect::<Vec<_>>()
            .join(" · ");
        let text = t_with(
            k::warnings::banner,
            &[
                ("count", &report.warnings.len().to_string()),
                ("detail", detail.as_str()),
            ],
        );
        Some(
            row()
                .debug_selector(|| "audit-warnings-strip".into())
                .px(spacing::MD)
                .py(spacing::SM)
                .rounded(radius::WELL)
                .bg(tokens.warning_wash)
                .border_1()
                .border_color(tokens.border)
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .size(size::ICON)
                        .text_color(tokens.warning_text),
                )
                .child(
                    spoken("audit-warnings-text", Role::Status, text)
                        .flex_1()
                        .min_w_0()
                        .text_role(TextRole::Meta)
                        .text_color(tokens.warning_text),
                ),
        )
    }

    pub(super) fn global_instructions_bar(
        &self,
        report: &SkillAuditReport,
        cx: &Context<Self>,
    ) -> Div {
        let tokens = theme::tokens(cx);
        let (count, bytes, tok) = global_instructions_totals(&report.global_instructions);
        let summary = if count == 0 {
            t(k::instructions::none)
        } else {
            t_with(
                k::instructions::summary,
                &[
                    ("count", &count.to_string()),
                    ("bytes", &format_bytes(bytes)),
                    ("tokens", &format_count(tok)),
                ],
            )
        };
        let expanded = self.instructions_expanded;
        let chevron = if expanded {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let toggle_label = t(if expanded {
            k::instructions::collapse
        } else {
            k::instructions::expand
        });

        let header = div()
            .id("audit-global-instructions-toggle")
            .debug_selector(|| "audit-global-instructions-toggle".into())
            .role(Role::Button)
            .aria_label(toggle_label)
            .aria_expanded(expanded)
            .focusable()
            .tab_stop(true)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(spacing::SM)
            .px(spacing::MD)
            .py(spacing::SM)
            .rounded(radius::WELL)
            .hover(move |s| s.bg(tokens.hover))
            .focus_visible(move |s| s.shadow(ui::ring(tokens.accent)))
            .on_click(cx.listener(|page, _, _, cx| {
                page.instructions_expanded = !page.instructions_expanded;
                cx.notify();
            }))
            .child(
                row()
                    .flex_1()
                    .child(Icon::new(chevron).size(size::ICON).text_color(tokens.muted))
                    .child(
                        div()
                            .text_role(TextRole::Meta)
                            .text_color(tokens.ink)
                            .child(summary),
                    ),
            )
            .child(muted(t(k::staticEstimateBadge), cx));

        let body = expanded.then(|| {
            let items = report
                .global_instructions
                .iter()
                .enumerate()
                .map(|(i, inst)| {
                    let meta = format!(
                        "{} · {} · {}",
                        format_bytes(inst.bytes),
                        t_with(
                            k::instructions::lines,
                            &[("count", &format_count(inst.lines as i64))]
                        ),
                        super::token_est_label(inst.static_tokens_estimate),
                    );
                    row()
                        .debug_selector(move || format!("audit-global-instruction-{i}"))
                        .justify_between()
                        .flex_wrap()
                        .px(spacing::MD)
                        .py(spacing::XS)
                        .border_t_1()
                        .border_color(tokens.divider)
                        .child(
                            row()
                                .flex_1()
                                .gap(spacing::SM)
                                .child(div().semibold().child(inst.label.clone()))
                                .child(
                                    div()
                                        .text_role(TextRole::Code)
                                        .text_color(tokens.muted)
                                        .truncate()
                                        .child(inst.path.clone()),
                                ),
                        )
                        .child(
                            row()
                                .gap(spacing::SM)
                                .children(inst.heavy_instruction.then(|| {
                                    StatusChip::new(Tone::Warning, t(k::instructions::heavy))
                                }))
                                .child(muted(meta, cx)),
                        )
                });
            stack()
                .debug_selector(|| "audit-global-instructions-body".into())
                .gap_0()
                .children(items)
        });

        stack()
            .debug_selector(|| "audit-global-instructions".into())
            .gap_0()
            .bg(tokens.card_bg)
            .border_1()
            .border_color(tokens.border)
            .rounded(radius::CARD)
            .shadow_none()
            .child(header)
            .children(body)
    }

    pub(super) fn filters_skeleton(&self, cx: &Context<Self>) -> Div {
        let _ = cx;
        row().flex_wrap().gap(spacing::SM).children(
            (0..5).map(|_| Skeleton::new(geo::FILTER_SKELETON_H).w(geo::FILTER_SKELETON_W)),
        )
    }
}
