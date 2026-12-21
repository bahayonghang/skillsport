//! Pinned fixed-height action bar for the Update Center dialog.
//!
//! Footer content is derived solely from runtime state (`busy`, `reset`,
//! `check`, `confirm`, `queued`, active `pane`, and `review`/`draft`), never
//! from the entry point that opened the dialog. Every pane exposes at most one
//! primary decision action; while the commit lock is active, only `update-stop`
//! for a running update job stays enabled.

use super::*;
use crate::models::central::progress::{Family, Status};
use crate::views::central::updates::{decision_count, mirror_request};
use skillport_core::services::central_updates::inventory::SkillRefreshScopeKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PrimaryKind {
    None,
    Primary,
    Destructive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FooterKind {
    Hidden,
    Progress,
    Reset,
    Check,
    Confirm,
    Edit,
    Approval,
    Inventory,
}

impl FooterKind {
    #[cfg(test)]
    fn max_primary_actions(self) -> usize {
        match self {
            Self::Hidden | Self::Progress | Self::Edit => 0,
            Self::Reset | Self::Check | Self::Confirm | Self::Approval | Self::Inventory => 1,
        }
    }
}

pub(super) fn can_clear_inventory(
    opener: &Opener,
    scope: &SkillRefreshScope,
    review: &Review,
) -> bool {
    opener.agents.is_empty() && scope.kind != SkillRefreshScopeKind::Platform && !review.repository
}

pub(super) fn approval_primary_kind(pane: Pane, review: &Review, draft: &Draft) -> PrimaryKind {
    match pane {
        Pane::Clear | Pane::Cleanup | Pane::Force | Pane::Mirror => PrimaryKind::Destructive,
        Pane::Apply => match draft.decisions(review, false) {
            Ok(plan)
                if !plan.delete_missing.is_empty()
                    || !plan.remove_deleted_platform_copies.is_empty()
                    || !plan.remove_platform_duplicates.is_empty() =>
            {
                PrimaryKind::Destructive
            }
            Ok(_) => PrimaryKind::Primary,
            Err(_) => PrimaryKind::Destructive,
        },
        Pane::List | Pane::Edit(_) => PrimaryKind::None,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_footer_kind(
    busy: bool,
    has_active_update_job: bool,
    has_reset: bool,
    check: bool,
    terminal_summary: bool,
    has_review_and_draft: bool,
    confirm: bool,
    active_tab_len: usize,
    pane: Pane,
) -> FooterKind {
    if busy {
        return if has_active_update_job {
            FooterKind::Progress
        } else {
            FooterKind::Hidden
        };
    }
    if has_reset {
        return FooterKind::Reset;
    }
    if check {
        return FooterKind::Check;
    }
    if terminal_summary || !has_review_and_draft {
        return FooterKind::Hidden;
    }
    if confirm {
        return if active_tab_len > 0 {
            FooterKind::Confirm
        } else {
            FooterKind::Hidden
        };
    }
    match pane {
        Pane::Edit(_) => FooterKind::Edit,
        Pane::List => FooterKind::Inventory,
        Pane::Apply | Pane::Force | Pane::Mirror | Pane::Cleanup | Pane::Clear => {
            FooterKind::Approval
        }
    }
}

fn action_bar_shell(left: Option<Div>, right: Div, cx: &App) -> gpui::AnyElement {
    let mut bar = div()
        .debug_selector(|| "update-action-bar".into())
        .flex()
        .flex_row()
        .flex_wrap()
        .flex_shrink_0()
        .items_center()
        .gap(spacing::SM)
        .min_h(size::UPDATE_ACTION_BAR_H)
        .w_full()
        .min_w_0()
        .px(spacing::XL)
        .py(spacing::MD)
        .border_t_1()
        .border_color(theme::tokens(cx).divider);
    bar = if let Some(left) = left {
        bar.justify_between().child(left).child(right.ml_auto())
    } else {
        bar.justify_end().child(right)
    };
    bar.into_any_element()
}

impl Center {
    pub(super) fn footer(&self, cx: &Context<Self>) -> Option<gpui::AnyElement> {
        let task = self.central.read(cx).tasks().job(Family::Update);
        let terminal_summary = (self.confirm || !self.opener.agents.is_empty())
            && self.report.is_some()
            && self.review.is_some();
        let active_tab_len = self.review.as_ref().map_or(0, |r| r.count(self.tab));
        let kind = resolve_footer_kind(
            self.busy,
            task.status.active(),
            self.reset.is_some(),
            self.check,
            terminal_summary,
            self.review.is_some() && self.draft.is_some(),
            self.confirm,
            active_tab_len,
            self.pane,
        );
        match kind {
            FooterKind::Hidden => None,
            FooterKind::Progress => Some(self.progress_footer(task.status, cx)),
            FooterKind::Reset => self.reset.as_ref().map(|form| self.reset_footer(form, cx)),
            FooterKind::Check => Some(self.check_footer(cx)),
            FooterKind::Confirm => {
                let (review, draft) = (self.review.as_ref()?, self.draft.as_ref()?);
                Some(self.confirm_footer(review, draft, cx))
            }
            FooterKind::Edit => Some(self.edit_footer(cx)),
            FooterKind::Approval => {
                let (review, draft) = (self.review.as_ref()?, self.draft.as_ref()?);
                Some(self.approval_footer(review, draft, cx))
            }
            FooterKind::Inventory => {
                let (review, draft) = (self.review.as_ref()?, self.draft.as_ref()?);
                Some(self.inventory_footer(review, draft, cx))
            }
        }
    }

    fn toggle_selection(&self, n: usize, len: usize, cx: &Context<Self>) -> Div {
        tagged(
            "toggle-selection",
            Button::new(
                "toggle-selection",
                t(if n == len {
                    u::deselectAll
                } else {
                    u::selectAll
                }),
            )
            .disabled(self.is_locked())
            .on_click(cx.listener(move |m, _, _, cx| {
                if m.is_locked() {
                    return;
                }
                if let (Some(review), Some(d)) = (&m.review, &mut m.draft) {
                    if n == len {
                        d.updates.clear();
                    } else {
                        d.updates = review
                            .data
                            .updatable
                            .iter()
                            .map(|s| s.state.skill_id.clone())
                            .collect();
                    }
                }
                cx.notify();
            })),
        )
    }

    fn progress_footer(&self, status: Status, cx: &Context<Self>) -> gpui::AnyElement {
        let label = t(if status == Status::Cancelling {
            u::cancellingExecution
        } else {
            u::cancelExecution
        });
        let right = line().child(tagged(
            "update-stop",
            Button::new("update-stop", label)
                .disabled(status != Status::Running)
                .on_click(cx.listener(|m, _, _, cx| {
                    m.central
                        .update(cx, |model, cx| model.cancel_job(Family::Update, cx))
                })),
        ));
        action_bar_shell(None, right, cx)
    }

    fn reset_footer(&self, form: &reset::Preview, cx: &Context<Self>) -> gpui::AnyElement {
        let locked = self.is_locked();
        let n = form.preview_count();
        let right = line()
            .flex_wrap()
            .justify_end()
            .child(tagged(
                "cancel-reset",
                Button::new("cancel-reset", t(keys::common::cancel))
                    .disabled(locked)
                    .on_click(cx.listener(|m, _, w, cx| {
                        if m.is_locked() {
                            return;
                        }
                        m.reset = None;
                        m.error = None;
                        m.focus.focus(w, cx);
                        cx.notify();
                    })),
            ))
            .child(tagged(
                "confirm-reset",
                Button::new("confirm-reset", count(u::resetUnknownSourceConfirm, n))
                    .disabled(locked || n == 0)
                    .destructive()
                    .on_click(cx.listener(|m, _, w, cx| {
                        if m.is_locked() {
                            return;
                        }
                        if let Some(command) = m.reset.as_ref().map(reset::Preview::command) {
                            m.run(command, w, cx);
                        }
                    })),
            ));
        action_bar_shell(None, right, cx)
    }

    fn check_footer(&self, cx: &Context<Self>) -> gpui::AnyElement {
        let locked = self.is_locked();
        let ready =
            self.preference.read(cx).load().is_ready() && !self.preference.read(cx).saving_mode();
        let inner = line()
            .debug_selector(|| "check-form-footer".into())
            .flex_wrap()
            .justify_between()
            .gap(spacing::MD)
            .w_full()
            .child(div().flex_1().min_w_0().child(note(t(mode::note), cx)))
            .child(
                div()
                    .flex_shrink_0()
                    .ml_auto()
                    .debug_selector(|| "update-check".into())
                    .child(
                        Button::new("update-check", t(mode::confirm))
                            .primary()
                            .disabled(locked || !ready)
                            .on_click(cx.listener(|m, _, w, cx| m.run(Command::Refresh, w, cx))),
                    ),
            );
        div()
            .debug_selector(|| "update-action-bar".into())
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .min_h(size::UPDATE_ACTION_BAR_H)
            .w_full()
            .min_w_0()
            .px(spacing::XL)
            .py(spacing::MD)
            .border_t_1()
            .border_color(theme::tokens(cx).divider)
            .child(inner)
            .into_any_element()
    }

    fn confirm_footer(&self, review: &Review, d: &Draft, cx: &Context<Self>) -> gpui::AnyElement {
        let locked = self.is_locked();
        let len = review.count(self.tab);
        let n = d.updates.len();
        let mut left = line().flex_wrap().child(self.toggle_selection(n, len, cx));
        if self.queued.is_some() {
            left = left.child(tagged(
                "defer-updates",
                Button::new("defer-updates", t(u::actions::skip))
                    .disabled(locked)
                    .on_click(cx.listener(|m, _, w, cx| m.proceed(w, cx))),
            ));
        }
        let right = line().flex_wrap().justify_end().child(tagged(
            "confirm-update",
            Button::new("confirm-update", count(c::updateConfirmApply, n))
                .primary()
                .disabled(locked || n == 0)
                .on_click(cx.listener(|m, _, w, cx| m.apply(false, w, cx))),
        ));
        action_bar_shell(Some(left), right, cx)
    }

    fn edit_footer(&self, cx: &Context<Self>) -> gpui::AnyElement {
        let right = line().child(tagged(
            "done-edit",
            Button::new("done-edit", t(u::returnToList)).on_click(cx.listener(|m, _, w, cx| {
                m.pane = Pane::List;
                m.focus.focus(w, cx);
                cx.notify();
            })),
        ));
        action_bar_shell(None, right, cx)
    }

    fn approval_footer(&self, review: &Review, d: &Draft, cx: &Context<Self>) -> gpui::AnyElement {
        let locked = self.is_locked();
        let pane = self.pane;
        let can_approve = match pane {
            Pane::Clear => true,
            Pane::Cleanup => d.decisions(review, true).is_ok(),
            Pane::Mirror => self.mirror.is_some(),
            Pane::Force => d.force(review).is_some(),
            _ => d.decisions(review, false).is_ok(),
        };
        let danger = approval_primary_kind(pane, review, d) == PrimaryKind::Destructive;
        let submit = Button::new(
            "approve-decisions",
            t(if pane == Pane::Clear {
                u::clearInventory
            } else {
                u::actions::apply
            }),
        )
        .disabled(locked || !can_approve)
        .on_click(cx.listener(move |m, _, w, cx| {
            if m.is_locked() {
                return;
            }
            match pane {
                Pane::Clear => m.run(Command::Clear, w, cx),
                Pane::Cleanup => m.apply(true, w, cx),
                Pane::Mirror => {
                    if let Some(plan) = m.mirror.take() {
                        m.run(Command::Mirror(plan), w, cx);
                    }
                }
                Pane::Force => {
                    if let (Some(review), Some(d)) = (&m.review, &m.draft) {
                        if let Some(req) = d.force(review) {
                            m.run(Command::Force(req), w, cx);
                        }
                    }
                }
                _ => m.apply(false, w, cx),
            }
        }));
        let right = line()
            .flex_wrap()
            .justify_end()
            .child(tagged(
                "cancel-decisions",
                Button::new("cancel-decisions", t(keys::common::cancel))
                    .disabled(locked)
                    .on_click(cx.listener(|m, _, w, cx| m.show_pane(Pane::List, w, cx))),
            ))
            .child(tagged(
                "approve-decisions",
                if danger {
                    submit.destructive()
                } else {
                    submit.primary()
                },
            ));
        action_bar_shell(None, right, cx)
    }

    fn inventory_footer(&self, review: &Review, d: &Draft, cx: &Context<Self>) -> gpui::AnyElement {
        let locked = self.is_locked();
        let mut left = line().flex_wrap();
        if self.tab == Tab::Updates && !review.data.updatable.is_empty() {
            let n = d.updates.len();
            left = left
                .child(self.toggle_selection(n, review.data.updatable.len(), cx))
                .child(tagged(
                    "force-update",
                    Button::new("force-update", count(u::forceUpdateSelected, n))
                        .disabled(locked || n == 0)
                        .on_click(cx.listener(|m, _, w, cx| m.show_pane(Pane::Force, w, cx))),
                ));
        }
        if !review.repository && mirror_request(&self.scope).is_some() {
            left = left.child(tagged(
                "force-mirror",
                Button::new("force-mirror", t(u::forceMirrorRepositories))
                    .disabled(locked)
                    .on_click(cx.listener(|m, _, w, cx| m.run(Command::PreviewMirror, w, cx))),
            ));
        }
        if can_clear_inventory(&self.opener, &self.scope, review) {
            left = left.child(tagged(
                "clear-inventory",
                Button::new("clear-inventory", t(u::clearInventory))
                    .disabled(locked)
                    .on_click(cx.listener(|m, _, w, cx| m.show_pane(Pane::Clear, w, cx))),
            ));
        }

        let decisions = d.decisions(review, false);
        let n = decisions.as_ref().map_or(0, decision_count);
        let mut right = line().flex_wrap().justify_end();
        if let Err(e) = decisions {
            right = right.child(
                div()
                    .text_role(TextRole::Meta)
                    .text_color(theme::tokens(cx).danger)
                    .truncate()
                    .child(t(e)),
            );
        }
        right = right
            .child(note(count(u::selected, n), cx).whitespace_nowrap())
            .child(tagged(
                "apply-decisions",
                Button::new("apply-decisions", count(u::applySelected, n))
                    .primary()
                    .disabled(locked || n == 0)
                    .on_click(cx.listener(|m, _, w, cx| m.show_pane(Pane::Apply, w, cx))),
            ));
        action_bar_shell(Some(left), right, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skillport_core::services::central_updates::inventory::SkillRefreshMode;

    #[test]
    fn clear_inventory_is_only_visible_for_regular_inventory() {
        let regular_opener = Opener::default();
        let regular_scope =
            regular_opener.request(SkillRefreshScopeKind::All, SkillRefreshMode::Regular);
        let regular_review = Review::empty();
        assert!(can_clear_inventory(
            &regular_opener,
            &regular_scope,
            &regular_review
        ));

        let platform_opener = Opener {
            agents: vec!["claude-code".into()],
            ..Default::default()
        };
        let platform_scope =
            platform_opener.request(SkillRefreshScopeKind::Platform, SkillRefreshMode::Sync);
        assert!(!can_clear_inventory(
            &platform_opener,
            &platform_scope,
            &regular_review
        ));
        assert!(!can_clear_inventory(
            &regular_opener,
            &platform_scope,
            &regular_review
        ));

        let mut repo_review = Review::empty();
        repo_review.repository = true;
        assert!(!can_clear_inventory(
            &regular_opener,
            &regular_scope,
            &repo_review
        ));
    }

    #[test]
    fn approval_primary_kind_preserves_destructive_vs_primary_contract() {
        let mut review = Review::empty();
        review.data.updatable.push(
            serde_json::from_value(serde_json::json!({
                "state": {
                    "skill_id": "alpha",
                    "source_type": "manual",
                    "status": "update_available"
                }
            }))
            .unwrap(),
        );
        review.data.remote_missing.push(
            serde_json::from_value(serde_json::json!({
                "state": {
                    "skill_id": "gone",
                    "source_type": "manual",
                    "status": "remote_missing"
                }
            }))
            .unwrap(),
        );
        review.previews.insert(
            "gone".into(),
            serde_json::from_value(serde_json::json!({
                "skill_id": "gone",
                "skill_name": "Gone",
                "central_path": "/tmp/gone",
                "auto_removed_agent_ids": [],
                "copy_installations": []
            }))
            .unwrap(),
        );
        let mut draft = Draft::new(&review, None, true);

        // Non-destructive updates only -> Primary
        assert_eq!(
            approval_primary_kind(Pane::Apply, &review, &draft),
            PrimaryKind::Primary
        );
        // Destructive approval panes always stay Destructive
        for pane in [Pane::Clear, Pane::Cleanup, Pane::Force, Pane::Mirror] {
            assert_eq!(
                approval_primary_kind(pane, &review, &draft),
                PrimaryKind::Destructive
            );
        }
        // Selecting a missing skill for deletion upgrades Apply to Destructive
        draft.delete.insert("gone".into());
        assert_eq!(
            approval_primary_kind(Pane::Apply, &review, &draft),
            PrimaryKind::Destructive
        );
        // Read-only source details / Edit has no primary decision
        assert_eq!(
            approval_primary_kind(Pane::Edit(0), &review, &draft),
            PrimaryKind::None
        );
    }

    #[test]
    fn footer_state_derivation_follows_runtime_precedence_and_primary_budget() {
        assert_eq!(
            resolve_footer_kind(true, true, true, true, false, true, true, 1, Pane::List),
            FooterKind::Progress
        );
        assert_eq!(
            resolve_footer_kind(true, false, true, true, false, true, true, 1, Pane::List),
            FooterKind::Hidden
        );
        assert_eq!(
            resolve_footer_kind(false, false, true, true, false, true, true, 1, Pane::List),
            FooterKind::Reset
        );
        assert_eq!(
            resolve_footer_kind(false, false, false, true, false, true, true, 1, Pane::List),
            FooterKind::Check
        );
        assert_eq!(
            resolve_footer_kind(false, false, false, false, true, true, true, 1, Pane::List),
            FooterKind::Hidden
        );
        assert_eq!(
            resolve_footer_kind(false, false, false, false, false, true, true, 0, Pane::List),
            FooterKind::Hidden
        );
        assert_eq!(
            resolve_footer_kind(false, false, false, false, false, true, true, 2, Pane::List),
            FooterKind::Confirm
        );
        assert_eq!(
            resolve_footer_kind(
                false,
                false,
                false,
                false,
                false,
                true,
                false,
                2,
                Pane::Edit(0)
            ),
            FooterKind::Edit
        );
        assert_eq!(
            resolve_footer_kind(
                false,
                false,
                false,
                false,
                false,
                true,
                false,
                2,
                Pane::Apply
            ),
            FooterKind::Approval
        );
        assert_eq!(
            resolve_footer_kind(
                false,
                false,
                false,
                false,
                false,
                true,
                false,
                2,
                Pane::List
            ),
            FooterKind::Inventory
        );

        for kind in [
            FooterKind::Hidden,
            FooterKind::Progress,
            FooterKind::Reset,
            FooterKind::Check,
            FooterKind::Confirm,
            FooterKind::Edit,
            FooterKind::Approval,
            FooterKind::Inventory,
        ] {
            assert!(kind.max_primary_actions() <= 1);
        }
        assert_eq!(FooterKind::Edit.max_primary_actions(), 0);
        assert_eq!(FooterKind::Progress.max_primary_actions(), 0);
    }
}
