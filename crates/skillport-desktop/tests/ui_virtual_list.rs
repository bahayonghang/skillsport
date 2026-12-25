//! `virtual_list`: how wide its rows are, and the list inside a page that
//! scrolls too, as in the update center and the usage page: which of the two
//! the wheel moves, and what the keyboard brings into view.

mod support;

use gpui::{
    point, px, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render,
    ScrollDelta, ScrollEvent, ScrollStrategy, StatefulInteractiveElement as _, Styled as _,
    TestAppContext, VisualTestContext, Window,
};
use skillport_desktop::ui::{
    virtual_list, FixedRows, IconButton, IconName, VirtualListScrollHandle,
};
use support::ui::{bounds, click, mount, press, redraw};

const ROWS: usize = 20;
const ROW: Pixels = px(40.);
/// Three rows and a half.
const LIST: Pixels = px(140.);

struct NestedPage {
    rows: FixedRows,
    scroll: VirtualListScrollHandle,
}

impl Render for NestedPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let list = virtual_list(
            cx.entity(),
            "rows",
            self.rows.sizes(ROWS),
            |_, range, _, _| {
                range
                    .map(|index| {
                        gpui::div()
                            .h(ROW)
                            .w_full()
                            .debug_selector(move || format!("row-{index}"))
                            .child(IconButton::new(
                                ("open", index),
                                IconName::ArrowRight,
                                format!("Open {index}"),
                            ))
                    })
                    .collect()
            },
        )
        .track_scroll(&self.scroll);
        gpui::div()
            .id("page")
            .size_full()
            .overflow_y_scroll()
            .child(
                gpui::div()
                    .h(px(60.))
                    .debug_selector(|| "page-header".into()),
            )
            .child(
                gpui::div()
                    .h(LIST)
                    .debug_selector(|| "list".into())
                    .child(list),
            )
            .child(gpui::div().h(px(4000.)))
    }
}

fn page(cx: &mut TestAppContext) -> &mut VisualTestContext {
    let (_, cx) = mount(cx, |_, _| NestedPage {
        rows: FixedRows::new(ROW),
        scroll: VirtualListScrollHandle::new(),
    });
    cx.simulate_resize(gpui::size(px(400.), px(300.)));
    redraw(cx);
    cx
}

/// Roll the wheel with the pointer resting on the list.
fn wheel(cx: &mut VisualTestContext, dy: f32) {
    let list = bounds(cx, "list");
    cx.simulate_event(ScrollEvent {
        position: list.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
        ..Default::default()
    });
    redraw(cx);
    redraw(cx);
}

fn page_top(cx: &mut VisualTestContext) -> Pixels {
    bounds(cx, "page-header").top()
}

#[gpui::test]
fn the_page_stays_put_while_the_list_can_still_scroll(cx: &mut TestAppContext) {
    let cx = page(cx);
    assert_eq!(page_top(cx), px(0.));

    wheel(cx, -100.);
    assert_eq!(page_top(cx), px(0.));
    assert!(cx.debug_bounds("row-0").is_none(), "the list moved");

    // One long flick ends at the last row; what is left of it is dropped.
    wheel(cx, -5000.);
    let (list, last) = (bounds(cx, "list"), bounds(cx, "row-19"));
    assert!((last.bottom() - list.bottom()).abs() <= px(1.));
    assert_eq!(page_top(cx), px(0.));
}

#[gpui::test]
fn the_page_takes_over_when_the_list_is_at_its_edge(cx: &mut TestAppContext) {
    let cx = page(cx);
    wheel(cx, -5000.);
    wheel(cx, -50.);
    assert_eq!(page_top(cx), px(-50.));
    // Back up: the list has room again, so it goes first.
    wheel(cx, 5000.);
    assert_eq!(page_top(cx), px(-50.));
    wheel(cx, 5000.);
    assert_eq!(page_top(cx), px(0.));
}

#[gpui::test]
fn tab_brings_a_half_hidden_row_into_view(cx: &mut TestAppContext) {
    let cx = page(cx);
    let start = bounds(cx, "row-2");
    // Clicking leaves the focus on the third row's button.
    click(cx, start.left() + px(12.), start.top() + px(12.));
    assert!(bounds(cx, "row-3").bottom() > bounds(cx, "list").bottom());

    press(cx, "tab");
    let (list, row) = (bounds(cx, "list"), bounds(cx, "row-3"));
    let button_bottom = row.top() + px(32.);
    assert!(
        row.top() >= list.top() && button_bottom <= list.bottom() + px(1.),
        "the focused control is cut off: {row:?} in {list:?}"
    );
    assert_eq!(page_top(cx), px(0.), "the page around it does not jump");
}

#[gpui::test]
fn scrolling_to_a_row_shows_it_whole_and_moves_no_further(cx: &mut TestAppContext) {
    let (page, cx) = mount(cx, |_, _| NestedPage {
        rows: FixedRows::new(ROW),
        scroll: VirtualListScrollHandle::new(),
    });
    cx.simulate_resize(gpui::size(px(400.), px(300.)));
    let scroll = page.read_with(cx, |page, _| page.scroll.clone());
    let show = |cx: &mut VisualTestContext, index: usize| {
        scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        cx.update(|window, _| window.refresh());
        redraw(cx);
        redraw(cx);
    };

    show(cx, 10);
    let list = bounds(cx, "list");
    assert!((bounds(cx, "row-10").bottom() - list.bottom()).abs() <= px(1.));
    // Already visible: nothing moves.
    let before = bounds(cx, "row-10");
    show(cx, 9);
    assert_eq!(bounds(cx, "row-10"), before);
    // Above the visible part: it lines up with the top edge.
    show(cx, 4);
    assert!((bounds(cx, "row-4").top() - list.top()).abs() <= px(1.));
}

/// A list that fills its window, with rows drawn by `draw`.
struct Rows {
    rows: FixedRows,
    scroll: VirtualListScrollHandle,
    draw: fn(usize) -> gpui::Div,
}

impl Render for Rows {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let draw = self.draw;
        gpui::div()
            .size_full()
            .debug_selector(|| "list".into())
            .child(
                virtual_list(
                    cx.entity(),
                    "rows",
                    self.rows.sizes(ROWS),
                    move |_, range, _, _| {
                        range
                            .map(|index| draw(index).debug_selector(move || format!("row-{index}")))
                            .collect()
                    },
                )
                .track_scroll(&self.scroll),
            )
    }
}

fn rows(cx: &mut TestAppContext, draw: fn(usize) -> gpui::Div) -> &mut VisualTestContext {
    let (_, cx) = mount(cx, |_, _| Rows {
        rows: FixedRows::new(ROW),
        scroll: VirtualListScrollHandle::new(),
        draw,
    });
    resize(cx, 400.);
    cx
}

fn resize(cx: &mut VisualTestContext, width: f32) {
    cx.simulate_resize(gpui::size(px(width), px(300.)));
    // The library measures at the width of the frame before.
    redraw(cx);
    redraw(cx);
}

/// A line of content and a button after it: 100 px of content in even rows,
/// 900 px in odd ones. Says nothing about its own width.
fn uneven(index: usize) -> gpui::Div {
    let content = if index.is_multiple_of(2) { 100. } else { 900. };
    gpui::div()
        .h(ROW)
        .flex()
        .items_center()
        .child(
            gpui::div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .child(gpui::div().w(px(content)).h(px(8.))),
        )
        .child(
            gpui::div()
                .debug_selector(move || format!("end-{index}"))
                .child(IconButton::new(
                    ("open", index),
                    IconName::ArrowRight,
                    format!("Open {index}"),
                )),
        )
}

#[gpui::test]
fn a_row_that_names_no_width_is_as_wide_as_the_list(cx: &mut TestAppContext) {
    let cx = rows(cx, uneven);
    for width in [400., 1000., 300.] {
        resize(cx, width);
        let list = bounds(cx, "list");
        assert_eq!(list.size.width, px(width));
        for (row, end) in [("row-0", "end-0"), ("row-1", "end-1")] {
            let (row, end) = (bounds(cx, row), bounds(cx, end));
            assert_eq!((row.left(), row.right()), (list.left(), list.right()));
            assert_eq!(end.right(), list.right(), "the button ends the row");
        }
    }
}

#[gpui::test]
fn a_row_may_be_wider_than_the_list_but_not_narrower(cx: &mut TestAppContext) {
    let cx = rows(cx, |index| {
        let row = gpui::div().h(ROW).flex();
        match index {
            0 => row.w(px(1000.)),
            1 => row.min_w(px(1000.)),
            2 => row.w_full().min_w(px(1000.)),
            3 => row.w(px(100.)),
            _ => row.w(px(100.)).min_w_0(),
        }
    });
    for wide in ["row-0", "row-1", "row-2"] {
        assert_eq!(bounds(cx, wide).size.width, px(1000.), "{wide}");
    }
    for narrow in ["row-3", "row-4"] {
        assert_eq!(bounds(cx, narrow).size.width, px(400.), "{narrow}");
    }

    // The rest of a wide row is a sideways scroll away.
    let list = bounds(cx, "list");
    cx.simulate_event(ScrollEvent {
        position: list.center(),
        delta: ScrollDelta::Pixels(point(px(-5000.), px(0.))),
        ..Default::default()
    });
    redraw(cx);
    assert_eq!(bounds(cx, "row-0").right(), list.right());
}
