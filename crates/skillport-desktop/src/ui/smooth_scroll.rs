//! Reusable smooth vertical scroll container with a zero-timer overlay scrollbar.
//!
//! Discrete mouse wheel events (`ScrollDelta::Lines`) drive an exponential
//! damping curve via [`SmoothScrollPhysics`], while precise pixel deltas
//! (`ScrollDelta::Pixels`, e.g. touchpad DirectManipulation) and reduced-motion
//! mode apply immediately with zero interpolation lag.
//!
//! Idle guarantee: `window.request_animation_frame()` is called ONLY while
//! `SmoothScrollPhysics::is_scrolling()` is `true`. Once settled within
//! [`SETTLE_EPSILON_PX`], the target is snapped, `active` becomes `false`, and
//! neither the container nor its scrollbar overlay spawns any background timer
//! or periodic redraw.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    div, fill, point, relative, size, AnyElement, App, Bounds, ContentMask, CursorStyle,
    DispatchPhase, Edges, Element, ElementId, EntityId, GlobalElementId, Hitbox, HitboxBehavior,
    Hsla, InspectorElementId, InteractiveElement as _, IntoElement, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Position, RenderOnce,
    ScrollDelta, ScrollEvent, ScrollHandle, SharedString, StatefulInteractiveElement as _, Style,
    Styled as _, Window,
};

use crate::perf;
use crate::theme::{
    self, motion,
    tokens::{radius, smooth_scroll as geo},
};

/// Exponential damping time constant (seconds) for discrete wheel motion.
pub const TAU_SECS: f32 = 0.045;
/// Lower clamp for frame delta time (seconds).
pub const MIN_DT_SECS: f32 = 0.001;
/// Upper clamp for frame delta time (seconds) to absorb frame stalls.
pub const MAX_DT_SECS: f32 = 0.05;
/// Distance (pixels) below which motion snaps to target and stops animating.
pub const SETTLE_EPSILON_PX: f32 = 0.5;

fn clamp_y(y: f32, max_y: f32) -> f32 {
    y.clamp(-max_y.max(0.0), 0.0)
}

/// Pure vertical scroll physics state machine (GPUI convention: `offset.y <= 0.0`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SmoothScrollPhysics {
    current_y: f32,
    target_y: f32,
    active: bool,
}

impl SmoothScrollPhysics {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn current_y(&self) -> f32 {
        self.current_y
    }

    pub fn target_y(&self) -> f32 {
        self.target_y
    }

    pub fn is_scrolling(&self) -> bool {
        self.active
    }

    /// Synchronize immediately to `offset_y` and stop any active animation.
    pub fn sync(&mut self, offset_y: f32, max_y: f32) {
        let clamped = clamp_y(offset_y, max_y);
        self.current_y = clamped;
        self.target_y = clamped;
        self.active = false;
    }

    /// Handle a discrete wheel event (`ScrollDelta::Lines`).
    ///
    /// When inactive, syncs from `current_handle_y` first; then accumulates
    /// onto `target_y`. Under `reduce_motion` or sub-epsilon deltas, snaps
    /// immediately with `active = false`.
    pub fn on_wheel_lines(
        &mut self,
        current_handle_y: f32,
        delta_lines: f32,
        line_px: f32,
        max_y: f32,
        reduce_motion: bool,
    ) -> f32 {
        let max_y = max_y.max(0.0);
        if !self.active {
            let base = clamp_y(current_handle_y, max_y);
            self.current_y = base;
            self.target_y = base;
        } else {
            self.current_y = clamp_y(self.current_y, max_y);
            self.target_y = clamp_y(self.target_y, max_y);
        }
        self.target_y = clamp_y(self.target_y + delta_lines * line_px, max_y);
        if reduce_motion || (self.target_y - self.current_y).abs() < SETTLE_EPSILON_PX {
            self.current_y = self.target_y;
            self.active = false;
        } else {
            self.active = true;
        }
        self.current_y
    }

    /// Handle a precise pixel wheel event (`ScrollDelta::Pixels`, e.g. touchpad).
    /// Bypasses interpolation immediately with zero lag and stops active motion.
    pub fn on_wheel_pixels(&mut self, current_handle_y: f32, delta_px: f32, max_y: f32) -> f32 {
        let next = clamp_y(current_handle_y + delta_px, max_y);
        self.current_y = next;
        self.target_y = next;
        self.active = false;
        next
    }

    /// Advance one damping frame. Returns `Some(next_y)` while active, or `None`
    /// when idle. Snaps to `target_y` and sets `active = false` once remaining
    /// distance drops below [`SETTLE_EPSILON_PX`] or when `reduce_motion` is on.
    pub fn tick(&mut self, dt_secs: f32, max_y: f32, reduce_motion: bool) -> Option<f32> {
        if !self.active {
            return None;
        }
        let max_y = max_y.max(0.0);
        self.current_y = clamp_y(self.current_y, max_y);
        self.target_y = clamp_y(self.target_y, max_y);
        if reduce_motion {
            self.current_y = self.target_y;
            self.active = false;
            return Some(self.current_y);
        }
        let dt = dt_secs.clamp(MIN_DT_SECS, MAX_DT_SECS);
        let alpha = 1.0 - (-dt / TAU_SECS).exp();
        let next = self.current_y + (self.target_y - self.current_y) * alpha;
        if (self.target_y - next).abs() < SETTLE_EPSILON_PX {
            self.current_y = self.target_y;
            self.active = false;
        } else {
            self.current_y = next;
        }
        Some(self.current_y)
    }
}

#[derive(Default)]
struct ControllerState {
    physics: SmoothScrollPhysics,
    last_tick: Option<Instant>,
    stepped_this_frame: bool,
    hovered: bool,
    dragging: bool,
    drag_grab_y: Pixels,
    thumb_bounds: Option<Bounds<Pixels>>,
}

/// Persistent scroll controller owned by a page view across renders.
#[derive(Clone)]
pub struct SmoothScrollController {
    handle: ScrollHandle,
    state: Rc<RefCell<ControllerState>>,
}

impl Default for SmoothScrollController {
    fn default() -> Self {
        Self::new()
    }
}

impl SmoothScrollController {
    pub fn new() -> Self {
        Self {
            handle: ScrollHandle::new(),
            state: Rc::new(RefCell::new(ControllerState::default())),
        }
    }

    pub fn handle(&self) -> &ScrollHandle {
        &self.handle
    }

    pub fn is_scrolling(&self) -> bool {
        self.state.borrow().physics.is_scrolling()
    }

    pub fn thumb_bounds(&self) -> Option<Bounds<Pixels>> {
        self.state.borrow().thumb_bounds
    }

    /// Advance smooth-scroll physics once for the current render frame and
    /// return whether scrolling is still active.
    pub fn tick(&self, window: &mut Window, cx: &App) -> bool {
        let active = self.tick_inner(window, cx);
        self.state.borrow_mut().stepped_this_frame = true;
        active
    }

    fn tick_inner(&self, window: &mut Window, cx: &App) -> bool {
        let now = cx.background_executor().now();
        let max_y = f32::from(self.handle.max_offset().y).max(0.0);
        let reduced = motion::reduced(cx);

        let (next_y, still_active) = {
            let mut state = self.state.borrow_mut();
            if !state.physics.is_scrolling() {
                state.last_tick = None;
                return false;
            }
            let dt = state.last_tick.map_or(MIN_DT_SECS, |prev| {
                now.saturating_duration_since(prev).as_secs_f32()
            });
            state.last_tick = Some(now);
            let next = state.physics.tick(dt, max_y, reduced);
            let still = state.physics.is_scrolling();
            if !still {
                state.last_tick = None;
            }
            (next, still)
        };

        if let Some(next_y) = next_y {
            let mut offset = self.handle.offset();
            offset.y = Pixels::from(next_y);
            self.handle.set_offset(offset);
            if perf::enabled() {
                perf::scroll_input();
            }
        }
        if still_active {
            window.request_animation_frame();
        }
        still_active
    }

    fn take_stepped_this_frame(&self) -> bool {
        let mut state = self.state.borrow_mut();
        std::mem::take(&mut state.stepped_this_frame)
    }

    fn set_offset_immediate(&self, next_y: f32, max_y: f32) {
        let clamped = clamp_y(next_y, max_y);
        {
            let mut state = self.state.borrow_mut();
            state.physics.sync(clamped, max_y);
            state.last_tick = None;
        }
        let mut offset = self.handle.offset();
        offset.y = Pixels::from(clamped);
        self.handle.set_offset(offset);
    }

    fn handle_scroll_event(
        &self,
        event: &ScrollEvent,
        view: EntityId,
        _window: &mut Window,
        cx: &mut App,
    ) {
        let max_y = f32::from(self.handle.max_offset().y).max(0.0);
        if max_y <= 0.0 {
            return;
        }
        let current_y = f32::from(self.handle.offset().y);
        match event.delta {
            ScrollDelta::Lines(lines) => {
                if lines.y == 0.0 {
                    return;
                }
                let reduced = motion::reduced(cx);
                let line_px = f32::from(geo::LINE_PX);
                let now = cx.background_executor().now();
                let (immediate_y, active) = {
                    let mut state = self.state.borrow_mut();
                    let was_active = state.physics.is_scrolling();
                    let immediate = state
                        .physics
                        .on_wheel_lines(current_y, lines.y, line_px, max_y, reduced);
                    let active = state.physics.is_scrolling();
                    if active {
                        if !was_active || state.last_tick.is_none() {
                            state.last_tick = Some(now);
                        }
                    } else {
                        state.last_tick = None;
                    }
                    (immediate, active)
                };
                let moved = (immediate_y - current_y).abs() > f32::EPSILON;
                if moved {
                    let mut offset = self.handle.offset();
                    offset.y = Pixels::from(immediate_y);
                    self.handle.set_offset(offset);
                }
                if active || moved {
                    if perf::enabled() {
                        perf::scroll_input();
                    }
                    cx.notify(view);
                    cx.stop_propagation();
                }
            }
            ScrollDelta::Pixels(delta) => {
                let delta_y = f32::from(delta.y);
                if delta_y == 0.0 {
                    return;
                }
                let next_y = {
                    let mut state = self.state.borrow_mut();
                    state.last_tick = None;
                    state.physics.on_wheel_pixels(current_y, delta_y, max_y)
                };
                if (next_y - current_y).abs() > f32::EPSILON {
                    let mut offset = self.handle.offset();
                    offset.y = Pixels::from(next_y);
                    self.handle.set_offset(offset);
                    if perf::enabled() {
                        perf::scroll_input();
                    }
                    cx.notify(view);
                    cx.stop_propagation();
                }
            }
        }
    }
}

/// Vertical smooth-scroll container paired with a zero-timer overlay scrollbar.
#[derive(IntoElement)]
pub struct SmoothScroll {
    id: SharedString,
    controller: SmoothScrollController,
    content: AnyElement,
}

impl SmoothScroll {
    pub fn new(
        id: impl Into<SharedString>,
        controller: &SmoothScrollController,
        content: impl IntoElement,
    ) -> Self {
        Self {
            id: id.into(),
            controller: controller.clone(),
            content: content.into_any_element(),
        }
    }
}

/// Build a vertical smooth-scroll container with a persistent controller.
pub fn smooth_scroll(
    id: impl Into<SharedString>,
    controller: &SmoothScrollController,
    content: impl IntoElement,
) -> SmoothScroll {
    SmoothScroll::new(id, controller, content)
}

impl RenderOnce for SmoothScroll {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if !self.controller.take_stepped_this_frame() {
            self.controller.tick_inner(window, cx);
        }
        let view = window.current_view();
        let viewport_selector = self.id.clone();
        let scrollbar_selector = format!("{}-scrollbar", self.id);
        let scrollbar_id = ElementId::Name(SharedString::from(scrollbar_selector.clone()));
        let wheel_controller = self.controller.clone();

        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                div()
                    .id(ElementId::Name(self.id.clone()))
                    .debug_selector(move || viewport_selector.to_string())
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(self.controller.handle())
                    .child(
                        div()
                            .w_full()
                            .min_h_full()
                            .on_scroll(move |event, window, cx| {
                                wheel_controller.handle_scroll_event(event, view, window, cx);
                            })
                            .child(self.content),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .bottom_0()
                    .w(geo::TRACK_WIDTH)
                    .debug_selector(move || scrollbar_selector)
                    .child(SmoothScrollbar {
                        id: scrollbar_id,
                        controller: self.controller,
                        view,
                    }),
            )
    }
}

struct SmoothScrollbar {
    id: ElementId,
    controller: SmoothScrollController,
    view: EntityId,
}

struct ScrollbarPrepaint {
    bar_hitbox: Hitbox,
    track_top: Pixels,
    thumb_bounds: Bounds<Pixels>,
    inset: Pixels,
    thumb_h: Pixels,
    travel: Pixels,
    max_y: Pixels,
}

impl Element for SmoothScrollbar {
    type RequestLayoutState = ();
    type PrepaintState = Option<ScrollbarPrepaint>;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style {
            position: Position::Absolute,
            inset: Edges::all(Pixels::ZERO.into()),
            ..Style::default()
        };
        style.size.width = relative(1.0).into();
        style.size.height = relative(1.0).into();
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        _: &mut App,
    ) -> Self::PrepaintState {
        let handle = self.controller.handle();
        let max_y = handle.max_offset().y;
        if max_y <= Pixels::ZERO || bounds.size.height <= Pixels::ZERO {
            let mut state = self.controller.state.borrow_mut();
            state.thumb_bounds = None;
            state.dragging = false;
            state.hovered = false;
            return None;
        }
        let viewport_h = handle.bounds().size.height.max(bounds.size.height);
        let content_h = viewport_h + max_y;
        let inset = geo::THUMB_INSET;
        let track_h = (bounds.size.height - inset * 2.0).max(Pixels::ZERO);
        let thumb_h = (viewport_h / content_h * track_h)
            .max(geo::THUMB_MIN_LENGTH)
            .min(track_h);
        let travel = (track_h - thumb_h).max(Pixels::ZERO);
        let ratio = (-handle.offset().y / max_y).clamp(0.0, 1.0);
        let thumb_y = bounds.origin.y + inset + travel * ratio;

        let thumb_w = {
            let state = self.controller.state.borrow();
            if state.dragging || state.hovered {
                geo::THUMB_ACTIVE_WIDTH
            } else {
                geo::THUMB_WIDTH
            }
        };
        let thumb_x = bounds.origin.x + bounds.size.width - inset - thumb_w;
        let thumb_bounds = Bounds {
            origin: point(thumb_x, thumb_y),
            size: size(thumb_w, thumb_h),
        };
        self.controller.state.borrow_mut().thumb_bounds = Some(thumb_bounds);

        let bar_hitbox = window.with_content_mask(Some(ContentMask { bounds }), |window| {
            window.insert_hitbox(bounds, HitboxBehavior::Normal)
        });
        Some(ScrollbarPrepaint {
            bar_hitbox,
            track_top: bounds.origin.y,
            thumb_bounds,
            inset,
            thumb_h,
            travel,
            max_y,
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(bar) = prepaint.as_ref() else {
            return;
        };
        let tokens = theme::tokens(cx);
        let (dragging, hovered, scrolling) = {
            let state = self.controller.state.borrow();
            (state.dragging, state.hovered, state.physics.is_scrolling())
        };
        let thumb_color = if dragging {
            Hsla::from(tokens.control_edge)
        } else if hovered || scrolling {
            Hsla::from(tokens.muted).opacity(0.75)
        } else {
            Hsla::from(tokens.muted).opacity(0.45)
        };

        window.set_cursor_style(CursorStyle::default(), &bar.bar_hitbox);
        window.paint_quad(fill(bar.thumb_bounds, thumb_color).corner_radii(radius::PILL));

        let offset_for_thumb_top =
            |thumb_top: Pixels, track_top: Pixels, inset: Pixels, travel: Pixels, max_y: Pixels| {
                if travel <= Pixels::ZERO {
                    return 0.0;
                }
                let ratio = ((thumb_top - track_top - inset) / travel).clamp(0.0, 1.0);
                -f32::from(max_y) * ratio
            };

        let controller = self.controller.clone();
        let bar_hitbox = bar.bar_hitbox.clone();
        let thumb_bounds = bar.thumb_bounds;
        let track_top = bar.track_top;
        let inset = bar.inset;
        let thumb_h = bar.thumb_h;
        let travel = bar.travel;
        let max_y = bar.max_y;
        let view = self.view;
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble
                || event.button != MouseButton::Left
                || !bar_hitbox.is_hovered(window)
            {
                return;
            }
            cx.stop_propagation();
            if (thumb_bounds.origin.y..=thumb_bounds.bottom()).contains(&event.position.y) {
                let mut state = controller.state.borrow_mut();
                state.dragging = true;
                state.drag_grab_y = event.position.y - thumb_bounds.origin.y;
                state
                    .physics
                    .sync(f32::from(controller.handle().offset().y), f32::from(max_y));
                state.last_tick = None;
            } else {
                let target_top = event.position.y - thumb_h / 2.0;
                let next_y = offset_for_thumb_top(target_top, track_top, inset, travel, max_y);
                controller.set_offset_immediate(next_y, f32::from(max_y));
            }
            cx.notify(view);
        });

        let controller = self.controller.clone();
        let bar_hitbox = bar.bar_hitbox.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, _, window, cx| {
            let dragging_grab = {
                let state = controller.state.borrow();
                state.dragging.then_some(state.drag_grab_y)
            };
            if let Some(grab_y) = dragging_grab {
                let next_y = offset_for_thumb_top(
                    event.position.y - grab_y,
                    track_top,
                    inset,
                    travel,
                    max_y,
                );
                controller.set_offset_immediate(next_y, f32::from(max_y));
                cx.notify(view);
                return;
            }
            let hovered = bar_hitbox.is_hovered(window);
            let changed = {
                let mut state = controller.state.borrow_mut();
                if state.hovered != hovered {
                    state.hovered = hovered;
                    true
                } else {
                    false
                }
            };
            if changed {
                cx.notify(view);
            }
        });

        let controller = self.controller.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, _, _, cx| {
            if event.button != MouseButton::Left {
                return;
            }
            let was_dragging = {
                let mut state = controller.state.borrow_mut();
                std::mem::take(&mut state.dragging)
            };
            if was_dragging {
                cx.notify(view);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discrete_wheel_syncs_from_handle_and_damps_to_target_then_stops() {
        let mut physics = SmoothScrollPhysics::new();
        assert!(!physics.is_scrolling());
        assert_eq!(physics.tick(0.016, 1000.0, false), None);

        // External offset was at -100; wheel down 3 lines (-120 px) -> target -220.
        let immediate = physics.on_wheel_lines(-100.0, -3.0, 40.0, 1000.0, false);
        assert_eq!(immediate, -100.0);
        assert_eq!(physics.target_y(), -220.0);
        assert!(physics.is_scrolling());

        // Step at 60 Hz until settled.
        let mut prev = immediate;
        let mut steps = 0;
        while let Some(next) = physics.tick(1.0 / 60.0, 1000.0, false) {
            assert!(next < prev, "must advance monotonically downward");
            assert!(next >= -220.0, "must not overshoot target");
            prev = next;
            steps += 1;
            assert!(steps < 60, "must settle quickly without drifting forever");
        }
        assert!(!physics.is_scrolling());
        assert_eq!(physics.current_y(), -220.0);
        assert!(
            (5..=30).contains(&steps),
            "expected smooth settle, got {steps}"
        );
        assert_eq!(physics.tick(0.016, 1000.0, false), None);
    }

    #[test]
    fn rapid_discrete_notches_accumulate_target_without_resetting_to_handle() {
        let mut physics = SmoothScrollPhysics::new();
        physics.on_wheel_lines(0.0, -3.0, 40.0, 1000.0, false);
        let after_first = physics.tick(0.016, 1000.0, false).unwrap();
        assert!(after_first < 0.0 && after_first > -120.0);

        // Second notch arrives mid-animation; handle is at `after_first`, target must add to -120 -> -240.
        physics.on_wheel_lines(after_first, -3.0, 40.0, 1000.0, false);
        assert_eq!(physics.target_y(), -240.0);
        assert!(physics.is_scrolling());
    }

    #[test]
    fn wheel_clamps_to_bounds_and_stays_idle_when_already_at_edge() {
        let mut physics = SmoothScrollPhysics::new();
        // Scroll up at top -> stays at 0, inactive.
        let y = physics.on_wheel_lines(0.0, 3.0, 40.0, 500.0, false);
        assert_eq!(y, 0.0);
        assert!(!physics.is_scrolling());

        // Overshoot bottom -> clamps to -500.
        physics.on_wheel_lines(-450.0, -5.0, 40.0, 500.0, false);
        assert_eq!(physics.target_y(), -500.0);
        assert!(physics.is_scrolling());

        // Already at bottom -> stays inactive.
        physics.sync(-500.0, 500.0);
        let y = physics.on_wheel_lines(-500.0, -3.0, 40.0, 500.0, false);
        assert_eq!(y, -500.0);
        assert!(!physics.is_scrolling());

        // Non-scrollable content (max_y <= 0) -> stays at 0, inactive.
        let y = physics.on_wheel_lines(0.0, -3.0, 40.0, 0.0, false);
        assert_eq!(y, 0.0);
        assert!(!physics.is_scrolling());
    }

    #[test]
    fn reduce_motion_snaps_immediately_with_no_animation() {
        let mut physics = SmoothScrollPhysics::new();
        let y = physics.on_wheel_lines(0.0, -3.0, 40.0, 1000.0, true);
        assert_eq!(y, -120.0);
        assert_eq!(physics.current_y(), -120.0);
        assert_eq!(physics.target_y(), -120.0);
        assert!(!physics.is_scrolling());
        assert_eq!(physics.tick(0.016, 1000.0, true), None);

        // If reduce_motion turns on mid-animation, next tick snaps and stops.
        physics.on_wheel_lines(-120.0, -3.0, 40.0, 1000.0, false);
        assert!(physics.is_scrolling());
        let snapped = physics.tick(0.016, 1000.0, true);
        assert_eq!(snapped, Some(-240.0));
        assert!(!physics.is_scrolling());
    }

    #[test]
    fn precise_pixel_events_bypass_interpolation_and_cancel_active_motion() {
        let mut physics = SmoothScrollPhysics::new();
        physics.on_wheel_lines(0.0, -3.0, 40.0, 1000.0, false);
        assert!(physics.is_scrolling());

        let next = physics.on_wheel_pixels(-30.0, -18.5, 1000.0);
        assert_eq!(next, -48.5);
        assert_eq!(physics.current_y(), -48.5);
        assert_eq!(physics.target_y(), -48.5);
        assert!(!physics.is_scrolling());
        assert_eq!(physics.tick(0.016, 1000.0, false), None);
    }

    #[test]
    fn tick_clamps_extreme_dt_and_shrinking_max_y() {
        let mut physics = SmoothScrollPhysics::new();
        physics.on_wheel_lines(0.0, -10.0, 40.0, 1000.0, false);

        // Huge stall dt (10s) must clamp to MAX_DT_SECS, not jump to target in 1 frame.
        let after_stall = physics.tick(10.0, 1000.0, false).unwrap();
        assert!(after_stall > -400.0 && after_stall < 0.0);
        assert!(physics.is_scrolling());

        // Zero/negative dt must clamp to MIN_DT_SECS and still make slight progress.
        let after_tiny = physics.tick(0.0, 1000.0, false).unwrap();
        assert!(after_tiny < after_stall);

        // Shrinking max_y clamps target and current immediately.
        let clamped = physics.tick(0.016, 100.0, false).unwrap();
        assert!(clamped >= -100.0);
        assert_eq!(physics.target_y(), -100.0);
    }
}
