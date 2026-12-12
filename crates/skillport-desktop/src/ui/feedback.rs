//! Async action failure feedback: the 2.0 form of the 1.x
//! `.trellis/spec/frontend/async-error-feedback.md` contract.
//!
//! The model keeps business state (loading, its error, reload-required); the
//! visible caller owns the interaction feedback:
//!
//! 1. [`ActionFeedback::begin`] clears the previous inline error before a new
//!    request (and refuses a second submit while one is in flight);
//! 2. on success, [`ActionFeedback::succeed`] and continue the success flow;
//! 3. on failure, [`report_failure`] keeps the current view / dialog open,
//!    sets the inline error and shows an error toast with the *same*
//!    localized message, and re-enables submit;
//! 4. closing the dialog / view calls [`ActionFeedback::reset`].
//!
//! Backend rejections are rendered with `i18n::format_backend_error`, which
//! keeps the stable code's localized message and drops dynamic details; never
//! interpolate `error.to_string()` into a toast or inline error.

use gpui::{App, SharedString, Window};

use super::toast::Toast;

/// Inline error + in-flight flag of one visible action (a dialog's submit, a
/// page's retry button).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionFeedback {
    submitting: bool,
    error: Option<SharedString>,
}

impl ActionFeedback {
    /// Start a request: clears the stale inline error. Returns `false` (and
    /// changes nothing) when a request is already in flight.
    pub fn begin(&mut self) -> bool {
        if self.submitting {
            return false;
        }
        self.submitting = true;
        self.error = None;
        true
    }

    /// The request resolved: no error, submit enabled again.
    pub fn succeed(&mut self) {
        self.submitting = false;
        self.error = None;
    }

    /// The request rejected: keep `message` as the inline error and enable
    /// submit again. Prefer [`report_failure`], which also shows the toast.
    pub fn fail(&mut self, message: SharedString) {
        self.submitting = false;
        self.error = Some(message);
    }

    /// The dialog / view closed: drop its local error.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn is_submitting(&self) -> bool {
        self.submitting
    }

    /// The inline error to render (`ui::TextInput::error`, an `EmptyState`
    /// error, a line in the dialog body).
    pub fn error(&self) -> Option<&SharedString> {
        self.error.as_ref()
    }
}

/// Failure path of the contract: inline error + error toast, same message.
pub fn report_failure(
    feedback: &mut ActionFeedback,
    message: SharedString,
    window: &mut Window,
    cx: &mut App,
) {
    feedback.fail(message.clone());
    Toast::error(message).push(window, cx);
}

#[cfg(test)]
mod tests {
    use super::ActionFeedback;

    #[test]
    fn a_new_attempt_clears_the_stale_inline_error() {
        let mut feedback = ActionFeedback::default();
        assert!(feedback.begin());
        feedback.fail("first failure".into());
        assert_eq!(feedback.error().map(|e| e.as_ref()), Some("first failure"));
        assert!(!feedback.is_submitting(), "submit is enabled again");

        assert!(feedback.begin());
        assert_eq!(feedback.error(), None, "retry clears the old error first");
        assert!(feedback.is_submitting());
    }

    #[test]
    fn a_second_submit_while_in_flight_is_refused() {
        let mut feedback = ActionFeedback::default();
        assert!(feedback.begin());
        assert!(!feedback.begin());
        feedback.succeed();
        assert_eq!(feedback, ActionFeedback::default());
    }

    #[test]
    fn closing_drops_the_dialog_local_error() {
        let mut feedback = ActionFeedback::default();
        feedback.begin();
        feedback.fail("failed".into());
        feedback.reset();
        assert_eq!(feedback, ActionFeedback::default());
    }
}
