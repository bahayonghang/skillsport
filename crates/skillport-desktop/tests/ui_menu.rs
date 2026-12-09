//! Menu and Select interaction: keyboard navigation skips disabled items,
//! Enter / Space choose, Esc dismisses, and focus returns to the trigger after
//! every close path (keyboard and mouse).

mod support;

use gpui::{
    Context, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Styled as _, TestAppContext, Window,
};
use skillport_desktop::theme::tokens::{size, spacing};
use skillport_desktop::ui::{Button, Menu, MenuItem, Select};
use support::ui::{bounds, click, focus, is_focused, mount, Log};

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
