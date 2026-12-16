//! Mounted GPUI tests for `ui::SmoothScroll` and its zero-timer scrollbar overlay.

mod support;

use std::time::Duration;

use gpui::{
    div, point, px, size, Context, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Render, ScrollDelta,
    ScrollEvent, Styled as _, TestAppContext, Window,
};
use skillport_desktop::ui::{self, SmoothScrollController};
use support::ui::{mount, redraw};

struct TallView {
    scroll: SmoothScrollController,
    content_height: f32,
}

impl TallView {
    fn new(content_height: f32) -> Self {
        Self {
            scroll: SmoothScrollController::new(),
            content_height,
        }
    }
}

impl Render for TallView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().flex().flex_col().child(ui::smooth_scroll(
            "sample-scroll",
            &self.scroll,
            div()
                .w_full()
                .h(px(self.content_height))
                .debug_selector(|| "tall-content".into()),
        ))
    }
}

#[gpui::test]
fn smooth_scroll_steps_on_discrete_wheel_and_stops_scheduling_frames_when_idle(
    cx: &mut TestAppContext,
) {
    let (view, cx) = mount(cx, |_, _| TallView::new(2000.));
    cx.simulate_resize(size(px(400.), px(400.)));
    redraw(cx);

    let viewport = cx
        .debug_bounds("sample-scroll")
        .expect("smooth scroll viewport bounds");
    assert!(
        cx.debug_bounds("sample-scroll-scrollbar").is_some(),
        "scrollbar overlay should mount"
    );
    let initial_thumb = view
        .read_with(cx, |v, _| v.scroll.thumb_bounds())
        .expect("scrollbar thumb rendered for overflowing content");
    assert_eq!(
        cx.update(|w, cx| w.simulate_next_frame(cx)),
        0,
        "idle scroll container must schedule zero animation frames"
    );

    // Discrete mouse wheel down 3 lines (-120 px).
    cx.simulate_event(ScrollEvent {
        position: viewport.center(),
        delta: ScrollDelta::Lines(point(0., -3.)),
        ..Default::default()
    });
    assert!(view.read_with(cx, |v, _| v.scroll.is_scrolling()));

    // First frame advances partway (smooth interpolation, not an instant jump to -120).
    cx.executor().advance_clock(Duration::from_millis(16));
    redraw(cx);
    let mid_y: f32 = view.read_with(cx, |v, _| v.scroll.handle().offset().y.into());
    assert!(
        mid_y < 0.0 && mid_y > -120.0,
        "expected intermediate smooth offset, got {mid_y}"
    );

    // Drive frames until settled.
    let mut frames = 1;
    while view.read_with(cx, |v, _| v.scroll.is_scrolling()) {
        cx.executor().advance_clock(Duration::from_millis(16));
        let scheduled = cx.update(|w, cx| w.simulate_next_frame(cx));
        assert!(scheduled > 0, "active scroll must schedule next frame");
        redraw(cx);
        frames += 1;
        assert!(frames < 60, "scroll animation did not settle");
    }

    let settled_y: f32 = view.read_with(cx, |v, _| v.scroll.handle().offset().y.into());
    assert!(
        (settled_y - (-120.0)).abs() < 0.01,
        "expected settled offset -120.0, got {settled_y}"
    );
    let moved_thumb = view
        .read_with(cx, |v, _| v.scroll.thumb_bounds())
        .expect("thumb stays rendered");
    assert!(
        moved_thumb.origin.y > initial_thumb.origin.y,
        "thumb should move down with scroll offset"
    );

    // Once settled, zero frames are scheduled even after waiting several seconds.
    assert_eq!(cx.update(|w, cx| w.simulate_next_frame(cx)), 0);
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert_eq!(
        cx.update(|w, cx| w.simulate_next_frame(cx)),
        0,
        "scrollbar and smooth scroll must spawn zero idle timers"
    );
}

#[gpui::test]
fn precise_pixel_scroll_and_reduce_motion_apply_without_animation_frames(cx: &mut TestAppContext) {
    let (view, cx) = mount(cx, |_, _| TallView::new(2000.));
    cx.simulate_resize(size(px(400.), px(400.)));
    redraw(cx);
    let viewport = cx.debug_bounds("sample-scroll").unwrap();

    // Precise pixel delta (touchpad) bypasses interpolation immediately.
    cx.simulate_event(ScrollEvent {
        position: viewport.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-45.))),
        ..Default::default()
    });
    redraw(cx);
    assert!(!view.read_with(cx, |v, _| v.scroll.is_scrolling()));
    let after_px: f32 = view.read_with(cx, |v, _| v.scroll.handle().offset().y.into());
    assert!((after_px - (-45.0)).abs() < 0.01, "got {after_px}");
    assert_eq!(cx.update(|w, cx| w.simulate_next_frame(cx)), 0);

    // Reduced motion snaps discrete wheel immediately with zero animation frames.
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.simulate_event(ScrollEvent {
        position: viewport.center(),
        delta: ScrollDelta::Lines(point(0., -2.)),
        ..Default::default()
    });
    redraw(cx);
    assert!(!view.read_with(cx, |v, _| v.scroll.is_scrolling()));
    let after_reduced: f32 = view.read_with(cx, |v, _| v.scroll.handle().offset().y.into());
    assert!(
        (after_reduced - (-125.0)).abs() < 0.01,
        "expected -45 - 80 = -125, got {after_reduced}"
    );
    assert_eq!(cx.update(|w, cx| w.simulate_next_frame(cx)), 0);
}

#[gpui::test]
fn scrollbar_thumb_drag_moves_offset_directly_with_zero_idle_frames(cx: &mut TestAppContext) {
    let (view, cx) = mount(cx, |_, _| TallView::new(2000.));
    cx.simulate_resize(size(px(400.), px(400.)));
    redraw(cx);

    let thumb = view
        .read_with(cx, |v, _| v.scroll.thumb_bounds())
        .expect("thumb bounds");
    let start = thumb.center();
    let end = point(start.x, start.y + px(120.));

    cx.simulate_event(MouseDownEvent {
        position: start,
        button: MouseButton::Left,
        ..Default::default()
    });
    cx.simulate_event(MouseMoveEvent {
        position: end,
        pressed_button: Some(MouseButton::Left),
        ..Default::default()
    });
    cx.simulate_event(MouseUpEvent {
        position: end,
        button: MouseButton::Left,
        ..Default::default()
    });
    redraw(cx);

    let offset_y: f32 = view.read_with(cx, |v, _| v.scroll.handle().offset().y.into());
    assert!(
        offset_y < -100.0,
        "thumb drag should scroll downward, got {offset_y}"
    );
    assert!(!view.read_with(cx, |v, _| v.scroll.is_scrolling()));
    assert_eq!(cx.update(|w, cx| w.simulate_next_frame(cx)), 0);
}

#[gpui::test]
fn scripted_autoscroll_sets_is_scrolling_and_settles_to_zero_idle_frames(cx: &mut TestAppContext) {
    let (view, cx) = mount(cx, |_, _| TallView::new(2000.));
    cx.simulate_resize(size(px(400.), px(400.)));
    redraw(cx);

    let scroll = view.read_with(cx, |v, _| v.scroll.clone());
    assert!(!scroll.is_scrolling());

    // Drive several scripted autoscroll frames (mirroring --perf-dashboard).
    for _ in 0..5 {
        let active = cx.update(|w, cx| scroll.step_autoscroll(px(40.), w, cx));
        assert!(active, "scripted autoscroll must activate smooth scrolling");
        assert!(scroll.is_scrolling());
        cx.executor().advance_clock(Duration::from_millis(16));
        redraw(cx);
    }
    let mid_y: f32 = scroll.handle().offset().y.into();
    assert!(
        mid_y < 0.0,
        "scripted autoscroll must advance offset, got {mid_y}"
    );

    // Stop feeding scripted steps; physics settles smoothly and schedules 0 idle frames.
    let mut settle_frames = 0;
    while scroll.is_scrolling() {
        cx.executor().advance_clock(Duration::from_millis(16));
        let scheduled = cx.update(|w, cx| w.simulate_next_frame(cx));
        assert!(scheduled > 0);
        redraw(cx);
        settle_frames += 1;
        assert!(settle_frames < 60, "scripted autoscroll did not settle");
    }
    assert!(!scroll.is_scrolling());
    assert_eq!(
        cx.update(|w, cx| w.simulate_next_frame(cx)),
        0,
        "settled scripted autoscroll must schedule zero idle frames"
    );
}
