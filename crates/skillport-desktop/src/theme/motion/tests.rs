use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    div, size, AnimationExt as _, Context, IntoElement, ParentElement as _, Render, TestAppContext,
    Window,
};

use super::{ease_out, eased_progress, lerp, micro, panel, progress, MICRO, PANEL};
use crate::theme::tokens::size as metrics;

#[test]
fn durations_follow_design_md() {
    assert_eq!(MICRO, Duration::from_millis(120));
    assert_eq!(PANEL, Duration::from_millis(180));
    assert_eq!(micro().duration, MICRO);
    assert_eq!(panel().duration, PANEL);
    assert!(micro().oneshot && panel().oneshot, "no repeating motion");
}

#[test]
fn ease_out_is_monotonic_without_overshoot() {
    assert_eq!(ease_out(0.0), 0.0);
    assert_eq!(ease_out(1.0), 1.0);
    let mut last = 0.0;
    for step in 1..=100 {
        let value = ease_out(step as f32 / 100.0);
        assert!(value >= last && value <= 1.0, "step {step}: {value}");
        last = value;
    }
    // Ease-out: ahead of linear in the first half.
    assert!(ease_out(0.25) > 0.25);
    assert_eq!(ease_out(-1.0), 0.0);
    assert_eq!(ease_out(2.0), 1.0);
}

#[test]
fn hand_rolled_progress_jumps_to_the_end_when_reduced() {
    let elapsed = Duration::from_millis(30);
    assert_eq!(eased_progress(true, elapsed, PANEL), 1.0);
    assert_eq!(eased_progress(true, Duration::ZERO, PANEL), 1.0);
    let running = eased_progress(false, elapsed, PANEL);
    assert!(running > 0.0 && running < 1.0, "{running}");
    assert_eq!(eased_progress(false, Duration::ZERO, Duration::ZERO), 1.0);
    assert_eq!(lerp(10.0, 20.0, 1.0), 20.0);
    assert_eq!(lerp(10.0, 20.0, 0.5), 15.0);
}

struct Animated {
    deltas: Rc<RefCell<Vec<f32>>>,
}

impl Render for Animated {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let deltas = self.deltas.clone();
        div().child(div().with_animation("panel", panel(), move |el, delta| {
            deltas.borrow_mut().push(delta);
            el
        }))
    }
}

fn first_frame_delta(reduce_motion: bool, cx: &mut TestAppContext) -> f32 {
    cx.update(|cx| cx.set_reduce_motion(reduce_motion));
    let deltas = Rc::new(RefCell::new(Vec::new()));
    let window_size = size(metrics::WINDOW_MIN_W, metrics::WINDOW_MIN_H);
    cx.open_window(window_size, {
        let deltas = deltas.clone();
        move |_, _| Animated { deltas }
    });
    cx.run_until_parked();
    let first = *deltas.borrow().first().expect("rendered once");
    first
}

#[gpui::test]
fn with_animation_renders_the_end_state_at_once_when_reduced(cx: &mut TestAppContext) {
    assert_eq!(first_frame_delta(true, cx), 1.0);
    assert!(cx.update(|cx| progress(cx, Duration::ZERO, PANEL)) == 1.0);
}

#[gpui::test]
fn with_animation_starts_at_the_beginning_otherwise(cx: &mut TestAppContext) {
    assert!(first_frame_delta(false, cx) < 1.0);
    assert!(cx.update(|cx| progress(cx, Duration::ZERO, PANEL)) == 0.0);
}
