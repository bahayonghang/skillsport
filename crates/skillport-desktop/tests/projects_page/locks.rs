//! A dialog that writes stays until its own write is over. Other things of
//! the project list end meanwhile, and are none of its business.

use gpui::{TestAppContext, VisualTestContext};
use skillport_desktop::ui::skill_card::Presentation::List;

use crate::fixture::{is_link, tap, until, wait, Fixture};
use crate::support::shell::Harness;
use crate::support::ui::{modal_ids, press, toast_messages};

/// Pin the project; that fails at once, whatever is being written.
fn fail_a_pin(fx: &Fixture, h: &Harness, cx: &mut VisualTestContext) {
    fx.gate.fail_next_pin("The pin is lost.");
    h.projects
        .update(cx, |model, cx| model.set_pinned(&fx.id, true, cx));
    told(cx, "The pin is lost.");
}

fn told(cx: &mut VisualTestContext, message: &str) {
    until(cx, message, |cx| {
        toast_messages(cx).iter().any(|told| told.contains(message))
    });
}

#[track_caller]
fn cannot_be_closed(cx: &mut VisualTestContext, dialog: &str) {
    press(cx, "escape");
    assert_eq!(modal_ids(cx), [dialog]);
}

#[gpui::test]
fn a_failed_scan_elsewhere_does_not_end_a_batch_removal(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    let other = fx.other_project(cx);
    let (h, cx) = fx.open(cx, List);
    wait(cx, "skill-card-alpha");
    fx.gate.lose_scan(&other);
    h.projects.update(cx, |model, cx| model.rescan(&other, cx));
    tap(cx, "skill-card-select-alpha");
    tap(cx, "project-bulk-remove");
    fx.gate.hold();
    tap(cx, "project-confirm");
    until(cx, "the batch runs", |_| fx.gate.writes() == 1);

    fx.gate.fail_scan();
    told(cx, "The drive is gone.");
    cannot_be_closed(cx, "project-batch-removal");
    fail_a_pin(&fx, &h, cx);
    cannot_be_closed(cx, "project-batch-removal");

    fx.gate.release();
    told(cx, "Removed 1, skipped 0");
    until(cx, "its own result closes it", |cx| {
        modal_ids(cx).is_empty()
    });
    assert!(!is_link(&fx.path(".claude/skills/alpha")));
}

#[gpui::test]
fn a_failed_pin_does_not_end_a_batch_install(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    let (h, cx) = fx.open(cx, List);
    wait(cx, "skill-card-alpha");
    tap(cx, "skill-card-select-alpha");
    tap(cx, "project-bulk-install");
    fx.gate.break_only(&[("alpha", ".kiro/skills")]);
    fx.gate.hold();
    tap(cx, "project-install-confirm");
    until(cx, "the batch runs", |_| fx.gate.writes() == 1);

    fail_a_pin(&fx, &h, cx);
    cannot_be_closed(cx, "project-install");

    fx.gate.release();
    // What failed is not lost.
    wait(cx, "project-retry");
    assert_eq!(modal_ids(cx), ["project-install"]);
}

#[gpui::test]
fn a_failed_pin_does_not_end_an_install_from_central(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    let (h, cx) = fx.open(cx, List);
    wait(cx, "skill-card-alpha");
    tap(cx, "project-install");
    tap(cx, "project-pick-alpha");
    fx.gate.hold();
    tap(cx, "project-install-confirm");
    until(cx, "it installs", |_| fx.gate.writes() == 1);

    fail_a_pin(&fx, &h, cx);
    cannot_be_closed(cx, "project-install");

    // Its own failure gives the dialog back, to try again or leave.
    fx.gate.fail_next("The disk is full.");
    fx.gate.release();
    told(cx, "The disk is full.");
    fx.arrive(cx);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    tap(cx, "project-install");
    tap(cx, "project-pick-alpha");
    fx.gate.hold();
    tap(cx, "project-install-confirm");
    until(cx, "it installs again", |_| fx.gate.writes() == 2);
    fail_a_pin(&fx, &h, cx);
    fx.gate.release();
    until(cx, "its own result closes it", |cx| {
        modal_ids(cx).is_empty()
    });
    assert!(is_link(&fx.path(".kiro/skills/alpha")));
}
