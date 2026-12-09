use skillport_core::services::deep_link::{parse_import_deep_link, ImportIntent};

use super::{ImportIntentSession, OpenOutcome, MAX_PENDING_SOURCES};

fn intent(repo: &str) -> ImportIntent {
    parse_import_deep_link(&format!(
        "skillport://import?source=https%3A%2F%2Fgithub.com%2Fowner%2F{repo}"
    ))
    .expect("valid deep link")
}

fn source(repo: &str) -> String {
    format!("https://github.com/owner/{repo}")
}

#[test]
fn a_clean_session_opens_the_wizard_with_the_source() {
    let mut session = ImportIntentSession::default();
    assert_eq!(session.open(Some(&intent("a"))), OpenOutcome::Opened);
    assert!(session.wizard_open());
    assert_eq!(session.source(), source("a"));
    assert!(session.pending().is_empty());
}

#[test]
fn the_launcher_opens_without_a_source() {
    let mut session = ImportIntentSession::default();
    assert_eq!(session.open(None), OpenOutcome::Opened);
    assert!(session.wizard_open());
    assert_eq!(session.source(), "");
}

#[test]
fn a_dirty_session_is_preserved_and_the_new_source_waits() {
    let mut session = ImportIntentSession::default();
    session.open(Some(&intent("a")));
    assert_eq!(session.open(Some(&intent("b"))), OpenOutcome::Pending);
    assert_eq!(session.source(), source("a"));
    assert_eq!(session.pending(), [source("b")]);
}

#[test]
fn a_branch_only_or_busy_session_counts_as_dirty() {
    let mut branch_only = ImportIntentSession::default();
    branch_only.set_branch("dev");
    assert_eq!(branch_only.open(Some(&intent("a"))), OpenOutcome::Pending);

    let mut busy = ImportIntentSession::default();
    busy.set_session_busy(true);
    assert_eq!(busy.open(Some(&intent("a"))), OpenOutcome::Pending);
}

#[test]
fn duplicates_of_the_active_or_pending_source_are_ignored() {
    let mut session = ImportIntentSession::default();
    session.open(Some(&intent("a")));
    session.open(Some(&intent("b")));
    assert_eq!(session.open(Some(&intent("a"))), OpenOutcome::Duplicate);
    assert_eq!(session.open(Some(&intent("b"))), OpenOutcome::Duplicate);
    assert_eq!(session.pending().len(), 1);
}

#[test]
fn the_ninth_pending_source_drops_the_oldest() {
    let mut session = ImportIntentSession::default();
    session.open(Some(&intent("active")));
    for index in 0..=MAX_PENDING_SOURCES {
        session.open(Some(&intent(&format!("r{index}"))));
    }
    assert_eq!(session.pending().len(), 8);
    assert_eq!(session.pending()[0], source("r1"));
    assert_eq!(session.pending()[7], source("r8"));
}

#[test]
fn consuming_needs_a_closed_wizard_and_clears_the_branch() {
    let mut session = ImportIntentSession::default();
    session.open(Some(&intent("a")));
    session.set_branch("feature/x");
    session.open(Some(&intent("b")));

    assert!(!session.consume_pending(), "wizard still open");
    assert_eq!(session.source(), source("a"));

    session.close_wizard();
    assert!(session.consume_pending());
    assert!(session.wizard_open());
    assert_eq!(session.source(), source("b"));
    assert_eq!(session.branch(), "");
    assert!(session.pending().is_empty());
}

#[test]
fn discarding_drops_the_head_and_keeps_the_current_session() {
    let mut session = ImportIntentSession::default();
    session.open(Some(&intent("a")));
    session.open(Some(&intent("b")));
    session.open(Some(&intent("c")));
    session.discard_pending();
    assert_eq!(session.pending(), [source("c")]);
    assert_eq!(session.source(), source("a"));
}

#[test]
fn resetting_makes_the_session_clean_again() {
    let mut session = ImportIntentSession::default();
    session.open(Some(&intent("a")));
    session.set_branch("dev");
    session.set_session_busy(true);
    session.reset_session();
    assert_eq!(session.source(), "");
    assert_eq!(session.branch(), "");
    assert_eq!(session.open(Some(&intent("b"))), OpenOutcome::Opened);
}
