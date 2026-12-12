//! Motion (DESIGN.md "Motion"): the only durations and easing, plus the
//! reduced-motion helper every W1+ component uses.
//!
//! - Micro interactions 120 ms, panels / drawers / dropdowns 180 ms, page
//!   switches not animated; `ease-out`, no overshoot.
//! - Animate opacity, colour and transform only; open dropdowns / drawers by
//!   clip or height, never fade a whole surface over Mica.
//! - Reduced motion (`SPI_GETCLIENTAREAANIMATION` off, wired by
//!   `AppearanceModel` into `cx.set_reduce_motion`) sends every animation to
//!   its end state. `with_animation` does that by itself for one-shot
//!   animations; hand-rolled progress must go through [`progress`].
//! - Focus indicators never animate. Nothing animates or re-notifies while
//!   idle.
//!
//! ```ignore
//! use crate::theme::motion;
//! panel.with_animation("drawer", motion::panel(), |el, t| el.h(motion::lerp(px0, px1, t)));
//! let t = motion::progress(cx, elapsed, motion::MICRO); // 1.0 when reduced
//! ```

use std::time::Duration;

use gpui::{Animation, App};

/// Hover, press, toggle and colour changes.
pub const MICRO: Duration = Duration::from_millis(120);
/// Panels, drawers and dropdown expansion.
pub const PANEL: Duration = Duration::from_millis(180);

/// CSS `ease-out` (`cubic-bezier(0, 0, 0.58, 1)`), approximated by a
/// quadratic ease-out: monotonic, `0 -> 0`, `1 -> 1`, no overshoot.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t)
}

/// A one-shot 120 ms ease-out animation.
pub fn micro() -> Animation {
    Animation::new(MICRO).with_easing(ease_out)
}

/// A one-shot 180 ms ease-out animation.
pub fn panel() -> Animation {
    Animation::new(PANEL).with_easing(ease_out)
}

/// Whether animations must jump to their end state.
pub fn reduced(cx: &App) -> bool {
    cx.reduce_motion()
}

/// Eased progress of a hand-rolled transition after `elapsed` of `duration`:
/// `1.0` (the end state) at once when motion is reduced or the duration is
/// zero.
pub fn progress(cx: &App, elapsed: Duration, duration: Duration) -> f32 {
    eased_progress(reduced(cx), elapsed, duration)
}

/// [`progress`] without the app, for pure state machines.
pub fn eased_progress(reduce_motion: bool, elapsed: Duration, duration: Duration) -> f32 {
    if reduce_motion || duration.is_zero() {
        return 1.0;
    }
    ease_out(elapsed.as_secs_f32() / duration.as_secs_f32())
}

/// Linear interpolation for animators.
pub fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

#[cfg(test)]
mod tests;
