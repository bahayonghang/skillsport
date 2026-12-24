//! A card can be older than the disk: a folder with files has taken the place
//! of the link it shows. What was agreed to is the removal of a link.

use std::path::Path;

use gpui::{TestAppContext, VisualTestContext};
use skillport_core::test_support::write_skill_md;
use skillport_desktop::ui::skill_card::Presentation::{Grid, List};

use crate::fixture::{is_link, named, ready, tap, tap_now, until, wait, Fixture};
use crate::list::act;
use crate::support::ui::{modal_ids, toast_messages};

const SWITCH: &str = "skill-card-platform-alpha-claude-code";
const REFUSED: &str = "Nothing was removed. Rescan the project";

/// Put a folder with the user's file where the link is.
fn unlink(link: &Path) {
    assert!(is_link(link));
    std::fs::remove_dir(link)
        .or_else(|_| std::fs::remove_file(link))
        .unwrap();
    write_skill_md(link, "alpha", None);
    std::fs::write(link.join("notes.txt"), "mine").unwrap();
}

#[track_caller]
fn kept(link: &Path) {
    assert_eq!(
        std::fs::read_to_string(link.join("notes.txt")).unwrap(),
        "mine"
    );
}

#[track_caller]
fn refused(cx: &mut VisualTestContext, times: usize) {
    until(cx, "the user is told", |cx| {
        let told = toast_messages(cx);
        told.iter().filter(|m| m.contains(REFUSED)).count() == times
    });
}

/// The rescan of another process: the records say copy, the card still link.
#[gpui::test]
fn a_switch_drawn_for_a_link_does_not_delete_a_folder(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    let link = fx.path(".claude/skills/alpha");
    let (_, cx) = fx.open(cx, Grid);
    wait(cx, SWITCH);
    ready(cx);
    unlink(&link);
    fx.rescan(cx);

    tap(cx, SWITCH);
    refused(cx, 1);
    kept(&link);

    // The page has read again what is there, and asks now.
    until(cx, "the card says copy", |cx| {
        !named(cx, "independent copy").is_empty()
    });
    tap(cx, SWITCH);
    assert_eq!(modal_ids(cx), ["project-removal"]);
    tap(cx, "project-confirm");
    until(cx, "confirmed", |_| !link.exists());
}

#[gpui::test]
fn the_locations_dialog_does_not_delete_a_folder_either(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    let link = fx.path(".claude/skills/alpha");
    let (_, cx) = fx.open(cx, Grid);
    wait(cx, SWITCH);
    tap(cx, "skill-card-action-alpha-0");
    wait(cx, "project-location-claude-code");
    unlink(&link);
    fx.rescan(cx);

    tap(cx, "project-location-claude-code");
    refused(cx, 1);
    kept(&link);
}

/// “Only the link is removed” was the question.
#[gpui::test]
fn a_confirmed_removal_is_for_what_the_question_showed(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    let link = fx.path(".claude/skills/alpha");
    let (_, cx) = fx.open(cx, List);
    wait(cx, "skill-card-alpha");
    act(cx, "alpha", 1);
    assert_eq!(modal_ids(cx), ["project-removal"]);
    unlink(&link);
    fx.rescan(cx);
    tap(cx, "project-confirm");
    refused(cx, 1);
    kept(&link);
}

/// And “They are all links” for many.
#[gpui::test]
fn a_batch_removes_only_what_its_question_counted(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    fx.install(cx, "beta", "claude-code", "symlink");
    let link = fx.path(".claude/skills/alpha");
    let (_, cx) = fx.open(cx, List);
    for card in ["alpha", "beta"] {
        tap(cx, format!("skill-card-select-{card}"));
    }
    tap(cx, "project-bulk-remove");
    assert_eq!(named(cx, "They are all links").len(), 1);
    unlink(&link);
    fx.rescan(cx);
    tap(cx, "project-confirm");
    wait(cx, "project-retry");
    ready(cx);
    assert_eq!(named(cx, "1 succeeded, 0 skipped, 1 failed").len(), 1);
    assert_eq!(named(cx, REFUSED).len(), 1, "the dialog says why");
    assert!(!is_link(&fx.path(".claude/skills/beta")));
    // Trying again does not agree to more than the first time.
    tap(cx, "project-retry");
    until(cx, "tried again", |_| fx.gate.answered() == 3);
    fx.arrive(cx);
    kept(&link);
}

/// The scan has seen the folder, but the cards are still those from before.
#[gpui::test]
fn nothing_is_written_until_a_scan_is_read_back(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    let link = fx.path(".claude/skills/alpha");
    let (h, cx) = fx.open(cx, Grid);
    wait(cx, SWITCH);
    ready(cx);
    unlink(&link);
    fx.gate.hold_reads(true);
    tap(cx, "project-rescan");
    until(cx, "the scan is over", |cx| {
        h.projects
            .read_with(cx, |model, _| !model.is_scanning(&fx.id))
    });

    tap_now(cx, SWITCH);
    assert_eq!(fx.gate.writes(), 0);
    assert!(modal_ids(cx).is_empty());
    assert!(!named(cx, "wait for the scan").is_empty(), "it says why");
    kept(&link);

    fx.gate.hold_reads(false);
    ready(cx);
    until(cx, "the card says copy", |cx| {
        !named(cx, "independent copy").is_empty()
    });
    tap(cx, SWITCH);
    assert_eq!(modal_ids(cx), ["project-removal"], "now it asks");
    kept(&link);
}
