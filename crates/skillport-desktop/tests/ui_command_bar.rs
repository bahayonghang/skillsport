//! The command bar measures its own width and degrades: full labels when
//! there is room, icons when there is not, and a "More" menu holding the
//! tools that no longer fit.

mod support;

use gpui::{
    px, Context, IntoElement, ParentElement as _, Pixels, Render, Styled as _, TestAppContext,
    Window,
};
use skillport_desktop::theme::tokens::{size, spacing};
use skillport_desktop::ui::{CommandBar, CommandItem, IconName};
use support::ui::{bounds, click, mount, redraw, Log};

struct Bar {
    width: Pixels,
    log: Log,
}

impl Render for Bar {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let item = |id: &'static str, label: &'static str, icon: IconName| {
            CommandItem::new(id, label, icon, self.log.recorder(id))
        };
        gpui::div().size_full().child(
            gpui::div().w(self.width).child(
                CommandBar::new("bar")
                    .item(item("refresh", "Refresh the library", IconName::RefreshCw))
                    .item(item("sort", "Sort by name", IconName::Settings))
                    .item(item("export", "Export everything", IconName::Copy)),
            ),
        )
    }
}

/// The bar's padding plus room for `icons` icon buttons.
fn room_for(icons: f32) -> Pixels {
    spacing::PAGE * 2. + (size::COMMAND_ICON_W + spacing::XS) * icons
}

fn settle(cx: &mut gpui::VisualTestContext) {
    // First frame draws full labels and measures; the next one settles.
    redraw(cx);
    redraw(cx);
}

fn has(cx: &mut gpui::VisualTestContext, selector: &'static str) -> bool {
    redraw(cx);
    cx.debug_bounds(selector).is_some()
}

#[gpui::test]
fn the_bar_degrades_from_labels_to_icons_to_a_more_menu(cx: &mut TestAppContext) {
    let log = Log::default();
    let recorder = log.clone();
    let (view, cx) = mount(cx, move |_, _| Bar {
        width: px(1000.),
        log: recorder,
    });
    settle(cx);
    let full = bounds(cx, "bar-items").size.width;
    assert!(!has(cx, "bar-more"), "everything fits with labels");
    assert!(full > room_for(3.), "labels are wider than icons");

    view.update(cx, |bar, cx| {
        bar.width = room_for(3.);
        cx.notify();
    });
    settle(cx);
    assert!(!has(cx, "bar-more"), "three icons still fit");
    assert_eq!(
        bounds(cx, "bar-items").size.width,
        size::COMMAND_ICON_W * 3. + spacing::XS * 2.,
        "icon tier draws one icon button per tool"
    );

    view.update(cx, |bar, cx| {
        bar.width = room_for(2.5);
        cx.notify();
    });
    settle(cx);
    assert!(has(cx, "bar-more"), "the rest moves into More");
    assert_eq!(
        bounds(cx, "bar-items").size.width,
        size::COMMAND_ICON_W * 2. + spacing::XS,
        "one icon plus the More button"
    );

    // The first hidden tool is the first item of the More menu.
    let more = bounds(cx, "bar-more").center();
    click(cx, more.x, more.y);
    cx.simulate_keystrokes("enter");
    assert_eq!(log.entries(), ["sort"]);

    view.update(cx, |bar, cx| {
        bar.width = px(1000.);
        cx.notify();
    });
    settle(cx);
    assert!(!has(cx, "bar-more"), "widening restores the labels");
    assert_eq!(bounds(cx, "bar-items").size.width, full);
}
