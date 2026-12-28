//! Stable for the lifetime of a dialog phase. Job status, the active bucket,
//! selection and sub-panes can change without remeasuring the dialog.
use super::{size, Command, Origin, UpdateKind, Updated};
use gpui::Pixels;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pending {
    Preview,
    Check,
    Write,
}

#[derive(Clone, Copy)]
pub(super) struct Request {
    pub(super) phase: Pending,
    pub(super) origin: Origin,
    id: u64,
    reply: Reply,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reply {
    Load,
    Confirm,
    Repository,
    Mirror,
    Reset,
    Check,
    Clear,
    Write,
}

impl Request {
    pub(super) fn for_command(command: &Command, origin: Origin) -> impl FnOnce(u64) -> Self {
        let phase = Pending::of(command);
        let reply = match command {
            Command::Load | Command::Reread => Reply::Load,
            Command::Confirm(_) => Reply::Confirm,
            Command::Repository(_) => Reply::Repository,
            Command::PreviewMirror => Reply::Mirror,
            Command::PreviewReset => Reply::Reset,
            Command::Refresh | Command::Retry(..) => Reply::Check,
            Command::Clear => Reply::Clear,
            Command::Apply(_)
            | Command::Sync(_)
            | Command::Force(_)
            | Command::RetryWrites(_)
            | Command::Mirror(_)
            | Command::Reset { .. } => Reply::Write,
        };
        move |id| Self {
            phase,
            origin,
            id,
            reply,
        }
    }

    pub(super) fn accepts(self, event: &Updated) -> bool {
        if self.id != event.request {
            return false;
        }
        let kind_matches = match self.reply {
            Reply::Write | Reply::Clear => event.kind == UpdateKind::Write,
            Reply::Check => matches!(event.kind, UpdateKind::Refresh | UpdateKind::Retry(_)),
            Reply::Load => event.kind == UpdateKind::Load,
            Reply::Confirm | Reply::Repository | Reply::Mirror | Reply::Reset => {
                event.kind == UpdateKind::Preview
            }
        };
        let Ok(outcome) = &event.result else {
            return kind_matches;
        };
        kind_matches
            && (outcome.report.is_some() == (self.reply == Reply::Write))
            && (outcome.reset.is_some() == (self.reply == Reply::Reset))
            && (outcome.mirror.is_some() == (self.reply == Reply::Mirror))
            && (outcome.before_sync.is_empty()
                || (self.reply == Reply::Repository
                    && outcome
                        .review
                        .as_ref()
                        .is_ok_and(|review| review.repository)))
    }
}

impl Pending {
    pub(super) fn of(command: &Command) -> Self {
        match command {
            Command::Load
            | Command::Reread
            | Command::Confirm(_)
            | Command::PreviewReset
            | Command::PreviewMirror => Self::Preview,
            Command::Refresh | Command::Retry(..) | Command::Repository(_) => Self::Check,
            Command::Apply(_)
            | Command::Sync(_)
            | Command::Force(_)
            | Command::RetryWrites(_)
            | Command::Mirror(_)
            | Command::Reset { .. }
            | Command::Clear => Self::Write,
        }
    }
}

#[derive(Default, Clone, Copy)]
pub(super) struct Runtime {
    pub pending: Option<Pending>,
    pub reset_rows: Option<usize>,
    pub check: bool,
    pub terminal_summary: bool,
    pub review_rows: Option<usize>,
    pub confirm: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Waiting(Pending),
    Reset(usize),
    Check,
    Summary,
    Unavailable,
    Confirm(usize),
    Inventory(usize),
}

impl Runtime {
    pub(super) fn phase(self) -> Phase {
        if let Some(pending) = self.pending {
            Phase::Waiting(pending)
        } else if let Some(rows) = self.reset_rows {
            Phase::Reset(rows)
        } else if self.check {
            Phase::Check
        } else if self.terminal_summary {
            Phase::Summary
        } else if let Some(rows) = self.review_rows {
            if self.confirm {
                Phase::Confirm(rows)
            } else {
                Phase::Inventory(rows)
            }
        } else {
            Phase::Unavailable
        }
    }
}

impl Phase {
    /// Keep the previous cap while a load has no rows to measure. The overlay
    /// still clamps this cap to the current viewport, including during a resize.
    pub(super) fn height(self, last: Pixels) -> Pixels {
        match self {
            Self::Waiting(Pending::Preview) => last,
            Self::Reset(rows) | Self::Confirm(rows) | Self::Inventory(rows) => {
                if rows > 3 {
                    size::UPDATE_DIALOG_MAX_H
                } else {
                    size::UPDATE_DIALOG_COMPACT_H
                }
            }
            Self::Waiting(Pending::Check | Pending::Write) => size::UPDATE_DIALOG_MAX_H,
            Self::Check | Self::Summary | Self::Unavailable => size::UPDATE_DIALOG_COMPACT_H,
        }
    }

    pub(super) fn shows_report(self) -> bool {
        matches!(
            self,
            Self::Check | Self::Summary | Self::Unavailable | Self::Confirm(_) | Self::Inventory(_)
        )
    }
}
