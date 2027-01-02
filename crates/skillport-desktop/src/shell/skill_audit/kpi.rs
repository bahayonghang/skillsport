//! Segmented KPI Strip (SA-04): one flat `card-bg` container split by 1 px
//! vertical `divider`s into 4 segments (`TextRole::Display` + `NORMAL (400)` + `tnum`).
//! Zero nested cards, zero shadows, zero subjective health scores.

use gpui::{
    div, App, Context, Div, InteractiveElement as _, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _,
};
use skillport_core::services::skill_audit::SkillAuditReport;

use super::{muted, spoken, stack, Page};
use crate::{
    i18n::{keys::skillAudit as k, t, t_with},
    theme::{
        self,
        tokens::{radius, size, skill_audit as geo, spacing},
        typography::{TextRole, TypographyExt as _},
    },
    ui::Skeleton,
    views::skill_audit::{
        format::{
            format_bytes, format_count, format_signed_bytes, format_signed_count,
            total_catalog_delta,
        },
        project_kpi_for_scope,
    },
};

fn segment_shell(
    id: &'static str,
    value_id: &'static str,
    label: SharedString,
    value: SharedString,
    accessible_value: SharedString,
    cx: &App,
) -> Div {
    let tokens = theme::tokens(cx);
    stack()
        .debug_selector(move || id.into())
        .flex_1()
        .min_w_0()
        .p(spacing::MD)
        .gap(spacing::XS)
        .child(muted(label.clone(), cx))
        .child(
            div()
                .id(value_id)
                .debug_selector(move || value_id.into())
                .role(Role::Label)
                .aria_value(accessible_value)
                .text_role(TextRole::Display)
                .regular()
                .text_color(tokens.ink)
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(value),
        )
}

fn vertical_divider(cx: &App) -> Div {
    div()
        .flex_shrink_0()
        .w(size::HAIRLINE)
        .bg(theme::tokens(cx).divider)
}

fn strip_frame(cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    div()
        .debug_selector(|| "audit-kpi-strip".into())
        .flex()
        .flex_row()
        .items_stretch()
        .w_full()
        .bg(tokens.card_bg)
        .border_1()
        .border_color(tokens.border)
        .rounded(radius::CARD)
        .shadow_none()
}

impl Page {
    /// Four-segment factual KPI strip (deduplicated disk, peak agent catalog +
    /// 4-group visibility distribution, flagged/optimizable mounts, budget/notices).
    pub(super) fn kpi_strip(&self, report: &SkillAuditReport, cx: &Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let kpi = project_kpi_for_scope(report, self.filter.agent_id.as_deref());

        // Segment 1: Deduplicated physical disk footprint
        let disk_str: SharedString = format_bytes(kpi.physical_disk_bytes).into();
        let disk_seg = segment_shell(
            "audit-kpi-disk",
            "audit-kpi-disk-val",
            t(k::kpi::physicalDisk),
            disk_str.clone(),
            disk_str,
            cx,
        )
        .child(muted(
            t_with(
                k::kpi::physicalDirs,
                &[("count", &format_count(kpi.unique_physical_skills as i64))],
            ),
            cx,
        ));

        // Segment 2: Highest-load Agent always-on catalog static estimate + 4-group visibility
        let peak_compact = t_with(
            k::tokenCompact,
            &[("count", &format_count(kpi.peak_catalog_tokens))],
        );
        let peak_accessible = t_with(
            k::tokenEstimateShort,
            &[("count", &format_count(kpi.peak_catalog_tokens))],
        );
        let peak_sub = match &kpi.peak_agent_label {
            Some(agent) => t_with(k::kpi::peakCatalogSub, &[("agent", agent.as_str())]),
            None => t(k::kpi::noAgents),
        };
        let vis_text = t_with(
            k::kpi::visibilitySummary,
            &[
                ("auto", &kpi.automatic_count.to_string()),
                ("name", &kpi.name_only_count.to_string()),
                ("manual", &kpi.manual_or_conditional_count.to_string()),
                ("disabled", &kpi.disabled_count.to_string()),
            ],
        );
        let catalog_label = t(if kpi.scoped_to_agent {
            k::kpi::agentCatalog
        } else {
            k::kpi::peakCatalog
        });
        let catalog_seg = segment_shell(
            "audit-kpi-catalog",
            "audit-kpi-catalog-val",
            catalog_label,
            peak_compact,
            peak_accessible,
            cx,
        )
        .child(muted(peak_sub, cx))
        .child(
            spoken("audit-kpi-visibility", Role::Label, vis_text)
                .text_role(TextRole::Meta)
                .text_color(tokens.muted),
        );

        // Segment 3: Flagged skills & optimizable mounts
        let issues_str: SharedString = format_count(kpi.skills_with_issues as i64).into();
        let issues_seg = segment_shell(
            "audit-kpi-issues",
            "audit-kpi-issues-val",
            t(k::kpi::flaggedSkills),
            issues_str.clone(),
            issues_str,
            cx,
        )
        .child(muted(
            t_with(
                k::kpi::optimizableMounts,
                &[("count", &format_count(kpi.optimizable_mounts as i64))],
            ),
            cx,
        ));

        // Segment 4: Live staged net physical & catalog delta when mounts are staged;
        // otherwise read-only static budget & scan notices summary.
        let model = self.model.read(cx);
        let staged_count = model.staged_count();
        let (budget_label, budget_val, budget_color, budget_sub) = if staged_count > 0 {
            if let Some(plan) = model.staged_plan() {
                let catalog_delta = total_catalog_delta(plan);
                let val = t_with(
                    k::kpi::stagedDeltaValue,
                    &[
                        (
                            "disk",
                            &format_signed_bytes(plan.net_physical_disk_delta_bytes),
                        ),
                        ("tokens", &format_signed_count(catalog_delta)),
                    ],
                );
                let color = if catalog_delta > 0 {
                    tokens.warning_text
                } else {
                    tokens.accent_text
                };
                let sub = t_with(
                    k::kpi::stagedDeltaSub,
                    &[
                        ("count", &staged_count.to_string()),
                        ("removed", &format_bytes(plan.removed_mount_bytes)),
                        ("archived", &format_bytes(plan.archive_added_bytes)),
                    ],
                );
                (t(k::kpi::stagedDeltaTitle), val, color, sub)
            } else {
                let val = t(k::kpi::budgetClean);
                let sub = t_with(
                    k::kpi::budgetSub,
                    &[
                        ("mounts", &format_count(kpi.unique_mounts as i64)),
                        ("warnings", &format_count(kpi.warnings_count as i64)),
                    ],
                );
                (t(k::kpi::budgetOverview), val, tokens.accent_text, sub)
            }
        } else {
            let val = if kpi.truncation_risk_agents > 0 {
                t_with(
                    k::kpi::budgetTruncation,
                    &[("count", &kpi.truncation_risk_agents.to_string())],
                )
            } else {
                t(k::kpi::budgetClean)
            };
            let color = if kpi.truncation_risk_agents > 0 {
                tokens.danger
            } else {
                tokens.accent_text
            };
            let sub = t_with(
                k::kpi::budgetSub,
                &[
                    ("mounts", &format_count(kpi.unique_mounts as i64)),
                    ("warnings", &format_count(kpi.warnings_count as i64)),
                ],
            );
            (t(k::kpi::budgetOverview), val, color, sub)
        };
        let budget_seg = stack()
            .debug_selector(|| "audit-kpi-budget".into())
            .flex_1()
            .min_w_0()
            .p(spacing::MD)
            .gap(spacing::XS)
            .child(muted(budget_label, cx))
            .child(
                spoken("audit-kpi-budget-val", Role::Label, budget_val)
                    .text_role(TextRole::Display)
                    .regular()
                    .text_color(budget_color)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis(),
            )
            .child(muted(budget_sub, cx));

        strip_frame(cx)
            .child(disk_seg)
            .child(vertical_divider(cx))
            .child(catalog_seg)
            .child(vertical_divider(cx))
            .child(issues_seg)
            .child(vertical_divider(cx))
            .child(budget_seg)
    }

    /// Stable 4-segment loading skeleton matching the final KPI strip layout.
    pub(super) fn kpi_skeleton(&self, cx: &Context<Self>) -> Div {
        let cell = || {
            stack()
                .flex_1()
                .min_w_0()
                .p(spacing::MD)
                .gap(spacing::SM)
                .child(Skeleton::new(geo::KPI_SUB_SKELETON_H).w(geo::KPI_VALUE_SKELETON_W))
                .child(Skeleton::new(geo::KPI_VALUE_SKELETON_H).w(geo::KPI_SUB_SKELETON_W))
                .child(Skeleton::new(geo::KPI_SUB_SKELETON_H).w(geo::KPI_SUB_SKELETON_W))
        };
        strip_frame(cx)
            .child(cell())
            .child(vertical_divider(cx))
            .child(cell())
            .child(vertical_divider(cx))
            .child(cell())
            .child(vertical_divider(cx))
            .child(cell())
    }
}
