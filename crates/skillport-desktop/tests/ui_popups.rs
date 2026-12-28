//! Non-modal surfaces remain attached to the foreground that opened them.

mod support;

use std::time::Duration;

use gpui::{
    px, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, Modifiers,
    ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, Window,
};
use skillport_core::{paths, runtime, test_support};
use skillport_desktop::core_state::CoreState;
use skillport_desktop::platform::material::Backdrop;
use skillport_desktop::shell::route::Route;
use skillport_desktop::theme::tokens::{size, spacing, Mode};
use skillport_desktop::theme::{set_appearance, Appearance};
use skillport_desktop::ui::skill_card::{
    CardCore, CardList, PlatformCard, PlatformRef, Presentation,
};
use skillport_desktop::ui::{with_tooltip, BulkDock, Button, Dialog, OverlayLayer, Toast};
use support::shell::{mount_shell_with, ShellOptions};
use support::ui::{bounds, click, is_focused, modal_ids, mount, press, redraw, toast_messages};

struct DisabledAction;

impl Render for DisabledAction {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div()
            .size_full()
            .pt(size::TITLE_BAR)
            .flex()
            .items_start()
            .child(
                with_tooltip(
                    "busy",
                    "Busy".into(),
                    Button::new("edit", "Edit").disabled(true),
                )
                .debug_selector(|| "disabled".into()),
            )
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
    let (_, cx) = mount(cx, |_, _| DisabledAction);
    let tip = "flat-tooltip:Busy";
    hover(cx, "disabled");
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
fn logs_filters_cancel_pending_tooltips_but_keep_dialog_tips_and_selects(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    paths::set_app_data_dir_override(dir.path()).unwrap();
    let core = CoreState::pending();
    let state = cx
        .foreground_executor()
        .block_test(runtime::spawn(async {
            test_support::app_state(test_support::mem_pool().await)
        }))
        .unwrap();
    assert!(core.install(state));
    let (_, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core),
            start: Route::OperationLogs,
            ..Default::default()
        },
    );
    let at = bounds(cx, "logs-filters").center();
    cx.simulate_mouse_move(at, None, Modifiers::default());
    click(cx, at.x, at.y);
    assert_eq!(modal_ids(cx), [gpui::SharedString::from("logs-filters")]);
    cx.executor().advance_clock(Duration::from_secs(1));
    redraw(cx);
    let tip = "flat-tooltip:Advanced filters";
    assert!(
        cx.debug_bounds(tip).is_none(),
        "pending trigger still paints"
    );
    hover(cx, "logs-filters");
    assert!(cx.debug_bounds(tip).is_none());
    hover(cx, "dialog-close");
    assert!(cx.debug_bounds("flat-tooltip:Close").is_some());
    tap(cx, "logs-id-draft");
    press(cx, "tab enter");
    assert!(cx.debug_bounds("menu-item-option-2").is_some());
    press(cx, "escape");
    assert!(cx.debug_bounds("menu-item-option-2").is_none());
    assert_eq!(modal_ids(cx), [gpui::SharedString::from("logs-filters")]);
    cx.simulate_keystrokes("escape");
    redraw(cx);
    assert!(modal_ids(cx).is_empty());
    assert!(cx.debug_bounds("flat-tooltip:Close").is_none());
    hover(cx, "logs-filters");
    assert!(cx.debug_bounds(tip).is_some());
}

struct Selection {
    list: Entity<CardList<PlatformCard>>,
    dock: Entity<BulkDock<PlatformCard>>,
}

impl Render for Selection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dock = BulkDock::frame(&self.dock, "selection", "Selection", cx).map(|dock| {
            dock.action(
                "review",
                Button::new("review", "Review").on_click(|_, window, cx| {
                    Dialog::new("review", "Review").closable().open(window, cx);
                }),
            )
        });
        gpui::div()
            .relative()
            .size_full()
            .child(self.list.clone())
            .children(dock)
    }
}

fn tap(cx: &mut VisualTestContext, selector: &'static str) {
    let at = bounds(cx, selector).center();
    click(cx, at.x, at.y);
}

#[gpui::test]
fn toast_dismissal_keeps_the_current_dialog_control_and_dock_lift_returns_only_on_last_close(
    cx: &mut TestAppContext,
) {
    let (_, cx) = mount(cx, |window, cx| {
        let list = cx.new(|cx| {
            let mut list = CardList::new("items", Presentation::List, cx).selectable();
            list.set_cards(
                vec![PlatformCard::new(
                    CardCore::new("sample", "Sample"),
                    PlatformRef::new("claude-code", "Claude Code"),
                )],
                cx,
            );
            list
        });
        let dock = cx.new(|cx| BulkDock::new(list.clone(), window, cx));
        dock.update(cx, |dock, cx| dock.set_ready(true, cx));
        cx.observe(&list, |_, _, cx| cx.notify()).detach();
        Selection { list, dock }
    });
    cx.simulate_resize(gpui::size(px(1200.), px(800.)));
    let generation = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            OverlayLayer::of(window, cx)
                .unwrap()
                .read(cx)
                .glass_stats(window)
                .generation
        })
    };
    for (backdrop, mode) in [
        (Backdrop::Mica, Mode::Light),
        (Backdrop::MicaAlt, Mode::Dark),
        (Backdrop::Opaque, Mode::Dark),
    ] {
        cx.update(|_, cx| set_appearance(Appearance { backdrop, mode }, cx));
        redraw(cx);
        let page = generation(cx);
        cx.update(|window, cx| Toast::info("Review ready").persistent().push(window, cx));
        let resting = bounds(cx, "toast");
        tap(cx, "skill-card-select-sample");
        let dock = bounds(cx, "selection-bulk-dock");
        let lifted = bounds(cx, "toast");
        assert!(lifted.bottom() <= dock.top());
        assert!(modal_ids(cx).is_empty());
        assert_eq!(generation(cx), page);

        tap(cx, "selection-bulk-review");
        assert_eq!(modal_ids(cx).len(), 1);
        assert_eq!(bounds(cx, "toast"), resting);
        let parent = generation(cx);
        assert_ne!(parent, page);
        tap(cx, "selection-bulk-clear");
        assert_eq!(bounds(cx, "selection-bulk-dock"), dock);

        cx.update(|window, cx| {
            Dialog::new("confirm", "Confirm")
                .closable()
                .open(window, cx)
        });
        press(cx, "tab");
        let child = generation(cx);
        assert_ne!(child, parent);
        let control = cx.update(|window, cx| window.focused(cx).unwrap());
        assert_eq!(bounds(cx, "toast"), resting);
        let inset = size::HAIRLINE + spacing::MD + size::CONTROL_H / 2.;
        click(cx, resting.right() - inset, resting.top() + inset);
        assert!(toast_messages(cx).is_empty());
        assert_eq!(modal_ids(cx).len(), 2);
        assert_eq!(generation(cx), child);
        assert!(
            is_focused(cx, &control),
            "dismissing a toast stole dialog focus"
        );

        cx.update(|window, cx| Toast::info("Review ready").persistent().push(window, cx));
        press(cx, "escape");
        assert_eq!(modal_ids(cx).len(), 1);
        assert_eq!(bounds(cx, "toast"), resting);
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());
        assert_eq!(bounds(cx, "toast"), lifted);
        assert_eq!(bounds(cx, "selection-bulk-dock"), dock);
        tap(cx, "selection-bulk-clear");
        assert!(cx.debug_bounds("selection-bulk-dock").is_none());
        assert_eq!(bounds(cx, "toast"), resting);
        click(cx, resting.right() - inset, resting.top() + inset);
        assert!(toast_messages(cx).is_empty());
    }
}
