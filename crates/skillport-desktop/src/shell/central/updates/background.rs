//! One check can outlive its dialog. Keep where to open it separate from what
//! the next read can prove: a write invalidates the evidence, not the scope.

use super::*;
use crate::models::central::updates::Kind;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    Stored,
    /// The opener fixes the ids for each scope kind throughout this dialog.
    AwaitingLoad(SkillRefreshScopeKind, Option<SkillRefreshMode>),
    Reopened,
    Check,
    Repository,
}

impl Origin {
    /// Installed only when the command actually presents a new review. A failed
    /// load leaves the claim in this dialog, not in the page's ready slot.
    pub(super) fn on_success(self, command: &Command, scope: &SkillRefreshScope) -> Self {
        match command {
            Command::Refresh | Command::Retry(..) => Self::Check,
            Command::Repository(_) => Self::Repository,
            Command::Load if self == Self::AwaitingLoad(scope.kind, scope.mode) => Self::Reopened,
            _ => Self::Stored,
        }
    }

    pub(super) fn proves_clean(self) -> bool {
        matches!(self, Self::Check | Self::Repository | Self::Reopened)
    }
}

struct Checked {
    target: String,
    opener: Opener,
    scope: SkillRefreshScope,
    origin: Origin,
}

struct Running {
    check: Checked,
    dialog_closed: bool,
}

#[derive(Default)]
pub(in crate::shell::central) struct Background {
    /// The latest check. Every new one replaces it, so an entry that a target
    /// switch left behind is never reported.
    running: Option<Running>,
    /// Kept until a plain opening reads it or a newer check succeeds.
    ready: Option<Checked>,
}

impl Background {
    pub(super) fn started(&mut self, target: &str, opener: &Opener, scope: &SkillRefreshScope) {
        self.running = Some(Running {
            check: Checked {
                target: target.to_owned(),
                opener: opener.clone(),
                scope: scope.clone(),
                origin: Origin::AwaitingLoad(scope.kind, scope.mode),
            },
            dialog_closed: false,
        });
    }

    pub(super) fn dialog_closed(&mut self) {
        if let Some(running) = &mut self.running {
            running.dialog_closed = true;
        }
    }

    pub(super) fn open(
        &mut self,
        target: &str,
        entry: &Open,
        opener: Opener,
    ) -> (Opener, SkillRefreshScope, Origin) {
        // A finished platform scan can replace the dialog of a running check.
        self.dialog_closed();
        let scope = match entry {
            Open::Load => {
                if let Some(check) = self.ready.take_if(|check| check.target == target) {
                    return (check.opener, check.scope, check.origin);
                }
                opener.request(opener.preferred(), SkillRefreshMode::Regular)
            }
            Open::Scan(_) => opener.request(opener.preferred(), SkillRefreshMode::Sync),
            Open::Check | Open::Confirm(_) => opener.check(SkillRefreshMode::Regular),
        };
        (opener, scope, Origin::Stored)
    }
}

/// How many of the retried repositories failed again.
fn retry_toast(retried: &[String], review: &Review) -> ui::Toast {
    let failed = retried
        .iter()
        .filter(|id| {
            review
                .data
                .failed_repositories
                .iter()
                .any(|f| &f.repository_id == *id)
        })
        .count();
    let succeeded = retried.len() - failed;
    if failed == 0 {
        ui::Toast::success(count(u::failed::retrySuccess, succeeded))
    } else {
        ui::Toast::error(t_with(
            u::failed::retryPartial,
            &[
                ("succeeded", &succeeded.to_string()),
                ("failed", &failed.to_string()),
            ],
        ))
    }
}

impl Background {
    /// Central has already filtered obsolete target generations. Every delivered
    /// write invalidates the single slot, including a failed or other-target write.
    pub(in crate::shell::central) fn finished(
        &mut self,
        target: &str,
        event: &Updated,
    ) -> Option<ui::Toast> {
        let retried = match &event.kind {
            Kind::Refresh => None,
            Kind::Retry(ids) => Some(ids),
            Kind::Write => {
                if let Some(ready) = &mut self.ready {
                    ready.origin = Origin::Stored;
                }
                return None;
            }
            Kind::Load | Kind::Preview => return None,
        };
        let running = self.running.take().filter(|r| r.check.target == target)?;
        let review = event
            .result
            .as_ref()
            .and_then(|outcome| outcome.review.as_ref());
        let review = match review {
            Ok(review) => review,
            // An open dialog reports its own errors.
            Err(e) => {
                return running.dialog_closed.then(|| {
                    ui::Toast::error(t_with(
                        c::updateCheckError,
                        &[("error", &i18n::format_backend_error(e))],
                    ))
                });
            }
        };
        self.ready = running.dialog_closed.then_some(running.check);
        if let Some(ids) = retried {
            return Some(retry_toast(ids, review));
        }
        running.dialog_closed.then(|| {
            let failed = review.data.failed_repositories.len();
            if failed == 0 {
                ui::Toast::success(t(mode::progress::finished))
            } else {
                ui::Toast::warning(i18n::t_count(
                    mode::progress::finishedWithFailures,
                    failed,
                    &[],
                ))
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn completed_check() -> Background {
        let opener = Opener::default();
        let mut background = Background::default();
        let scope = opener.request(SkillRefreshScopeKind::All, SkillRefreshMode::Sync);
        background.started("local", &opener, &scope);
        background.dialog_closed();
        let event = Updated {
            request: 1,
            kind: Kind::Refresh,
            result: Ok(crate::models::central::updates::Outcome {
                mirror: None,
                reset: None,
                before_sync: Vec::new(),
                report: None,
                review: Ok(Arc::new(Review::empty())),
            }),
        };
        assert!(background.finished("local", &event).is_some());
        background
    }

    #[test]
    fn a_result_waits_for_its_own_target_and_is_taken_once() {
        let mut background = completed_check();
        let mut open = |target| {
            background
                .open(target, &Open::Load, Opener::default())
                .1
                .mode
        };
        assert_eq!(open("wsl-ubuntu"), Some(SkillRefreshMode::Regular));
        assert_eq!(open("local"), Some(SkillRefreshMode::Sync));
        assert_eq!(open("local"), Some(SkillRefreshMode::Regular));
    }

    #[test]
    fn only_a_matching_first_load_can_prove_a_background_check_is_clean() {
        let (_, scope, origin) = completed_check().open("local", &Open::Load, Opener::default());
        let mut other = scope.clone();
        other.mode = Some(SkillRefreshMode::Regular);
        let loaded = origin.on_success(&Command::Load, &other);
        assert!(!loaded.proves_clean());
        assert!(!loaded.on_success(&Command::Load, &scope).proves_clean());
        other.mode = scope.mode;
        other.kind = SkillRefreshScopeKind::Skills;
        assert!(!origin.on_success(&Command::Load, &other).proves_clean());
        assert!(origin.on_success(&Command::Load, &scope).proves_clean());
    }
}
