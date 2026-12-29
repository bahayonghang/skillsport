//! Keyboard contract of the simple controls: Enter / Space activate a focused
//! button or toggle, Tab skips disabled controls, the segmented control moves
//! its selection with the arrow keys and keeps one roving tab stop.

mod support;

use gpui::{
    Context, FocusHandle, InteractiveElement as _, IntoElement, Modifiers, ParentElement as _,
    Pixels, Render, Styled as _, TestAppContext, VisualTestContext, Window,
};
use skillport_desktop::ui::{
    Button, ButtonVariant, Checkbox, ExternalLink, Glyph, IconButton, IconName, PageHeader,
    Segmented, Switch,
};
use support::ui::{bounds, click, focus, is_focused, mount, press, redraw, Log};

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

fn hovered_cursor(cx: &mut VisualTestContext, at: gpui::Point<Pixels>) -> Option<String> {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    redraw(cx);
    let id = cx.update(|window, _| window.window_handle().window_id().as_u64());
    cx.read(|cx| {
        cx.debug_state()["windows"]
            .as_array()?
            .iter()
            .find(|w| w["id"].as_u64() == Some(id))?["cursor_style"]
            .as_str()
            .map(ToOwned::to_owned)
    })
}

struct ButtonSemanticsHarness {
    secondary_focus: FocusHandle,
    danger_focus: FocusHandle,
    link_focus: FocusHandle,
    disabled_link_focus: FocusHandle,
    log: Log,
}

impl Render for ButtonSemanticsHarness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let log_secondary = self.log.clone();
        let log_danger = self.log.clone();
        let log_glyph_sec = self.log.clone();
        let log_glyph_danger = self.log.clone();
        let log_glyph_link = self.log.clone();
        gpui::div()
            .size_full()
            .flex()
            .flex_col()
            .gap(gpui::px(8.))
            .p(gpui::px(12.))
            .child(
                gpui::div().debug_selector(|| "btn-secondary".into()).child(
                    Button::new("btn-secondary", "Secondary action")
                        .track_focus(&self.secondary_focus)
                        .on_click(move |_, _, _| log_secondary.push("secondary")),
                ),
            )
            .child(
                gpui::div()
                    .debug_selector(|| "btn-danger-ghost".into())
                    .child(
                        Button::new("btn-danger-ghost", "Delete item")
                            .danger_ghost()
                            .track_focus(&self.danger_focus)
                            .on_click(move |_, _, _| log_danger.push("danger-ghost")),
                    ),
            )
            .child(
                gpui::div()
                    .debug_selector(|| "btn-danger-ghost-disabled".into())
                    .child(
                        Button::new("btn-danger-ghost-disabled", "Delete disabled")
                            .danger_ghost()
                            .disabled(true)
                            .on_click(|_, _, _| panic!("disabled danger ghost never clicks")),
                    ),
            )
            .child(
                gpui::div().debug_selector(|| "ext-enabled".into()).child(
                    ExternalLink::new(
                        "ext-enabled",
                        "Open repository",
                        "https://example.com/skillsport",
                    )
                    .track_focus(&self.link_focus),
                ),
            )
            .child(
                gpui::div().debug_selector(|| "ext-disabled".into()).child(
                    ExternalLink::new(
                        "ext-disabled",
                        "Disabled external link",
                        "https://example.com/disabled",
                    )
                    .disabled(true)
                    .track_focus(&self.disabled_link_focus),
                ),
            )
            .child(
                gpui::div()
                    .flex()
                    .flex_row()
                    .gap(gpui::px(8.))
                    .child(
                        gpui::div()
                            .debug_selector(|| "glyph-secondary".into())
                            .child(
                                PageHeader::glyph_icon_button(
                                    "glyph-secondary",
                                    Glyph::Download,
                                    "Download",
                                )
                                .variant(ButtonVariant::Secondary)
                                .on_click(move |_, _, _| log_glyph_sec.push("glyph-secondary")),
                            ),
                    )
                    .child(
                        gpui::div().debug_selector(|| "glyph-danger".into()).child(
                            PageHeader::glyph_icon_button(
                                "glyph-danger",
                                Glyph::BrushCleaning,
                                "Clean",
                            )
                            .variant(ButtonVariant::DangerGhost)
                            .on_click(move |_, _, _| log_glyph_danger.push("glyph-danger")),
                        ),
                    )
                    .child(
                        gpui::div().debug_selector(|| "glyph-link".into()).child(
                            PageHeader::glyph_icon_button(
                                "glyph-link",
                                Glyph::ArrowUpRight,
                                "Open external",
                            )
                            .variant(ButtonVariant::ExternalLink)
                            .on_click(move |_, _, _| log_glyph_link.push("glyph-link")),
                        ),
                    )
                    .child(
                        gpui::div()
                            .debug_selector(|| "glyph-link-disabled".into())
                            .child(
                                PageHeader::glyph_icon_button(
                                    "glyph-link-disabled",
                                    Glyph::ArrowUpRight,
                                    "Disabled external",
                                )
                                .variant(ButtonVariant::ExternalLink)
                                .disabled(true)
                                .on_click(|_, _, _| panic!("disabled glyph button never clicks")),
                            ),
                    ),
            )
    }
}

#[gpui::test]
fn external_link_and_button_variants_honor_roles_cursors_and_keyboard(cx: &mut TestAppContext) {
    let log = Log::default();
    let recorder = log.clone();
    let (view, cx) = mount(cx, move |_, cx| ButtonSemanticsHarness {
        secondary_focus: cx.focus_handle(),
        danger_focus: cx.focus_handle(),
        link_focus: cx.focus_handle(),
        disabled_link_focus: cx.focus_handle(),
        log: recorder,
    });
    cx.simulate_accessibility_activation();
    redraw(cx);

    let tree_json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("accessibility tree is active");
    let tree: serde_json::Value = serde_json::from_str(&tree_json).unwrap();
    let find_node = |label: &str| {
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|node| node["aria"]["label"].as_str() == Some(label))
            .unwrap_or_else(|| panic!("missing a11y node for {label:?}"))
    };

    let has_click = |label: &str| {
        find_node(label)["aria"]["on_action"]
            .as_array()
            .is_some_and(|actions| actions.iter().any(|a| a.as_str() == Some("Click")))
    };

    assert_eq!(find_node("Secondary action")["aria"]["role"], "Button");
    assert!(has_click("Secondary action"));
    assert_eq!(find_node("Delete item")["aria"]["role"], "Button");
    assert!(has_click("Delete item"));
    assert_eq!(find_node("Open repository")["aria"]["role"], "Link");
    assert!(has_click("Open repository"));
    assert_eq!(find_node("Disabled external link")["aria"]["role"], "Link");
    assert!(!has_click("Disabled external link"));
    assert_eq!(find_node("Download")["aria"]["role"], "Button");
    assert!(has_click("Download"));
    assert_eq!(find_node("Clean")["aria"]["role"], "Button");
    assert!(has_click("Clean"));
    assert_eq!(find_node("Open external")["aria"]["role"], "Link");
    assert!(has_click("Open external"));
    assert_eq!(find_node("Disabled external")["aria"]["role"], "Link");
    assert!(!has_click("Disabled external"));

    // DA15 cursor contract: only interactive ExternalLink uses PointingHand.
    // Check ExternalLink first so the platform cursor transitions to PointingHand,
    // then verify every non-link and disabled control resets back to the default cursor.
    for selector in ["ext-enabled", "glyph-link"] {
        let center = bounds(cx, selector).center();
        assert_eq!(
            hovered_cursor(cx, center).as_deref(),
            Some("PointingHand"),
            "{selector} must show PointingHand cursor"
        );
    }
    for selector in [
        "btn-secondary",
        "btn-danger-ghost",
        "btn-danger-ghost-disabled",
        "ext-disabled",
        "glyph-secondary",
        "glyph-danger",
        "glyph-link-disabled",
    ] {
        let center = bounds(cx, selector).center();
        let cursor = hovered_cursor(cx, center);
        assert!(
            matches!(cursor.as_deref(), None | Some("Arrow")),
            "{selector} must keep default Arrow cursor, got {cursor:?}"
        );
    }

    // Disabled controls ignore clicks; enabled ExternalLink opens its URL.
    let disabled_link = bounds(cx, "ext-disabled").center();
    click(cx, disabled_link.x, disabled_link.y);
    assert!(cx.opened_url().is_none());

    let enabled_link = bounds(cx, "ext-enabled").center();
    click(cx, enabled_link.x, enabled_link.y);
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://example.com/skillsport")
    );

    // Keyboard activation and Tab skipping disabled controls.
    let secondary_focus = cx.update(|_, cx| view.read(cx).secondary_focus.clone());
    let danger_focus = cx.update(|_, cx| view.read(cx).danger_focus.clone());
    let link_focus = cx.update(|_, cx| view.read(cx).link_focus.clone());
    let disabled_link_focus = cx.update(|_, cx| view.read(cx).disabled_link_focus.clone());

    focus(cx, &secondary_focus);
    press(cx, "enter tab");
    assert!(is_focused(cx, &danger_focus));
    press(cx, "space tab");
    assert!(
        is_focused(cx, &link_focus),
        "Tab skips disabled DangerGhost"
    );
    press(cx, "tab");
    assert!(
        !is_focused(cx, &disabled_link_focus),
        "Tab skips disabled ExternalLink"
    );

    for selector in ["glyph-secondary", "glyph-danger", "glyph-link"] {
        let pt = bounds(cx, selector).center();
        click(cx, pt.x, pt.y);
    }
    assert_eq!(
        log.entries(),
        [
            "secondary",
            "danger-ghost",
            "glyph-secondary",
            "glyph-danger",
            "glyph-link"
        ]
    );
}
