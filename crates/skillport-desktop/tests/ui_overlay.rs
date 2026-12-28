//! Overlay layer: Dialog focus handling and close paths, the toast
//! stack cap and expiry, and the async-failure feedback helper.

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    point, px, AppContext as _, Context, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, ScrollDelta, ScrollEvent, SharedString, Styled as _,
    TestAppContext, Window,
};
use skillport_desktop::platform::material::Backdrop;
use skillport_desktop::theme::tokens::{size, Mode};
use skillport_desktop::theme::{set_appearance, Appearance};
use skillport_desktop::ui::skill_card::{
    CardCore, CardList, PlatformCard, PlatformRef, Presentation,
};
use skillport_desktop::ui::{
    clamp_dialog_size, dialog_close_button, notify_modal, report_failure, ActionFeedback, BulkDock,
    Button, Dialog, DialogAction, Toast, MAX_TOASTS,
};
use support::ui::{
    bounds, click, focus, is_focused, modal_ids, mount, press, redraw, toast_messages, Log,
};

#[derive(Clone, Copy)]
enum Kind {
    Dialog,
    Details,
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
                        Kind::Details => Dialog::new("details", "Details")
                            .closable()
                            .dismiss_on_backdrop(),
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
    assert!(
        cx.debug_bounds("dialog-body").is_none(),
        "plain Dialog::new must not create an outer scrolling dialog-body"
    );
    assert!(!is_focused(cx, &open), "focus moved into the dialog");

    cx.simulate_keystrokes("escape");
    assert!(modal_ids(cx).is_empty());
    assert_eq!(log.entries(), ["closed"]);
    assert!(is_focused(cx, &open), "focus is back on the opener");
}

#[gpui::test]
fn removing_a_covered_dialog_preserves_the_active_control_and_page_opener(cx: &mut TestAppContext) {
    let (opener, log, cx) = modal_harness(cx, Kind::Dialog);
    press(cx, "enter tab");
    let active = cx.update(|window, cx| {
        let active = cx.focus_handle();
        Dialog::new("editor", "Editor")
            .closable()
            .body(cx.new(|_| TallDetails(active.clone())))
            .open(window, cx);
        active
    });
    focus(cx, &active);
    cx.update(|window, cx| skillport_desktop::ui::close_dialog("confirm", window, cx));
    redraw(cx);
    assert_eq!(log.entries(), ["closed"]);
    assert!(
        is_focused(cx, &active),
        "the editor must not lose its focus"
    );
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    assert!(is_focused(cx, &opener));
}

#[gpui::test]
fn same_id_replacement_restores_the_original_trigger_even_before_layout(cx: &mut TestAppContext) {
    let (opener, _, cx) = modal_harness(cx, Kind::Dialog);
    press(cx, "enter tab");
    cx.update(|window, cx| {
        for _ in 0..3 {
            Dialog::new("confirm", "New").closable().open(window, cx);
        }
    });
    assert_eq!(modal_ids(cx), ["confirm"]);
    press(cx, "escape");
    assert!(is_focused(cx, &opener));
}

#[gpui::test]
fn lock_blocks_programmatic_close_replacement_and_footer_dispatch(cx: &mut TestAppContext) {
    let (opener, log, cx) = modal_harness(cx, Kind::Dialog);
    let locked = Rc::new(Cell::new(false));
    cx.update(|window, cx| {
        Dialog::new("submit", "Submit")
            .lock_while(locked.clone())
            .action(DialogAction::new("apply", "Apply", log.recorder("applied")))
            .open(window, cx)
    });
    press(cx, "tab");
    locked.set(true);
    press(cx, "enter");
    assert!(
        log.entries().is_empty(),
        "no second submit while committing"
    );
    cx.update(|window, cx| {
        skillport_desktop::ui::close_dialog("submit", window, cx);
        Dialog::new("submit", "Replacement").open(window, cx);
        assert!(skillport_desktop::ui::modal_locked("submit", window, cx));
    });
    press(cx, "escape");
    assert_eq!(modal_ids(cx), ["submit"]);
    locked.set(false);
    press(cx, "escape");
    assert!(is_focused(cx, &opener));
}

#[gpui::test]
fn late_parent_focus_and_replacement_cannot_displace_the_editor(cx: &mut TestAppContext) {
    let (opener, _, cx) = modal_harness(cx, Kind::Dialog);
    let parent = cx.update(|w, cx| {
        let focus = cx.focus_handle();
        Dialog::new("parent", "Parent")
            .closable()
            .body(cx.new(|_| TallDetails(focus.clone())))
            .open(w, cx);
        focus
    });
    focus(cx, &parent);
    cx.update(|w, cx| Dialog::new("editor", "Editor").closable().open(w, cx));
    redraw(cx);
    focus(cx, &parent);
    assert!(!is_focused(cx, &parent));
    cx.update(|w, cx| Dialog::new("parent", "Replacement").closable().open(w, cx));
    assert_eq!(modal_ids(cx), ["parent", "editor"]);
    press(cx, "shift-tab tab escape");
    assert_eq!(modal_ids(cx), ["parent"]);
    press(cx, "escape");
    assert!(is_focused(cx, &opener));
}

#[gpui::test]
fn standalone_root_skips_a_disappeared_opener(cx: &mut TestAppContext) {
    struct Standalone {
        trigger: Option<FocusHandle>,
        remaining: FocusHandle,
    }
    impl Render for Standalone {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui::div()
                .children(
                    self.trigger
                        .as_ref()
                        .map(|trigger| Button::new("open", "Open").track_focus(trigger)),
                )
                .child(Button::new("other", "Other").track_focus(&self.remaining))
        }
    }
    let (page, cx) = mount(cx, |_, cx| Standalone {
        trigger: Some(cx.focus_handle().tab_stop(true)),
        remaining: cx.focus_handle().tab_stop(true),
    });
    let (trigger, remaining) = cx.update(|_, cx| {
        let page = page.read(cx);
        (page.trigger.clone().unwrap(), page.remaining.clone())
    });
    focus(cx, &trigger);
    cx.update(|w, cx| Dialog::new("confirmation", "Confirm").open(w, cx));
    page.update(cx, |page, cx| {
        page.trigger = None;
        cx.notify();
    });
    press(cx, "escape");
    assert!(is_focused(cx, &remaining));
}

#[gpui::test]
fn closing_then_opening_from_the_callback_is_not_a_nested_dialog(cx: &mut TestAppContext) {
    let (opener, _, cx) = modal_harness(cx, Kind::Dialog);
    cx.update(|w, cx| {
        Dialog::new("details", "Details")
            .on_close(|w, cx| Dialog::new("import", "Import").open(w, cx))
            .open(w, cx);
    });
    press(cx, "escape");
    assert_eq!(modal_ids(cx), ["import"]);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    assert!(is_focused(cx, &opener));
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
fn a_scrim_click_closes_the_details(cx: &mut TestAppContext) {
    let (open, log, cx) = modal_harness(cx, Kind::Details);

    press(cx, "enter");
    assert_eq!(modal_ids(cx), [SharedString::from("details")]);
    // The title bar stays live above the scrim: a click there closes nothing.
    click(cx, px(8.), size::TITLE_BAR - px(8.));
    assert_eq!(modal_ids(cx), [SharedString::from("details")]);
    let dialog = bounds(cx, "modal-surface");
    let viewport = cx.update(|w, _| w.viewport_size());
    assert!((dialog.center().x - viewport.width / 2.).abs() <= px(1.));
    assert!((dialog.center().y - (viewport.height + size::TITLE_BAR) / 2.).abs() <= px(1.));
    assert!(dialog.right() < viewport.width);
    assert!(cx.debug_bounds("dialog-top-highlight").is_some());
    click(cx, px(8.), size::TITLE_BAR + px(8.));
    assert!(modal_ids(cx).is_empty());
    assert_eq!(log.entries(), ["closed"]);
    assert!(is_focused(cx, &open));
}

/// A protected subtree must contribute no paint at all while its parent is
/// under a dialog. It is not enough to cover the result with another image.
struct Protected(Rc<Cell<usize>>);

impl Render for Protected {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let draws = self.0.clone();
        gpui::div().child(skillport_desktop::ui::sensitive_content(
            gpui::canvas(|_, _, _| (), move |_, _, _, _| draws.set(draws.get() + 1))
                .w(px(100.))
                .h(px(32.)),
        ))
    }
}

#[gpui::test]
fn protected_content_is_excluded_before_paint_and_restored_on_pop(cx: &mut TestAppContext) {
    use skillport_desktop::ui::{GlassFailure, OverlayLayer};

    let (_, cx) = mount(cx, |_, _| Empty);
    let draws = Rc::new(Cell::new(0));
    cx.update(|window, cx| {
        Dialog::new("protected", "Parent")
            .closable()
            .dismiss_on_backdrop()
            .body(cx.new(|_| Protected(draws.clone())))
            .open(window, cx);
    });
    redraw(cx);
    let before = draws.get();
    assert!(before > 0);
    cx.update(|window, cx| Dialog::new("child", "Child").open(window, cx));
    redraw(cx);
    cx.simulate_resize(gpui::size(px(950.), px(760.)));
    redraw(cx);
    assert_eq!(draws.get(), before);
    cx.update(|window, cx| {
        let layer = OverlayLayer::of(window, cx).unwrap();
        let stats = layer.read(cx).glass_stats(window);
        assert_eq!(stats.failure, Some(GlassFailure::Solid));
        assert_eq!(
            (
                stats.captures,
                stats.active_sessions,
                stats.in_flight,
                stats.textures
            ),
            (0, 0, 0, 0)
        );
        assert!(stats.foreground.is_some() && stats.ready.is_none());
        assert_eq!(layer.read(cx).glass_stats(window), stats);
    });
    press(cx, "escape");
    redraw(cx);
    assert!(draws.get() > before);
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

struct ClosableHarness {
    open: FocusHandle,
    locked: Rc<Cell<bool>>,
    dismiss_on_backdrop: bool,
    tall_body: bool,
    log: Log,
}

struct TallBody;

impl Render for TallBody {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div().flex_shrink_0().w_full().h(px(1800.)).child(
            gpui::div()
                .debug_selector(|| "tall-body-top".into())
                .h(px(32.))
                .child("tall-dialog-content"),
        )
    }
}

impl Render for ClosableHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let log = self.log.clone();
        let locked = self.locked.clone();
        let dismiss_on_backdrop = self.dismiss_on_backdrop;
        let tall_body = self.tall_body;
        gpui::div().size_full().child(
            Button::new("open-closable", "Open Closable")
                .track_focus(&self.open)
                .on_click(move |_, window, cx| {
                    let mut modal = Dialog::new("closable-modal", "Update Center")
                        .closable()
                        .width(size::UPDATE_DIALOG_W)
                        .lock_while(locked.clone())
                        .action(DialogAction::cancel())
                        .action(
                            DialogAction::new("apply", "Apply", log.recorder("apply")).primary(),
                        )
                        .on_close(log.recorder("closed"));
                    if dismiss_on_backdrop {
                        modal = modal.dismiss_on_backdrop();
                    }
                    if tall_body {
                        let body = cx.new(|_| TallBody);
                        modal = modal.body(body);
                    } else {
                        modal = modal.text("Centered glass dialog body.");
                    }
                    modal.open(window, cx);
                }),
        )
    }
}

#[gpui::test]
fn closable_dialog_supports_header_close_backdrop_guard_escape_and_focus_restore(
    cx: &mut TestAppContext,
) {
    let log = Log::default();
    let locked = Rc::new(Cell::new(false));
    let recorder = log.clone();
    let lock_flag = locked.clone();
    let (view, cx) = mount(cx, move |_, cx| ClosableHarness {
        open: cx.focus_handle(),
        locked: lock_flag,
        dismiss_on_backdrop: true,
        tall_body: false,
        log: recorder,
    });
    let open = cx.update(|_, cx| view.read(cx).open.clone());
    focus(cx, &open);

    // 1. Open and close via header close button.
    press(cx, "enter");
    assert_eq!(modal_ids(cx), [SharedString::from("closable-modal")]);
    assert!(!is_focused(cx, &open));
    let close_rect = bounds(cx, "dialog-close");
    click(cx, close_rect.center().x, close_rect.center().y);
    assert!(modal_ids(cx).is_empty());
    assert_eq!(log.entries(), ["closed"]);
    assert!(
        is_focused(cx, &open),
        "focus returns to opener after header close"
    );

    // 2. Clicking inside the dialog surface does NOT trigger backdrop dismiss,
    //    while clicking the scrim outside the dialog closes and restores focus.
    press(cx, "enter");
    let surface_rect = bounds(cx, "modal-surface");
    click(cx, surface_rect.center().x, surface_rect.center().y);
    assert_eq!(
        modal_ids(cx),
        [SharedString::from("closable-modal")],
        "clicking inside dialog surface must not dismiss"
    );
    click(cx, px(4.), size::TITLE_BAR + px(8.));
    assert!(modal_ids(cx).is_empty());
    assert_eq!(log.entries(), ["closed", "closed"]);
    assert!(
        is_focused(cx, &open),
        "focus returns to opener after scrim dismiss"
    );

    // 3. Escape closes and restores focus.
    press(cx, "enter");
    cx.simulate_keystrokes("escape");
    assert!(modal_ids(cx).is_empty());
    assert_eq!(log.entries(), ["closed", "closed", "closed"]);
    assert!(is_focused(cx, &open));
}

#[gpui::test]
fn closable_dialog_honors_lock_while_and_traps_focus_cycle(cx: &mut TestAppContext) {
    let log = Log::default();
    let locked = Rc::new(Cell::new(true));
    let recorder = log.clone();
    let lock_flag = locked.clone();
    let (view, cx) = mount(cx, move |_, cx| ClosableHarness {
        open: cx.focus_handle(),
        locked: lock_flag,
        dismiss_on_backdrop: true,
        tall_body: false,
        log: recorder,
    });
    let open = cx.update(|_, cx| view.read(cx).open.clone());
    focus(cx, &open);

    press(cx, "enter");
    assert_eq!(modal_ids(cx), [SharedString::from("closable-modal")]);

    // While locked: header close button, scrim click, and Esc must all stay blocked.
    let close_rect = bounds(cx, "dialog-close");
    click(cx, close_rect.center().x, close_rect.center().y);
    assert_eq!(modal_ids(cx), [SharedString::from("closable-modal")]);
    click(cx, px(4.), size::TITLE_BAR + px(8.));
    assert_eq!(modal_ids(cx), [SharedString::from("closable-modal")]);
    cx.simulate_keystrokes("escape");
    assert_eq!(modal_ids(cx), [SharedString::from("closable-modal")]);

    // Focus stays trapped inside the dialog across repeated Tab presses.
    press(cx, "tab tab tab tab");
    assert!(
        !is_focused(cx, &open),
        "Tab must stay inside closable dialog"
    );

    // Unlock and verify header close button works and restores focus.
    locked.set(false);
    let close_rect = bounds(cx, "dialog-close");
    click(cx, close_rect.center().x, close_rect.center().y);
    assert!(modal_ids(cx).is_empty());
    assert_eq!(log.entries(), ["closed"]);
    assert!(is_focused(cx, &open));
}

#[gpui::test]
fn closable_dialog_clamps_width_and_height_to_viewport_with_scroll_body(cx: &mut TestAppContext) {
    let log = Log::default();
    let locked = Rc::new(Cell::new(false));
    let recorder = log.clone();
    let (view, cx) = mount(cx, move |_, cx| ClosableHarness {
        open: cx.focus_handle(),
        locked,
        dismiss_on_backdrop: true,
        tall_body: true,
        log: recorder,
    });
    cx.update(|window, _| window.resize(gpui::size(px(760.), px(480.))));
    let open = cx.update(|_, cx| view.read(cx).open.clone());
    focus(cx, &open);

    press(cx, "enter");
    let surface_rect = bounds(cx, "modal-surface");
    let body_rect = bounds(cx, "dialog-body");
    assert!(
        surface_rect.size.width <= px(760.) - size::DIALOG_VIEWPORT_MARGIN + px(1.),
        "wide dialog must clamp to narrow viewport: {surface_rect:?}"
    );
    assert!(
        surface_rect.origin.y >= size::TITLE_BAR,
        "dialog must sit below title bar: {surface_rect:?}"
    );
    assert!(
        surface_rect.bottom() <= px(480.),
        "tall dialog must not overflow viewport bottom: {surface_rect:?}"
    );
    assert!(
        body_rect.size.height < px(1800.) && body_rect.size.height > px(0.),
        "body scroll container must clamp tall content: {body_rect:?}"
    );
    let top_before = bounds(cx, "tall-body-top").origin.y;
    cx.simulate_event(ScrollEvent {
        position: body_rect.center(),
        delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-300.))),
        ..Default::default()
    });
    redraw(cx);
    redraw(cx);
    let top_after = bounds(cx, "tall-body-top").origin.y;
    assert!(
        top_after < top_before,
        "2.2 closable dialog-body must scroll outer content: before={top_before:?}, after={top_after:?}"
    );
}

struct ShortBody;

impl Render for ShortBody {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div().size_full().flex().flex_col().child(
            gpui::div()
                .debug_selector(|| "fixed-body-top".into())
                .h(px(40.))
                .child("short-content"),
        )
    }
}

struct FixedHeightHarness {
    open: FocusHandle,
    locked: Rc<Cell<bool>>,
    tall_body: bool,
    log: Log,
}

impl Render for FixedHeightHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let log = self.log.clone();
        let locked = self.locked.clone();
        let tall_body = self.tall_body;
        gpui::div().size_full().child(
            Button::new("open-fixed", "Open Fixed")
                .track_focus(&self.open)
                .on_click(move |_, window, cx| {
                    let body: gpui::AnyView = if tall_body {
                        cx.new(|_| TallBody).into()
                    } else {
                        cx.new(|_| ShortBody).into()
                    };
                    Dialog::new("fixed-modal", "Workbench")
                        .closable()
                        .fixed_height()
                        .dismiss_on_backdrop()
                        .width(size::UPDATE_DIALOG_W)
                        .max_height(size::UPDATE_DIALOG_MAX_H)
                        .lock_while(locked.clone())
                        .body(body)
                        .on_close(log.recorder("closed"))
                        .open(window, cx);
                }),
        )
    }
}

#[gpui::test]
fn fixed_height_dialog_matches_clamped_height_without_outer_body_scroll(cx: &mut TestAppContext) {
    let log = Log::default();
    let locked = Rc::new(Cell::new(false));
    let (view, cx) = mount(cx, move |_, cx| FixedHeightHarness {
        open: cx.focus_handle(),
        locked,
        tall_body: false,
        log,
    });
    let open = cx.update(|_, cx| view.read(cx).open.clone());
    focus(cx, &open);
    press(cx, "enter");

    for (vw, vh, expected_w, expected_h) in [
        (760., 480., 728., 408.),
        (1024., 640., 992., 568.),
        (1920., 1080., 1024., 760.),
    ] {
        let viewport = gpui::size(px(vw), px(vh));
        cx.simulate_resize(viewport);
        redraw(cx);
        let expected = clamp_dialog_size(
            viewport,
            size::UPDATE_DIALOG_W,
            Some(size::UPDATE_DIALOG_MAX_H),
        );
        assert_eq!(expected.width, px(expected_w));
        assert_eq!(expected.height, px(expected_h));
        let surface = bounds(cx, "modal-surface");
        assert!(
            (surface.size.width - expected.width).abs() <= px(1.),
            "viewport {vw}x{vh} width: got {:?}, expected {:?}",
            surface.size.width,
            expected.width
        );
        assert!(
            (surface.size.height - expected.height).abs() <= px(1.),
            "viewport {vw}x{vh} fixed height even for short body: got {:?}, expected {:?}",
            surface.size.height,
            expected.height
        );
    }

    // Reopen with a tall body and verify dialog-body does NOT scroll on its own.
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    view.update(cx, |h, cx| {
        h.tall_body = true;
        cx.notify();
    });
    cx.simulate_resize(gpui::size(px(1024.), px(640.)));
    redraw(cx);
    focus(cx, &open);
    press(cx, "enter");

    let surface = bounds(cx, "modal-surface");
    assert!((surface.size.height - px(568.)).abs() <= px(1.));
    let body_rect = bounds(cx, "dialog-body");
    let top_before = bounds(cx, "tall-body-top").origin.y;
    cx.simulate_event(ScrollEvent {
        position: body_rect.center(),
        delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-300.))),
        ..Default::default()
    });
    redraw(cx);
    redraw(cx);
    let top_after = bounds(cx, "tall-body-top").origin.y;
    assert_eq!(
        top_after, top_before,
        "fixed-height dialog-body must not scroll by itself"
    );
}

/// Hosted view that switches its own dialog between two heights.
struct ResizingBody {
    height: Rc<Cell<Pixels>>,
    switch: FocusHandle,
}

impl Render for ResizingBody {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let height = self.height.clone();
        gpui::div().size_full().child(
            Button::new("switch-height", "Switch height")
                .track_focus(&self.switch)
                .on_click(move |_, window, cx| {
                    let compact = height.get() == px(480.);
                    height.set(px(if compact { 760. } else { 480. }));
                    notify_modal(window, cx);
                }),
        )
    }
}

#[gpui::test]
fn hosted_view_changes_the_dialog_height_while_open(cx: &mut TestAppContext) {
    let locked = Rc::new(Cell::new(false));
    let (view, cx) = mount(cx, move |_, cx| FixedHeightHarness {
        open: cx.focus_handle(),
        locked,
        tall_body: false,
        log: Log::default(),
    });
    let opener = cx.update(|_, cx| view.read(cx).open.clone());
    focus(cx, &opener);
    let switch = cx.update(|window, cx| {
        let switch = cx.focus_handle();
        let height = Rc::new(Cell::new(px(480.)));
        let body = cx.new(|_| ResizingBody {
            height: height.clone(),
            switch: switch.clone(),
        });
        Dialog::new("resizing-modal", "Workbench")
            .fixed_height()
            .width(size::UPDATE_DIALOG_W)
            .height_from(height)
            .body(body)
            .open(window, cx);
        switch
    });
    focus(cx, &switch);

    // Compact, then workbench, then compact again, without reopening.
    let compact = [408., 480., 480.];
    let workbench = [408., 568., 760.];
    for (round, heights) in [compact, workbench, compact].into_iter().enumerate() {
        if round > 0 {
            press(cx, "enter");
        }
        assert!(
            is_focused(cx, &switch),
            "round {round}: resizing keeps the focus"
        );
        for ((vw, vh), expected_h) in [(760., 480.), (1024., 640.), (1920., 1080.)]
            .into_iter()
            .zip(heights)
        {
            cx.simulate_resize(gpui::size(px(vw), px(vh)));
            redraw(cx);
            let surface = bounds(cx, "modal-surface");
            let label = format!("round {round} @ {vw}x{vh}: {surface:?}");
            assert!(
                (surface.size.height - px(expected_h)).abs() <= px(1.),
                "expected height {expected_h}, {label}"
            );
            let center_y = (px(vh) + size::TITLE_BAR) / 2.;
            assert!(
                (surface.center().x - px(vw / 2.)).abs() <= px(1.)
                    && (surface.center().y - center_y).abs() <= px(1.),
                "not centred below the title bar, {label}"
            );
            assert!(
                surface.origin.y >= size::TITLE_BAR && surface.bottom() <= px(vh),
                "overflows the viewport, {label}"
            );
        }
        // Two stops: the header close button and the switch.
        press(cx, "tab");
        assert!(!is_focused(cx, &switch) && !is_focused(cx, &opener));
        press(cx, "tab");
        assert!(is_focused(cx, &switch), "round {round}: Tab stays trapped");
    }

    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    assert!(is_focused(cx, &opener));
}

#[gpui::test]
fn fixed_height_dialog_traps_focus_honors_lock_and_restores_focus(cx: &mut TestAppContext) {
    let log = Log::default();
    let locked = Rc::new(Cell::new(true));
    let recorder = log.clone();
    let lock_flag = locked.clone();
    let (view, cx) = mount(cx, move |_, cx| FixedHeightHarness {
        open: cx.focus_handle(),
        locked: lock_flag,
        tall_body: false,
        log: recorder,
    });
    let open = cx.update(|_, cx| view.read(cx).open.clone());
    focus(cx, &open);
    press(cx, "enter");
    assert_eq!(modal_ids(cx), [SharedString::from("fixed-modal")]);

    // Locked: close button, scrim, and Esc all stay blocked.
    let close_rect = bounds(cx, "dialog-close");
    click(cx, close_rect.center().x, close_rect.center().y);
    assert_eq!(modal_ids(cx), [SharedString::from("fixed-modal")]);
    click(cx, px(4.), size::TITLE_BAR + px(8.));
    assert_eq!(modal_ids(cx), [SharedString::from("fixed-modal")]);
    cx.simulate_keystrokes("escape");
    assert_eq!(modal_ids(cx), [SharedString::from("fixed-modal")]);

    // Focus stays trapped inside the fixed-height dialog.
    press(cx, "tab tab tab");
    assert!(!is_focused(cx, &open));

    // Unlock: Esc closes and restores focus to opener.
    locked.set(false);
    cx.simulate_keystrokes("escape");
    assert!(modal_ids(cx).is_empty());
    assert_eq!(log.entries(), ["closed"]);
    assert!(is_focused(cx, &open));
}

#[gpui::test]
fn dialog_keeps_the_lock_every_close_path_and_focus(cx: &mut TestAppContext) {
    let locked = Rc::new(Cell::new(false));
    let log = Log::default();
    let (view, cx) = mount(cx, |_, cx| FixedHeightHarness {
        open: cx.focus_handle(),
        locked: Rc::default(),
        tall_body: false,
        log: Log::default(),
    });
    let opener = cx.update(|_, cx| view.read(cx).open.clone());
    let only = [SharedString::from("workbench")];

    for backdrop in [Backdrop::Mica, Backdrop::Opaque] {
        let mode = Mode::Dark;
        cx.update(|_, cx| set_appearance(Appearance { backdrop, mode }, cx));
        for path in ["button", "scrim", "escape"] {
            focus(cx, &opener);
            locked.set(true);
            cx.update(|window, cx| {
                Dialog::new("workbench", "Workbench")
                    .fixed_height()
                    .dismiss_on_backdrop()
                    .width(size::UPDATE_DIALOG_W)
                    .max_height(size::UPDATE_DIALOG_COMPACT_H)
                    .lock_while(locked.clone())
                    .body(cx.new(|_| ShortBody))
                    .on_close(log.recorder("closed"))
                    .open(window, cx)
            });
            let close = |cx: &mut gpui::VisualTestContext, path: &str| match path {
                "button" => {
                    let center = bounds(cx, "dialog-close").center();
                    click(cx, center.x, center.y);
                }
                "scrim" => click(cx, px(4.), size::TITLE_BAR + px(8.)),
                _ => press(cx, "escape"),
            };
            for blocked in ["button", "scrim", "escape"] {
                close(cx, blocked);
                assert_eq!(modal_ids(cx), only, "{backdrop:?}: locked {blocked}");
            }
            press(cx, "tab tab tab");
            assert!(!is_focused(cx, &opener), "{backdrop:?}: Tab stays trapped");
            assert!(log.entries().is_empty());

            locked.set(false);
            cx.update(notify_modal);
            close(cx, path);
            assert!(modal_ids(cx).is_empty(), "{backdrop:?}: {path}");
            assert_eq!(log.take(), ["closed"], "{backdrop:?}: {path}");
            assert!(is_focused(cx, &opener), "{backdrop:?}: {path}");
        }
    }
}

/// A lower modal keeps its place: the focused control and the scroll offset.
#[gpui::test]
fn details_under_another_dialog_keeps_focus_and_scroll(cx: &mut TestAppContext) {
    let (_, cx) = mount(cx, |_, _| Empty);
    for backdrop in [Backdrop::Opaque, Backdrop::Mica] {
        let mode = Mode::Light;
        cx.update(|_, cx| set_appearance(Appearance { backdrop, mode }, cx));
        let label = format!("{backdrop:?}");
        let inner = cx.update(|window, cx| {
            let inner = cx.focus_handle();
            Dialog::new("lower", "Lower")
                .closable()
                .dismiss_on_backdrop()
                .body(cx.new(|_| TallDetails(inner.clone())))
                .open(window, cx);
            inner
        });
        let details = bounds(cx, "modal-surface");
        cx.simulate_event(ScrollEvent {
            position: details.center(),
            delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-120.))),
            ..Default::default()
        });
        let scrolled = bounds(cx, "details-probe");
        focus(cx, &inner);

        cx.update(|window, cx| Dialog::new("upper", "Upper").closable().open(window, cx));
        redraw(cx);
        assert_eq!(
            bounds(cx, "details-probe"),
            scrolled,
            "{label}: lower details remains in place"
        );
        assert!(
            !is_focused(cx, &inner),
            "{label}: lower details is inactive"
        );
        press(cx, "escape");
        assert_eq!(modal_ids(cx), [SharedString::from("lower")], "{label}");
        assert_eq!(bounds(cx, "details-probe"), scrolled, "{label}: scroll");
        assert!(is_focused(cx, &inner), "{label}: focus");
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty(), "{label}");
    }
}

/// The control that gets the focus back can go away, for example when the details
/// reloads after the upper dialog saved something.
#[gpui::test]
fn a_modal_takes_the_focus_when_its_focused_control_goes_away(cx: &mut TestAppContext) {
    let (_, cx) = mount(cx, |_, _| Empty);
    let (body, inner) = cx.update(|window, cx| {
        let inner = cx.focus_handle();
        let body = cx.new(|_| ReloadingDetails(Some(inner.clone())));
        Dialog::new("lower", "Lower")
            .closable()
            .dismiss_on_backdrop()
            .body(body.clone())
            .open(window, cx);
        (body, inner)
    });
    redraw(cx);
    focus(cx, &inner);
    cx.update(|window, cx| Dialog::new("upper", "Upper").closable().open(window, cx));
    redraw(cx);
    press(cx, "escape");
    assert!(is_focused(cx, &inner));

    drop(inner);
    body.update(cx, |details, cx| {
        details.0 = None;
        cx.notify();
    });
    redraw(cx);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty(), "Esc still reaches the details");
}

struct ReloadingDetails(Option<FocusHandle>);

impl Render for ReloadingDetails {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let button = self
            .0
            .as_ref()
            .map(|focus| Button::new("inner", "Inner").track_focus(focus));
        gpui::div().children(button)
    }
}

struct TallDetails(FocusHandle);

impl Render for TallDetails {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div().flex_shrink_0().h(px(1800.)).pt(px(300.)).child(
            gpui::div()
                .debug_selector(|| "details-probe".into())
                .child(Button::new("inner", "Inner").track_focus(&self.0)),
        )
    }
}

struct MergedHeaderBody {
    key: SharedString,
    header_action: FocusHandle,
    body_action: FocusHandle,
}

impl Render for MergedHeaderBody {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        gpui::div()
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .child(
                gpui::div()
                    .debug_selector(|| "merged-header".into())
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .h(size::DIALOG_HEADER_H)
                    .flex_shrink_0()
                    .child("Custom Skill Header")
                    .child(
                        gpui::div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .child(
                                Button::new("merged-extra", "Install")
                                    .track_focus(&self.header_action),
                            )
                            .child(dialog_close_button(self.key.clone(), window, cx)),
                    ),
            )
            .child(
                gpui::div().flex_1().min_h_0().child(
                    Button::new("merged-body", "Body Action").track_focus(&self.body_action),
                ),
            )
    }
}

#[gpui::test]
fn merged_header_dialog_clamps_highlights_traps_focus_locks_and_restores_focus(
    cx: &mut TestAppContext,
) {
    let locked = Rc::new(Cell::new(false));
    let log = Log::default();
    let (view, cx) = mount(cx, |_, cx| FixedHeightHarness {
        open: cx.focus_handle(),
        locked: Rc::default(),
        tall_body: false,
        log: Log::default(),
    });
    let opener = cx.update(|_, cx| view.read(cx).open.clone());
    let only = [SharedString::from("merged-modal")];

    for (backdrop, fixed_first) in [(Backdrop::Mica, true), (Backdrop::Opaque, false)] {
        let appearance = Appearance {
            backdrop,
            mode: Mode::Dark,
        };
        cx.update(|_, cx| set_appearance(appearance, cx));
        let tokens = appearance.tokens();

        for path in ["button", "scrim", "escape"] {
            focus(cx, &opener);
            locked.set(true);
            let (header_action, body_action) = cx.update(|window, cx| {
                let header_action = cx.focus_handle();
                let body_action = cx.focus_handle();
                let body = cx.new(|_| MergedHeaderBody {
                    key: "merged-modal".into(),
                    header_action: header_action.clone(),
                    body_action: body_action.clone(),
                });
                let base = Dialog::new("merged-modal", "Fallback Title");
                let modal = if fixed_first {
                    base.fixed_height().merged_header()
                } else {
                    base.merged_header().fixed_height()
                };
                modal
                    .dismiss_on_backdrop()
                    .width(px(1120.))
                    .max_height(px(760.))
                    .lock_while(locked.clone())
                    .body(body)
                    .on_close(log.recorder("closed"))
                    .open(window, cx);
                (header_action, body_action)
            });

            // Viewport clamping across 760x480, 1024x640, and 1920x1080.
            for (vw, vh, want_w, want_h) in [
                (760., 480., 728., 408.),
                (1024., 640., 992., 568.),
                (1920., 1080., 1120., 760.),
            ] {
                cx.simulate_resize(gpui::size(px(vw), px(vh)));
                redraw(cx);
                let surface = bounds(cx, "modal-surface");
                let header = bounds(cx, "merged-header");
                let rim = bounds(cx, "dialog-top-highlight");
                assert!(
                    (surface.size.width - px(want_w)).abs() <= px(1.)
                        && (surface.size.height - px(want_h)).abs() <= px(1.),
                    "{backdrop:?} {vw}x{vh}: got {:?}, want {want_w}x{want_h}",
                    surface.size
                );
                assert!(
                    (header.origin.y - surface.origin.y).abs() <= px(2.),
                    "{backdrop:?}: merged header must sit at top of modal-surface (no outer header strip): header={header:?}, surface={surface:?}"
                );
                assert!(
                    (rim.size.height - size::HAIRLINE).abs() <= px(0.5)
                        && (rim.origin.y - surface.origin.y).abs() <= px(2.),
                    "{backdrop:?}: 1 px top specular highlight must stay at top edge: rim={rim:?}, surface={surface:?}"
                );
                let has_rim_fill = cx.update(|window, _| {
                    window
                        .painted_quads()
                        .iter()
                        .filter_map(|q| q.background.as_solid())
                        .any(|fill| fill == gpui::Hsla::from(tokens.dialog_top_highlight()))
                });
                assert!(
                    has_rim_fill,
                    "{backdrop:?}: top highlight fill must be painted"
                );
            }

            let close = |cx: &mut gpui::VisualTestContext, how: &str| match how {
                "button" => {
                    let center = bounds(cx, "dialog-close").center();
                    click(cx, center.x, center.y);
                }
                "scrim" => click(cx, px(4.), size::TITLE_BAR + px(8.)),
                _ => press(cx, "escape"),
            };

            // Locked: every close path stays blocked.
            for blocked in ["button", "scrim", "escape"] {
                close(cx, blocked);
                assert_eq!(modal_ids(cx), only, "{backdrop:?}: locked {blocked}");
            }
            assert!(log.entries().is_empty());

            // Focus trap: Tab cycles strictly inside the merged-header dialog.
            focus(cx, &header_action);
            press(cx, "tab");
            assert!(
                is_focused(cx, &body_action),
                "{backdrop:?}: Tab moves into body"
            );
            press(cx, "tab");
            assert!(
                is_focused(cx, &header_action) && !is_focused(cx, &opener),
                "{backdrop:?}: Tab wraps inside locked merged-header dialog"
            );

            // Unlock: close button joins Tab order and every close path restores focus.
            locked.set(false);
            cx.update(notify_modal);
            redraw(cx);
            press(cx, "tab");
            assert!(
                !is_focused(cx, &header_action)
                    && !is_focused(cx, &body_action)
                    && !is_focused(cx, &opener),
                "{backdrop:?}: unlocked dialog-close becomes a Tab stop"
            );

            close(cx, path);
            assert!(modal_ids(cx).is_empty(), "{backdrop:?}: {path}");
            assert_eq!(log.take(), ["closed"], "{backdrop:?}: {path}");
            assert!(
                is_focused(cx, &opener),
                "{backdrop:?}: {path} restores focus"
            );
        }
    }
}

/// A page other than Central on the shared bulk dock: a platform list, a count
/// and two actions.
struct DockPage {
    list: gpui::Entity<CardList<PlatformCard>>,
    dock: gpui::Entity<BulkDock<PlatformCard>>,
    log: Log,
}

impl DockPage {
    fn new(log: Log, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let cards = (0..30)
            .map(|index| {
                PlatformCard::new(
                    CardCore::new(format!("k{index}"), format!("Skill {index}")),
                    PlatformRef::new("claude-code", "Claude Code"),
                )
            })
            .collect();
        let list = cx.new(|cx| {
            let mut list = CardList::new("dock-cards", Presentation::List, cx).selectable();
            list.set_cards(cards, cx);
            list
        });
        let dock = cx.new(|cx| BulkDock::new(list.clone(), window, cx));
        dock.update(cx, |dock, cx| dock.set_ready(true, cx));
        cx.observe(&list, |_, _, cx| cx.notify()).detach();
        Self { list, dock, log }
    }
}

impl Render for DockPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let log = self.log.clone();
        let dock = BulkDock::frame(&self.dock, "demo", "Bulk actions", cx).map(|frame| {
            frame.count("Selected").action(
                "install",
                Button::new("install", "Install the selected skills")
                    .on_click(move |_, window, cx| log.recorder("install")(window, cx)),
            )
        });
        gpui::div()
            .debug_selector(|| "demo-results".into())
            .relative()
            .size_full()
            .child(self.list.clone())
            .children(dock)
    }
}

#[gpui::test]
fn bulk_dock_frame_serves_any_card_list_with_clearance_and_toast_lift(cx: &mut TestAppContext) {
    let log = Log::default();
    let page_log = log.clone();
    let (page, cx) = mount(cx, |window, cx| DockPage::new(page_log, window, cx));
    cx.simulate_resize(gpui::size(px(700.), px(600.)));
    let tap = |cx: &mut gpui::VisualTestContext, id: &'static str| {
        let center = bounds(cx, id).center();
        click(cx, center.x, center.y);
    };
    let clearance = |cx: &mut gpui::VisualTestContext| {
        page.read_with(cx, |page, cx| page.list.read(cx).bottom_clearance())
    };
    cx.update(|window, cx| Toast::success("Saved").persistent().push(window, cx));
    let resting = bounds(cx, "toast");
    assert!(cx.debug_bounds("demo-bulk-dock").is_none());
    assert_eq!(clearance(cx), Pixels::ZERO);

    tap(cx, "skill-card-select-k0");
    let dock = bounds(cx, "demo-bulk-dock");
    let results = bounds(cx, "demo-results");
    assert_eq!(results.bottom() - dock.bottom(), px(16.));
    assert!((f32::from(dock.center().x) - f32::from(results.center().x)).abs() <= 1.);
    assert_eq!(clearance(cx), size::BULK_DOCK_CLEARANCE);
    assert!(bounds(cx, "toast").bottom() <= dock.top());
    assert!(
        bounds(cx, "demo-bulk-count").right() <= bounds(cx, "demo-bulk-install").left()
            && bounds(cx, "demo-bulk-install").right() <= bounds(cx, "demo-bulk-clear").left()
    );
    tap(cx, "demo-bulk-install");
    assert_eq!(log.take(), ["install"]);

    // Narrow: the actions wrap inside the inset and the clearance grows.
    cx.simulate_resize(gpui::size(px(260.), px(600.)));
    redraw(cx);
    redraw(cx);
    let wrapped = bounds(cx, "demo-bulk-dock");
    assert!(wrapped.left() >= px(16.) - px(0.5) && wrapped.right() <= px(244.5));
    assert!(wrapped.size.height > dock.size.height);
    assert!(clearance(cx) > size::BULK_DOCK_CLEARANCE);
    assert!(
        clearance(cx) >= results.bottom() - wrapped.top(),
        "the last card can scroll clear of the wrapped dock"
    );
    cx.simulate_resize(gpui::size(px(700.), px(600.)));
    redraw(cx);
    redraw(cx);

    // Any modal resets the toast; closing it lifts the toast again.
    cx.update(|window, cx| {
        Dialog::new("confirm", "Sure?")
            .action(DialogAction::cancel())
            .open(window, cx)
    });
    assert_eq!(bounds(cx, "toast").bottom(), resting.bottom());
    press(cx, "escape");
    assert!(bounds(cx, "toast").bottom() <= bounds(cx, "demo-bulk-dock").top());

    // Losing the data hides the dock even with a selection; clearing does too.
    page.update(cx, |page, cx| {
        page.dock.update(cx, |dock, cx| dock.set_ready(false, cx))
    });
    redraw(cx);
    assert!(cx.debug_bounds("demo-bulk-dock").is_none());
    assert_eq!(clearance(cx), Pixels::ZERO);
    page.update(cx, |page, cx| {
        page.dock.update(cx, |dock, cx| dock.set_ready(true, cx))
    });
    tap(cx, "demo-bulk-clear");
    assert!(cx.debug_bounds("demo-bulk-dock").is_none());
    assert_eq!(clearance(cx), Pixels::ZERO);
    assert_eq!(bounds(cx, "toast"), resting);
}
