//! Menu and Select interaction: keyboard navigation skips disabled items,
//! Enter / Space choose, Esc dismisses, and focus returns to the trigger after
//! every close path (keyboard and mouse).

mod support;

use gpui::{
    px, AppContext as _, Context, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, Window,
};
use skillport_desktop::theme::tokens::{size, spacing};
use skillport_desktop::ui::{Button, Dialog, Menu, MenuItem, OverlayLayer, Select};
use support::ui::{bounds, click, focus, is_focused, modal_ids, mount, press, redraw, Log};

struct MenuHarness {
    trigger: FocusHandle,
    log: Log,
}

impl Render for MenuHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let item = |id: &'static str| MenuItem::new(id, id, self.log.recorder(id));
        gpui::div().size_full().child(
            gpui::div().debug_selector(|| "trigger".into()).child(
                Menu::new(
                    "menu",
                    Button::new("trigger", "Actions").track_focus(&self.trigger),
                    vec![item("alpha"), item("beta").disabled(true), item("gamma")],
                )
                .label("Actions"),
            ),
        )
    }
}

fn menu_harness(cx: &mut TestAppContext) -> (FocusHandle, Log, &mut gpui::VisualTestContext) {
    let log = Log::default();
    let recorder = log.clone();
    let (view, cx) = mount(cx, move |_, cx| MenuHarness {
        trigger: cx.focus_handle(),
        log: recorder,
    });
    let trigger = cx.update(|_, cx| view.read(cx).trigger.clone());
    (trigger, log, cx)
}

#[gpui::test]
fn keyboard_menu_skips_disabled_items_and_returns_focus(cx: &mut TestAppContext) {
    let (trigger, log, cx) = menu_harness(cx);
    focus(cx, &trigger);

    cx.simulate_keystrokes("enter");
    assert!(!is_focused(cx, &trigger), "the open menu list takes focus");
    // alpha -> (beta disabled) -> gamma
    cx.simulate_keystrokes("down enter");
    assert_eq!(log.entries(), ["gamma"]);
    assert!(
        is_focused(cx, &trigger),
        "choosing returns focus to the trigger"
    );

    cx.simulate_keystrokes("space");
    assert!(!is_focused(cx, &trigger), "Space opens the menu too");
    cx.simulate_keystrokes("escape");
    assert_eq!(log.entries(), ["gamma"], "Esc chooses nothing");
    assert!(is_focused(cx, &trigger), "Esc returns focus to the trigger");

    // End -> gamma, Up skips beta -> alpha, Space chooses.
    cx.simulate_keystrokes("enter end up space");
    assert_eq!(log.entries(), ["gamma", "alpha"]);
    assert!(is_focused(cx, &trigger));

    // Home lands on the first item; Up from it wraps to the last.
    cx.simulate_keystrokes("enter home up enter");
    assert_eq!(log.entries(), ["gamma", "alpha", "gamma"]);
}

#[gpui::test]
fn mouse_choice_returns_focus_and_disabled_items_are_inert(cx: &mut TestAppContext) {
    let (trigger, log, cx) = menu_harness(cx);
    let at = bounds(cx, "trigger");
    let x = at.left() + spacing::LG;

    click(cx, x, at.top() + spacing::SM);
    assert!(
        !is_focused(cx, &trigger),
        "a click opens the menu and focuses it"
    );
    // Rows start below the trigger: popover offset + border + list padding.
    let first_row = at.bottom() + spacing::XS + spacing::XS + size::NAV_ROW / 2.;
    click(cx, x, first_row + size::NAV_ROW * 2.);
    assert_eq!(log.entries(), ["gamma"]);
    assert!(is_focused(cx, &trigger), "a mouse choice returns focus too");

    click(cx, x, at.top() + spacing::SM);
    click(cx, x, first_row + size::NAV_ROW);
    assert_eq!(log.entries(), ["gamma"], "the disabled item does nothing");

    cx.simulate_keystrokes("escape");
    assert!(is_focused(cx, &trigger));
}

fn generation(cx: &mut VisualTestContext) -> u32 {
    cx.update(|window, cx| {
        OverlayLayer::of(window, cx)
            .unwrap()
            .read(cx)
            .glass_stats(window)
            .generation
    })
}

#[gpui::test]
fn opening_a_dialog_retires_the_deferred_page_menu_before_it_can_receive_clicks(
    cx: &mut TestAppContext,
) {
    let (trigger, log, cx) = menu_harness(cx);
    focus(cx, &trigger);
    let page = generation(cx);
    press(cx, "enter");
    let at = bounds(cx, "menu-item-gamma").center();
    assert_eq!(generation(cx), page);
    assert!(modal_ids(cx).is_empty());

    cx.update(|window, cx| Dialog::new("confirm", "Confirm").open(window, cx));
    redraw(cx);
    assert_ne!(generation(cx), page);
    click(cx, at.x, at.y);
    assert!(log.entries().is_empty(), "covered menu received a click");
    assert!(cx.debug_bounds("menu-item-gamma").is_none());
    assert_eq!(modal_ids(cx).len(), 1);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    assert!(cx.debug_bounds("menu-item-gamma").is_none());
}

struct SelectHarness {
    trigger: FocusHandle,
    selected: usize,
    log: Log,
}

impl Render for SelectHarness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let log = self.log.clone();
        gpui::div().size_full().child(
            Select::new("sort", "Sort by")
                .options(["Name".into(), "Updated".into(), "Source".into()])
                .selected(Some(self.selected))
                .track_focus(&self.trigger)
                .on_change(move |index, _, cx| {
                    log.push(format!("change:{index}"));
                    view.update(cx, |harness, cx| {
                        harness.selected = index;
                        cx.notify();
                    });
                }),
        )
    }
}

#[gpui::test]
fn select_starts_on_the_current_option_and_reports_changes(cx: &mut TestAppContext) {
    let log = Log::default();
    let recorder = log.clone();
    let (view, cx) = mount(cx, move |_, cx| SelectHarness {
        trigger: cx.focus_handle(),
        selected: 0,
        log: recorder,
    });
    let trigger = cx.update(|_, cx| view.read(cx).trigger.clone());
    focus(cx, &trigger);

    cx.simulate_keystrokes("enter down enter");
    assert_eq!(log.entries(), ["change:1"]);
    assert!(is_focused(cx, &trigger));
    support::ui::redraw(cx);

    // Re-opening highlights the current option (index 1), so Down picks 2.
    cx.simulate_keystrokes("enter down enter");
    assert_eq!(log.entries(), ["change:1", "change:2"]);
    assert_eq!(cx.update(|_, cx| view.read(cx).selected), 2);
}

#[gpui::test]
fn dialog_select_consumes_keyboard_mouse_and_outside_dismissal_first(cx: &mut TestAppContext) {
    let (opener, _, cx) = menu_harness(cx);
    focus(cx, &opener);
    let log = Log::default();
    let select = cx.update(|window, cx| {
        let body = cx.new(|cx| SelectHarness {
            trigger: cx.focus_handle(),
            selected: 0,
            log: log.clone(),
        });
        let trigger = body.read(cx).trigger.clone();
        Dialog::new("filters", "Advanced filters")
            .dismiss_on_backdrop()
            .body(body)
            .open(window, cx);
        trigger
    });
    redraw(cx);
    let parent = generation(cx);
    focus(cx, &select);
    press(cx, "enter down enter");
    assert_eq!(log.take(), ["change:1"]);
    assert!(is_focused(cx, &select));
    assert_eq!(generation(cx), parent);
    press(cx, "enter escape");
    assert_eq!(modal_ids(cx).len(), 1);
    assert!(is_focused(cx, &select));
    assert!(log.entries().is_empty());

    press(cx, "enter");
    let at = bounds(cx, "menu-item-option-2").center();
    click(cx, at.x, at.y);
    assert_eq!(log.take(), ["change:2"]);
    assert!(is_focused(cx, &select));
    press(cx, "enter");
    assert!(cx.debug_bounds("menu-item-option-2").is_some());
    click(cx, px(8.), size::TITLE_BAR + px(8.));
    assert!(cx.debug_bounds("menu-item-option-2").is_none());
    assert_eq!(
        modal_ids(cx).len(),
        1,
        "first outside click dismisses only the menu"
    );
    assert_eq!(generation(cx), parent);
    assert!(is_focused(cx, &select));

    click(cx, px(8.), size::TITLE_BAR + px(8.));
    assert!(modal_ids(cx).is_empty());
    assert!(is_focused(cx, &opener));
}
