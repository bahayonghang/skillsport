//! Overlay layer: Dialog / Sheet focus handling and close paths, the toast
//! stack cap and expiry, and the async-failure feedback helper.

mod support;

use std::time::Duration;

use gpui::{
    px, Context, FocusHandle, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    TestAppContext, Window,
};
use skillport_desktop::theme::tokens::size;
use skillport_desktop::ui::{
    report_failure, ActionFeedback, Button, Dialog, DialogAction, Toast, MAX_TOASTS,
};
use support::ui::{click, focus, is_focused, modal_ids, mount, press, toast_messages, Log};

#[derive(Clone, Copy)]
enum Kind {
    Dialog,
    Sheet,
}

struct ModalHarness {
    open: FocusHandle,
    kind: Kind,
    log: Log,
}

impl Render for ModalHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let log = self.log.clone();
        let kind = self.kind;
        gpui::div().size_full().child(
            Button::new("open", "Open")
                .track_focus(&self.open)
                .on_click(move |_, window, cx| {
                    let modal = match kind {
                        Kind::Dialog => Dialog::new("confirm", "Delete?"),
                        Kind::Sheet => Dialog::sheet("details", "Details"),
                    };
                    modal
                        .text("This cannot be undone.")
                        .action(DialogAction::cancel())
                        .action(DialogAction::new("ok", "OK", log.recorder("ok")).destructive())
                        .on_close(log.recorder("closed"))
                        .open(window, cx);
                }),
        )
    }
}

fn modal_harness(
    cx: &mut TestAppContext,
    kind: Kind,
) -> (FocusHandle, Log, &mut gpui::VisualTestContext) {
    let log = Log::default();
    let recorder = log.clone();
    let (view, cx) = mount(cx, move |_, cx| ModalHarness {
        open: cx.focus_handle(),
        kind,
        log: recorder,
    });
    let open = cx.update(|_, cx| view.read(cx).open.clone());
    focus(cx, &open);
    (open, log, cx)
}

#[gpui::test]
fn escape_closes_the_dialog_and_restores_focus(cx: &mut TestAppContext) {
    let (open, log, cx) = modal_harness(cx, Kind::Dialog);

    press(cx, "enter");
    assert_eq!(modal_ids(cx), [SharedString::from("confirm")]);
    assert!(!is_focused(cx, &open), "focus moved into the dialog");

    cx.simulate_keystrokes("escape");
    assert!(modal_ids(cx).is_empty());
    assert_eq!(log.entries(), ["closed"]);
    assert!(is_focused(cx, &open), "focus is back on the opener");
}

#[gpui::test]
fn tab_is_trapped_inside_the_dialog(cx: &mut TestAppContext) {
    let (open, log, cx) = modal_harness(cx, Kind::Dialog);

    // Cancel -> OK -> wraps to Cancel instead of leaving for the opener.
    press(cx, "enter tab tab tab");
    assert!(!is_focused(cx, &open), "Tab never reaches the page");
    press(cx, "enter");
    assert_eq!(log.entries(), ["closed"], "Cancel only closes");
    assert!(is_focused(cx, &open));

    press(cx, "enter tab tab enter");
    assert_eq!(
        log.entries(),
        ["closed", "closed", "ok"],
        "OK closes, then runs"
    );
    assert!(modal_ids(cx).is_empty());
}

#[gpui::test]
fn a_scrim_click_closes_the_sheet(cx: &mut TestAppContext) {
    let (open, log, cx) = modal_harness(cx, Kind::Sheet);

    press(cx, "enter");
    assert_eq!(modal_ids(cx), [SharedString::from("details")]);
    // The title bar stays live above the scrim: a click there closes nothing.
    click(cx, px(8.), size::TITLE_BAR - px(8.));
    assert_eq!(modal_ids(cx), [SharedString::from("details")]);
    // The sheet hugs the right edge; the left of the content area is scrim.
    click(cx, px(8.), size::TITLE_BAR + px(8.));
    assert!(modal_ids(cx).is_empty());
    assert_eq!(log.entries(), ["closed"]);
    assert!(is_focused(cx, &open));
}

struct Empty;

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div().size_full()
    }
}

#[gpui::test]
fn toasts_cap_at_three_and_expire_by_kind(cx: &mut TestAppContext) {
    let (_, cx) = mount(cx, |_, _| Empty);
    cx.update(|window, cx| {
        Toast::success("one").push(window, cx);
        Toast::error("two").push(window, cx);
        Toast::info("three").push(window, cx);
        Toast::warning("four").push(window, cx);
        Toast::info("pinned").persistent().push(window, cx);
    });
    assert_eq!(MAX_TOASTS, 3);
    assert_eq!(
        toast_messages(cx),
        ["three", "four", "pinned"],
        "oldest go first"
    );

    cx.executor().advance_clock(Duration::from_millis(4_100));
    assert_eq!(
        toast_messages(cx),
        ["four", "pinned"],
        "info expires after 4 s"
    );
    cx.executor().advance_clock(Duration::from_secs(4));
    assert_eq!(toast_messages(cx), ["pinned"], "warning / error after 8 s");
    cx.executor().advance_clock(Duration::from_secs(60));
    assert_eq!(
        toast_messages(cx),
        ["pinned"],
        "persistent stays until closed"
    );
}

#[gpui::test]
fn a_failed_action_keeps_the_inline_error_and_toasts_it(cx: &mut TestAppContext) {
    let (_, cx) = mount(cx, |_, _| Empty);
    let mut feedback = ActionFeedback::default();
    assert!(feedback.begin());
    assert!(!feedback.begin(), "a second submit is ignored while busy");

    cx.update(|window, cx| {
        report_failure(&mut feedback, "Could not clear Central.".into(), window, cx)
    });
    assert!(!feedback.is_submitting());
    assert_eq!(
        feedback.error().map(SharedString::as_ref),
        Some("Could not clear Central.")
    );
    assert_eq!(toast_messages(cx), ["Could not clear Central."]);
}
