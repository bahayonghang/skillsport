//! Keyboard contract of the simple controls: Enter / Space activate a focused
//! button or toggle, Tab skips disabled controls, the segmented control moves
//! its selection with the arrow keys and keeps one roving tab stop.

mod support;

use gpui::{
    Context, FocusHandle, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    Window,
};
use skillport_desktop::ui::{Button, Checkbox, IconButton, IconName, Segmented, Switch};
use support::ui::{bounds, focus, is_focused, mount, press, Log};

struct Controls {
    go: FocusHandle,
    off: FocusHandle,
    more: FocusHandle,
    check: FocusHandle,
    switch: FocusHandle,
    checked: bool,
    on: bool,
    view: usize,
    source: usize,
    log: Log,
}

impl Render for Controls {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let log = self.log.clone();
        let entity = cx.entity();
        let (check_view, switch_view, seg_view, filter_view) =
            (entity.clone(), entity.clone(), entity.clone(), entity);
        let (check_log, switch_log, seg_log, filter_log, more_log) = (
            log.clone(),
            log.clone(),
            log.clone(),
            log.clone(),
            log.clone(),
        );
        gpui::div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                Button::new("go", "Go")
                    .primary()
                    .track_focus(&self.go)
                    .on_click(move |_, _, _| log.push("go")),
            )
            .child(
                Button::new("off", "Off")
                    .disabled(true)
                    .track_focus(&self.off)
                    .on_click(|_, _, _| panic!("a disabled button never clicks")),
            )
            .child(
                IconButton::new("more", IconName::Ellipsis, "More")
                    .track_focus(&self.more)
                    .on_click(move |_, _, _| more_log.push("more")),
            )
            .child(
                Checkbox::new("never", false)
                    .label("Disabled")
                    .disabled(true),
            )
            .child(
                Checkbox::new("check", self.checked)
                    .label("Check")
                    .track_focus(&self.check)
                    .on_change(move |value, _, cx| {
                        check_log.push(format!("check:{value}"));
                        check_view.update(cx, |this, cx| {
                            this.checked = value;
                            cx.notify();
                        });
                    }),
            )
            .child(
                Switch::new("switch", self.on)
                    .label("Switch")
                    .track_focus(&self.switch)
                    .on_change(move |value, _, cx| {
                        switch_log.push(format!("switch:{value}"));
                        switch_view.update(cx, |this, cx| {
                            this.on = value;
                            cx.notify();
                        });
                    }),
            )
            .child(
                Segmented::new("view", "View")
                    .items(["List".into(), "Grid".into(), "Table".into()])
                    .selected(self.view)
                    .on_change(move |index, _, cx| {
                        seg_log.push(format!("view:{index}"));
                        seg_view.update(cx, |this, cx| {
                            this.view = index;
                            cx.notify();
                        });
                    }),
            )
            .child(
                Segmented::filter_tabs("source", "Source")
                    .items(["All".into(), "Local".into(), "Git".into(), "Manual".into()])
                    .selected(self.source)
                    .on_change(move |index, _, cx| {
                        filter_log.push(format!("source:{index}"));
                        filter_view.update(cx, |this, cx| {
                            this.source = index;
                            cx.notify();
                        });
                    }),
            )
    }
}

fn controls(
    cx: &mut TestAppContext,
) -> (gpui::Entity<Controls>, Log, &mut gpui::VisualTestContext) {
    let log = Log::default();
    let recorder = log.clone();
    let (view, cx) = mount(cx, move |_, cx| Controls {
        go: cx.focus_handle(),
        off: cx.focus_handle(),
        more: cx.focus_handle(),
        check: cx.focus_handle(),
        switch: cx.focus_handle(),
        checked: false,
        on: false,
        view: 0,
        source: 0,
        log: recorder,
    });
    (view, log, cx)
}

fn handle(
    cx: &mut gpui::VisualTestContext,
    view: &gpui::Entity<Controls>,
    pick: fn(&Controls) -> &FocusHandle,
) -> FocusHandle {
    cx.update(|_, cx| pick(view.read(cx)).clone())
}

#[gpui::test]
fn enter_and_space_activate_and_tab_skips_disabled_controls(cx: &mut TestAppContext) {
    let (view, log, cx) = controls(cx);
    let go = handle(cx, &view, |c| &c.go);
    let more = handle(cx, &view, |c| &c.more);
    let check = handle(cx, &view, |c| &c.check);
    let switch = handle(cx, &view, |c| &c.switch);
    focus(cx, &go);

    press(cx, "enter space");
    assert_eq!(log.entries(), ["go", "go"]);

    press(cx, "tab");
    assert!(is_focused(cx, &more), "Tab skips the disabled button");
    press(cx, "enter");
    assert_eq!(log.entries(), ["go", "go", "more"]);

    press(cx, "tab");
    assert!(is_focused(cx, &check), "Tab skips the disabled checkbox");
    press(cx, "space");
    press(cx, "enter");
    press(cx, "tab space");
    assert!(is_focused(cx, &switch));
    assert_eq!(
        log.entries()[3..],
        ["check:true", "check:false", "switch:true"]
    );
    assert!(cx.update(|_, cx| view.read(cx).on));
}

#[gpui::test]
fn segmented_arrows_move_the_selection_with_one_tab_stop(cx: &mut TestAppContext) {
    let (view, log, cx) = controls(cx);
    let switch = handle(cx, &view, |c| &c.switch);
    focus(cx, &switch);

    // One Tab enters the group on the selected item; arrows move it.
    press(cx, "tab right right right");
    assert_eq!(log.entries(), ["view:1", "view:2", "view:0"], "Right wraps");
    press(cx, "end home left");
    assert_eq!(
        log.entries()[3..],
        ["view:2", "view:0", "view:2"],
        "End / Home jump, Left wraps"
    );
    assert_eq!(cx.update(|_, cx| view.read(cx).view), 2);

    // Shift-Tab leaves the group in one step, back to the switch.
    press(cx, "shift-tab");
    assert!(is_focused(cx, &switch));
}

#[gpui::test]
fn filter_tabs_support_roving_arrow_keys_and_pointer_clicks(cx: &mut TestAppContext) {
    let (view, log, cx) = controls(cx);
    let switch = handle(cx, &view, |c| &c.switch);
    focus(cx, &switch);

    // Tab once to View segmented, Tab again to Source filter tabs.
    press(cx, "tab tab right right end home left");
    assert_eq!(
        log.entries(),
        ["source:1", "source:2", "source:3", "source:0", "source:3"]
    );
    assert_eq!(cx.update(|_, cx| view.read(cx).source), 3);

    let local = support::ui::bounds(cx, "source-1").center();
    support::ui::click(cx, local.x, local.y);
    assert_eq!(cx.update(|_, cx| view.read(cx).source), 1);
    assert_eq!(log.entries().last().map(String::as_str), Some("source:1"));
}

/// A checkbox in a box narrower than its label.
struct Narrow;

impl Render for Narrow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div().w(gpui::px(160.)).truncate().child(
            Checkbox::new("narrow", false).label("a label much longer than the box around it"),
        )
    }
}

#[gpui::test]
fn a_long_label_is_cut_to_the_width_of_its_checkbox(cx: &mut TestAppContext) {
    let (_, cx) = mount(cx, |_, _| Narrow);
    let label = bounds(cx, "toggle-label");
    assert!(label.right() <= gpui::px(160.), "{label:?}");
}
