//! A check that outlives its dialog. The page reports how it ended, because the
//! dialog and its subscription are gone by then, and keeps where the result is
//! stored for the next plain opening.

use super::*;
use crate::models::central::updates::Kind;
use skillport_core::services::central_updates::inventory::SkillRefreshScopeKind;

/// The scope of a check, together with the opener that can describe it.
#[derive(Clone)]
pub(super) struct Checked {
    pub(super) target: String,
    pub(super) opener: Opener,
    pub(super) scope: SkillRefreshScope,
    /// No write has changed the stored result, so an empty one is up to date.
    pub(super) untouched: bool,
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
    pub(super) fn started(&mut self, check: Checked) {
        self.running = Some(Running {
            check,
            dialog_closed: false,
        });
    }

    pub(super) fn dialog_closed(&mut self) {
        if let Some(running) = &mut self.running {
            running.dialog_closed = true;
        }
    }

    /// The result a plain opening on `target` shows, once.
    pub(super) fn take_ready(&mut self, target: &str) -> Option<Checked> {
        self.ready.take_if(|check| check.target == target)
    }
}

/// Identifies a stored inventory inside one dialog, whose opener never changes.
pub(super) fn stored_in(
    scope: &SkillRefreshScope,
) -> (SkillRefreshScopeKind, Option<SkillRefreshMode>) {
    (scope.kind, scope.mode)
}

/// How many of the retried repositories failed again.
pub(super) fn retry_toast(retried: &[String], review: &Review) -> ui::Toast {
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

impl CentralPage {
    pub(in crate::shell::central) fn check_finished(
        &mut self,
        event: &Updated,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let retried = match &event.kind {
            Kind::Refresh => None,
            Kind::Retry(ids) => Some(ids),
            Kind::Write => {
                if let Some(ready) = &mut self.background.ready {
                    ready.untouched = false;
                }
                return;
            }
            Kind::Load | Kind::Preview => return,
        };
        let Some(running) = self.background.running.take() else {
            return;
        };
        if running.check.target != self.current_target {
            return;
        }
        let review = event
            .result
            .as_ref()
            .and_then(|outcome| outcome.review.as_ref());
        if !running.dialog_closed {
            // The newest result is on screen, so an older one is not worth showing.
            if review.is_ok() {
                self.background.ready = None;
            }
            return;
        }
        let toast = match review {
            Ok(review) => {
                self.background.ready = Some(running.check);
                let failed = review.data.failed_repositories.len();
                match retried {
                    Some(ids) => retry_toast(ids, review),
                    None if failed == 0 => ui::Toast::success(t(mode::progress::finished)),
                    None => ui::Toast::warning(i18n::t_count(
                        mode::progress::finishedWithFailures,
                        failed,
                        &[],
                    )),
                }
            }
            Err(e) => ui::Toast::error(t_with(
                c::updateCheckError,
                &[("error", &i18n::format_backend_error(e))],
            )),
        };
        toast.push(w, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_waits_for_its_own_target_and_is_taken_once() {
        let opener = Opener::default();
        let mut background = Background {
            ready: Some(Checked {
                target: "local".into(),
                scope: opener.request(SkillRefreshScopeKind::All, SkillRefreshMode::Sync),
                opener,
                untouched: true,
            }),
            ..Default::default()
        };
        assert!(background.take_ready("wsl-ubuntu").is_none());
        let taken = background.take_ready("local").expect("kept for its target");
        assert_eq!(taken.scope.mode, Some(SkillRefreshMode::Sync));
        assert!(background.take_ready("local").is_none());
    }
}
