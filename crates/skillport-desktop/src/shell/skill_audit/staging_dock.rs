//! Floating Layer 4 Staging Dock for Local Skill Audit (SkillPort 2.11, SA-05).
//!
//! Reuses [`ui::BulkDockFrame::standalone`] so surface coverage, 1 px specular
//! top highlight, concentric `radius::DIALOG`, `Role::Toolbar`, `occlude()`,
//! bottom scroll clearance, and toast lift stay aligned with Central / Platform /
//! Projects (`DESIGN.md` Layer 4). All delta numbers come verbatim from
//! `skillport_core::services::skill_audit::simulate_batch_plan` (`TKR-15`).

use std::collections::BTreeSet;

use gpui::{
    canvas, div, App, Context, InteractiveElement as _, ParentElement as _, Pixels, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window,
};
use skillport_core::services::skill_audit::AuditBatchPlan;

use super::{muted, review_dialog, row, spoken, stack, Page};
use crate::{
    i18n::{keys::skillAudit as k, t, t_with},
    theme::{
        self,
        tokens::{size, spacing},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{self, Badge, BulkDockFrame, Button, IconName, Tone},
    views::skill_audit::format::{format_bytes, format_signed_bytes, format_signed_count},
};

fn shared_agents_union(plan: &AuditBatchPlan) -> Vec<String> {
    let mut shared = BTreeSet::new();
    for item in &plan.items {
        if item.affected_agents.len() > 1 {
            for ag in &item.affected_agents {
                shared.insert(ag.clone());
            }
        }
    }
    shared.into_iter().collect()
}

fn format_catalog_delta_summary(plan: &AuditBatchPlan) -> SharedString {
    if plan.agent_catalog_deltas.is_empty() {
        return t(k::dock::catalogUnchanged);
    }
    let parts: Vec<String> = plan
        .agent_catalog_deltas
        .iter()
        .map(|d| {
            format!(
                "{} {}",
                d.display_name,
                format_signed_count(d.net_catalog_tokens_delta)
            )
        })
        .collect();
    t_with(k::dock::catalogSummary, &[("agents", &parts.join(", "))])
}

impl Page {
    pub(super) fn dock_visible(&self, cx: &App) -> bool {
        let model = self.model.read(cx);
        model.is_local() && self.snapshot.is_some() && model.staged_count() > 0
    }

    pub(super) fn dock_clearance(&self, cx: &App) -> Pixels {
        if self.dock_visible(cx) {
            self.dock_measured.max(size::BULK_DOCK_CLEARANCE)
        } else {
            Pixels::ZERO
        }
    }

    /// Active StagingDock toast lift so bottom-right toasts float above the dock.
    pub(in crate::shell) fn toast_bottom_offset(&self, cx: &App) -> Pixels {
        if self.dock_visible(cx) {
            (self.dock_clearance(cx) - spacing::LG).max(Pixels::ZERO)
        } else {
            Pixels::ZERO
        }
    }

    pub(super) fn sync_toast_offset(&self, window: &mut Window, cx: &mut App) {
        ui::set_toast_bottom_offset(self.toast_bottom_offset(cx), window, cx);
    }

    fn set_dock_measured(&mut self, needed: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        if !self.dock_visible(cx) {
            self.dock_measured = Pixels::ZERO;
        } else if self.dock_measured != needed {
            self.dock_measured = needed;
            self.sync_toast_offset(window, cx);
            cx.notify();
        }
    }

    pub(super) fn staging_dock(&self, cx: &Context<Self>) -> Option<BulkDockFrame> {
        if !self.dock_visible(cx) {
            return None;
        }
        let tokens = theme::tokens(cx);
        let model = self.model.read(cx);
        let staged_count = model.staged_count();
        let outside = model.outside_filter_count(&self.rows);
        let plan = model.staged_plan()?;
        let executing = model.is_executing();
        let simulating = model.is_simulating();

        let count_text = if outside > 0 {
            t_with(
                k::dock::stagedWithOutside,
                &[
                    ("count", &staged_count.to_string()),
                    ("outside", &outside.to_string()),
                ],
            )
        } else {
            t_with(
                k::dock::stagedCount,
                &[("count", &staged_count.to_string())],
            )
        };

        let disk_text = t_with(
            k::dock::diskSummary,
            &[
                ("removed", &format_bytes(plan.removed_mount_bytes)),
                ("archived", &format_bytes(plan.archive_added_bytes)),
                (
                    "net",
                    &format_signed_bytes(plan.net_physical_disk_delta_bytes),
                ),
            ],
        );
        let catalog_text = format_catalog_delta_summary(plan);
        let has_positive_catalog = plan
            .agent_catalog_deltas
            .iter()
            .any(|d| d.net_catalog_tokens_delta > 0);
        let combined_deltas: SharedString = format!("{disk_text} · {catalog_text}").into();

        let shared_agents = shared_agents_union(plan);
        let dock_aria: SharedString = format!("{} · {}", t(k::dock::ariaLabel), count_text).into();

        let measured = self.dock_measured;
        let weak = cx.weak_entity();
        let measure = canvas(
            move |bounds, window, cx| {
                let needed = size::bulk_dock_clearance(bounds.size.height);
                if needed != measured {
                    window.defer(cx, move |window, cx| {
                        weak.update(cx, |page, cx| page.set_dock_measured(needed, window, cx))
                            .ok();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();

        let clear = Button::new("audit-clear-staged", t(k::dock::clear))
            .ghost()
            .icon(IconName::Close)
            .disabled(executing)
            .on_click(cx.listener(|page, _, window, cx| {
                page.model.update(cx, |m, cx| m.clear_staged(cx));
                page.dock_measured = Pixels::ZERO;
                page.sync_toast_offset(window, cx);
                cx.notify();
            }));

        let mut dock = BulkDockFrame::standalone("audit", dock_aria, clear)
            .measure(measure)
            .count(count_text);

        if !shared_agents.is_empty() {
            let shared_text = t_with(
                k::dock::sharedAgents,
                &[("agents", &shared_agents.join(", "))],
            );
            dock = dock.action(
                "shared",
                spoken("audit-bulk-shared-label", Role::Label, shared_text.clone())
                    .child(Badge::new(shared_text).tone(Tone::Info)),
            );
        }

        let delta_block = stack()
            .max_w_full()
            .gap_0()
            .child(muted(disk_text, cx).max_w_full())
            .child(
                div()
                    .max_w_full()
                    .text_role(TextRole::Meta)
                    .semibold()
                    .text_color(if has_positive_catalog {
                        tokens.warning_text
                    } else {
                        tokens.ink
                    })
                    .child(catalog_text),
            );
        let deltas_el = row()
            .id("audit-bulk-deltas-value")
            .max_w_full()
            .role(Role::Label)
            .aria_value(combined_deltas)
            .child(delta_block);

        let review_btn = Button::new("audit-review-execute", t(k::dock::reviewAndExecute))
            .primary()
            .track_focus(&self.review_trigger_focus)
            .loading(executing || simulating)
            .disabled(executing || simulating || plan.items.is_empty())
            .on_click(cx.listener(|page, _, window, cx| {
                page.review_trigger_focus.focus(window, cx);
                review_dialog::open_review_dialog(page.model.clone(), window, cx);
            }));

        Some(
            dock.action("deltas", deltas_el)
                .divider()
                .action("review", review_btn),
        )
    }
}
