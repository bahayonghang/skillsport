//! Pinned fixed-height action bar for the Update Center dialog.
//!
//! The phase that sized the dialog also selects its actions. Within a phase
//! the live job, active tab and sub-pane can change the available controls.

mod inventory;

use super::*;
use crate::models::central::progress::{Family, Status};
use crate::ui::KubaiIcon;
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
    /// A check that keeps running after the dialog closes.
    Checking,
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
            Self::Hidden | Self::Progress | Self::Checking | Self::Edit => 0,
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

#[derive(Debug, Clone, Copy, Default)]
struct FooterState {
    has_active_update_job: bool,
    has_active_check: bool,
    active_tab_len: usize,
    pane: Pane,
}

fn resolve_footer_kind(phase: Phase, state: FooterState) -> FooterKind {
    match phase {
        Phase::Waiting(_) if state.has_active_update_job => FooterKind::Progress,
        Phase::Waiting(_) if state.has_active_check => FooterKind::Checking,
        Phase::Waiting(_) | Phase::Summary | Phase::Unavailable => FooterKind::Hidden,
        Phase::Reset(_) => FooterKind::Reset,
        Phase::Check => FooterKind::Check,
        Phase::Confirm(_) if state.active_tab_len == 0 => FooterKind::Hidden,
        Phase::Confirm(_) => FooterKind::Confirm,
        Phase::Inventory(_) => match state.pane {
            Pane::Edit(_) => FooterKind::Edit,
            Pane::List => FooterKind::Inventory,
            Pane::Apply | Pane::Force | Pane::Mirror | Pane::Cleanup | Pane::Clear => {
                FooterKind::Approval
            }
        },
    }
}

fn action_bar_container(cx: &App) -> Div {
    div()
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
        .border_color(theme::tokens(cx).divider)
}

fn action_bar_shell(left: Option<Div>, right: Div, cx: &App) -> gpui::AnyElement {
    let bar = action_bar_container(cx);
    let bar = if let Some(left) = left {
        bar.justify_between().child(left).child(right.ml_auto())
    } else {
        bar.justify_end().child(right)
    };
    bar.into_any_element()
}

impl Center {
    pub(super) fn footer(&self, cx: &Context<Self>) -> Option<gpui::AnyElement> {
        if self.readback_pending() {
            let right = line().child(tagged(
                "reread-inventory",
                Button::new("reread-inventory", t(u::reread))
                    .primary()
                    .disabled(self.pending.is_some() || self.central.read(cx).mutating())
                    .on_click(cx.listener(|m, _, w, cx| m.run(Command::Reread, w, cx))),
            ));
            return Some(action_bar_shell(None, right, cx));
        }
        let tasks = self.central.read(cx).tasks();
        let task = tasks.job(Family::Update);
        let state = FooterState {
            has_active_update_job: task.status.active(),
            has_active_check: tasks.inventory().is_some(),
            active_tab_len: self.review.as_ref().map_or(0, |r| r.count(self.tab)),
            pane: self.pane,
        };
        match resolve_footer_kind(self.phase, state) {
            FooterKind::Hidden => None,
            FooterKind::Progress => Some(self.progress_footer(task.status, cx)),
            FooterKind::Checking => Some(self.checking_footer(cx)),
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
            .ghost()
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
        let left = div()
            .flex_1()
            .min_w_0()
            .child(note(t(u::progress::lockedHint), cx));
        let right = line().flex_shrink_0().child(tagged(
            "update-stop",
            Button::new("update-stop", label)
                .danger_soft()
                .icon(KubaiIcon::Square)
                .loading(status == Status::Cancelling)
                .disabled(status != Status::Running)
                .on_click(cx.listener(|m, _, _, cx| {
                    m.central
                        .update(cx, |model, cx| model.cancel_job(Family::Update, cx))
                })),
        ));
        action_bar_shell(Some(left), right, cx)
    }

    fn checking_footer(&self, cx: &Context<Self>) -> gpui::AnyElement {
        let left = div()
            .debug_selector(|| "check-continues".into())
            .flex_1()
            .min_w_0()
            .child(note(t(mode::progress::continues), cx));
        let right = line().flex_shrink_0().child(tagged(
            "close-check",
            Button::new("close-check", t(keys::common::close))
                .on_click(|_, w, cx| ui::close_dialog(DIALOG, w, cx)),
        ));
        action_bar_shell(Some(left), right, cx)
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
                    .on_click(cx.listener(|m, _, w, cx| m.transition(Change::CancelReset, w, cx))),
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
        action_bar_container(cx).child(inner).into_any_element()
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
                    .on_click(cx.listener(|m, _, w, cx| m.transition(Change::Continue, w, cx))),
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
}

#[cfg(test)]
mod tests;
