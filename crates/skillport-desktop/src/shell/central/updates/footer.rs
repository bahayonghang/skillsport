//! Pinned fixed-height action bar for the Update Center dialog.
//!
//! Footer content is derived solely from runtime state (`busy`, `reset`,
//! `check`, `confirm`, `queued`, active `pane`, and `review`/`draft`), never
//! from the entry point that opened the dialog. Every pane exposes at most one
//! primary decision action; while the commit lock is active, only `update-stop`
//! for a running update job stays enabled. The dialog height is derived from the
//! same state, see [`resolve_frame`].

mod inventory;

use super::*;
use crate::models::central::progress::{Family, Status};
use gpui::Pixels;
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
pub(super) struct FooterState {
    pub busy: bool,
    pub has_active_update_job: bool,
    pub has_active_check: bool,
    pub has_reset: bool,
    pub check: bool,
    pub terminal_summary: bool,
    pub has_review_and_draft: bool,
    pub confirm: bool,
    pub active_tab_len: usize,
    pub pane: Pane,
}

pub(super) fn resolve_footer_kind(state: FooterState) -> FooterKind {
    if state.busy {
        return if state.has_active_update_job {
            FooterKind::Progress
        } else if state.has_active_check {
            FooterKind::Checking
        } else {
            FooterKind::Hidden
        };
    }
    if state.has_reset {
        return FooterKind::Reset;
    }
    if state.check {
        return FooterKind::Check;
    }
    if state.terminal_summary || !state.has_review_and_draft {
        return FooterKind::Hidden;
    }
    if state.confirm {
        return if state.active_tab_len > 0 {
            FooterKind::Confirm
        } else {
            FooterKind::Hidden
        };
    }
    match state.pane {
        Pane::Edit(_) => FooterKind::Edit,
        Pane::List => FooterKind::Inventory,
        Pane::Apply | Pane::Force | Pane::Mirror | Pane::Cleanup | Pane::Clear => {
            FooterKind::Approval
        }
    }
}

/// What the dialog is waiting for, as far as its height is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pending {
    /// Loads an inventory or prepares a preview.
    Preview,
    /// Contacts the remote repositories.
    Check,
    Write,
}

impl Pending {
    pub(super) fn of(command: &Command) -> Self {
        match command {
            Command::Load
            | Command::Confirm(_)
            | Command::PreviewReset
            | Command::PreviewMirror => Self::Preview,
            Command::Refresh | Command::Retry(..) | Command::Repository(_) => Self::Check,
            Command::Apply(_)
            | Command::Sync(_)
            | Command::Force(_)
            | Command::Mirror(_)
            | Command::Reset { .. }
            | Command::Clear => Self::Write,
        }
    }
}

/// The two dialog heights; the width never changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Frame {
    Compact,
    Workbench,
}

impl Frame {
    /// The longest list that still fits the compact frame.
    const COMPACT_ROWS: usize = 3;

    pub(super) fn height(self) -> Pixels {
        match self {
            Self::Compact => size::UPDATE_DIALOG_COMPACT_H,
            Self::Workbench => size::UPDATE_DIALOG_MAX_H,
        }
    }
}

/// `longest_list` counts the rows of the reset preview, or of the largest
/// visible bucket of the review (0 without either). `last` is needed because
/// changing scope or mode clears the review first, so a reload would otherwise
/// look like the first load.
pub(super) fn resolve_frame(
    state: FooterState,
    pending: Option<Pending>,
    longest_list: usize,
    last: Frame,
) -> Frame {
    match pending {
        Some(Pending::Preview) => return last,
        Some(Pending::Check | Pending::Write) => return Frame::Compact,
        None => {}
    }
    let list_on_screen = state.has_reset || !(state.check || state.terminal_summary);
    if list_on_screen && longest_list > Frame::COMPACT_ROWS {
        Frame::Workbench
    } else {
        Frame::Compact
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
    fn footer_state(&self, cx: &App) -> FooterState {
        let tasks = self.central.read(cx).tasks();
        FooterState {
            busy: self.busy(),
            has_active_update_job: tasks.job(Family::Update).status.active(),
            has_active_check: tasks.inventory().is_some(),
            has_reset: self.reset.is_some(),
            check: self.check,
            terminal_summary: self.is_terminal_summary(),
            has_review_and_draft: self.review.is_some() && self.draft.is_some(),
            confirm: self.confirm,
            active_tab_len: self.review.as_ref().map_or(0, |r| r.count(self.tab)),
            pane: self.pane,
        }
    }

    /// Resize the dialog after a phase started or its data arrived.
    pub(super) fn sync_frame(&mut self, w: &mut Window, cx: &mut App) {
        let longest_list = match (&self.reset, &self.review) {
            (Some(form), _) => form.preview_count(),
            (None, Some(review)) => review.longest_visible(),
            (None, None) => 0,
        };
        let frame = resolve_frame(
            self.footer_state(cx),
            self.pending.map(|(phase, _)| phase),
            longest_list,
            self.frame,
        );
        if frame != self.frame {
            self.frame = frame;
            self.height.set(frame.height());
            ui::notify_modal(w, cx);
        }
    }

    pub(super) fn footer(&self, cx: &Context<Self>) -> Option<gpui::AnyElement> {
        let task = self.central.read(cx).tasks().job(Family::Update);
        match resolve_footer_kind(self.footer_state(cx)) {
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
                    .on_click(cx.listener(|m, _, w, cx| {
                        if m.is_locked() {
                            return;
                        }
                        m.reset = None;
                        m.error = None;
                        m.sync_frame(w, cx);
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
}

#[cfg(test)]
mod tests;
