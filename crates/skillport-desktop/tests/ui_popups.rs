//! Non-modal surfaces remain attached to the foreground that opened them.

mod support;

use std::time::Duration;

use gpui::{
    Context, InteractiveElement as _, IntoElement, Modifiers, ParentElement as _, Render,
    Styled as _, TestAppContext, VisualTestContext, Window,
};
use skillport_desktop::theme::tokens::size;
use skillport_desktop::ui::{Dialog, IconButton, IconName};
use support::ui::{bounds, click, modal_ids, mount, redraw};

struct Filters;

impl Render for Filters {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div()
            .size_full()
            .pt(size::TITLE_BAR)
            .flex()
            .items_start()
            .child(gpui::div().debug_selector(|| "filters".into()).child(
                IconButton::new("filters", IconName::Check, "Advanced filters").on_click(
                    |_, window, cx| {
                        Dialog::new("filters", "Advanced filters")
                            .closable()
                            .open(window, cx);
                    },
                ),
            ))
    }
}

fn hover(cx: &mut VisualTestContext, selector: &'static str) {
    let at = bounds(cx, selector).center();
    cx.simulate_mouse_move(at, None, Modifiers::default());
    redraw(cx);
    cx.executor().advance_clock(Duration::from_secs(1));
    redraw(cx);
}

#[gpui::test]
fn stationary_pointer_cannot_keep_a_background_tooltip_above_a_dialog(cx: &mut TestAppContext) {
    let (_, cx) = mount(cx, |_, _| Filters);
    let tip = "flat-tooltip:Advanced filters";
    hover(cx, "filters");
    assert!(cx.debug_bounds(tip).is_some());
    assert!(modal_ids(cx).is_empty());

    cx.update(|window, cx| Dialog::new("later", "Later").open(window, cx));
    redraw(cx);
    assert!(
        cx.debug_bounds(tip).is_none(),
        "covered trigger still paints"
    );
    cx.simulate_keystrokes("escape");
    redraw(cx);
    assert!(modal_ids(cx).is_empty());
    assert!(cx.debug_bounds(tip).is_none());
}

#[gpui::test]
fn clicking_before_the_hover_delay_cancels_the_old_tip_not_dialog_tips(cx: &mut TestAppContext) {
    let (_, cx) = mount(cx, |_, _| Filters);
    let at = bounds(cx, "filters").center();
    cx.simulate_mouse_move(at, None, Modifiers::default());
    click(cx, at.x, at.y);
    assert_eq!(modal_ids(cx), [gpui::SharedString::from("filters")]);
    cx.executor().advance_clock(Duration::from_secs(1));
    redraw(cx);
    let tip = "flat-tooltip:Advanced filters";
    assert!(
        cx.debug_bounds(tip).is_none(),
        "pending trigger still paints"
    );
    hover(cx, "filters");
    assert!(cx.debug_bounds(tip).is_none());
    hover(cx, "dialog-close");
    assert!(cx.debug_bounds("flat-tooltip:Close").is_some());
    cx.simulate_keystrokes("escape");
    redraw(cx);
    assert!(modal_ids(cx).is_empty());
    assert!(cx.debug_bounds("flat-tooltip:Close").is_none());
    hover(cx, "filters");
    assert!(cx.debug_bounds(tip).is_some());
}
