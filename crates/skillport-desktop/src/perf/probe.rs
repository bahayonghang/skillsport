//! GPUI glue for the perf recorder: the frame probe element, the wheel
//! listener, scripted auto-scroll and the scenario timeline. Everything here
//! returns early (or `None`) when `--perf-report` is absent.

use gpui::{
    canvas, App, Context, IntoElement, Pixels, ScrollEvent, ScrollHandle, Styled as _, Window,
};

use super::{record, scroll_input, state, write_report, ScenarioMode};
use crate::models::appearance::AppearanceModel;
use crate::platform::material::Backdrop;

/// Install the app-level parts (quit hook). Call once at start-up.
pub fn install(cx: &mut App) {
    if state().is_none() {
        return;
    }
    // Manual runs (and any early quit) still write what was recorded.
    cx.on_app_quit(|_| async {
        write_report();
    })
    .detach();
}

/// Zero-size element to add as the root view's last child: its paint runs at
/// the end of every frame the root draws, which closes the frame sample.
pub fn frame_probe() -> Option<impl IntoElement> {
    let manual = state()?.args.scenario.mode == ScenarioMode::Manual;
    Some(
        canvas(
            |_, _, _| {},
            move |_, _, window, cx| {
                let viewport = window.viewport_size();
                let scale = window.scale_factor();
                record(|recorder, at| {
                    if manual {
                        let appearance = AppearanceModel::global(cx);
                        let model = appearance.read(cx);
                        recorder.window_material = (model.is_loaded()
                            && model.last_error().is_none())
                        .then(|| super::report::WindowMaterial {
                            theme: model.stored().theme.as_setting(),
                            requested: model.stored().backdrop.as_setting(),
                            resolved: match model.resolved().material.backdrop {
                                Backdrop::Mica => "mica",
                                Backdrop::MicaAlt => "mica_alt",
                                Backdrop::Opaque => "solid",
                            },
                        });
                    }
                    recorder.viewport(scale, viewport.width.into(), viewport.height.into());
                    recorder.frame_end(at);
                });
            },
        )
        .absolute()
        .size_0(),
    )
}

/// `on_scroll_wheel` handler for a long list, or `None` when perf is off (so
/// no listener is registered).
pub fn wheel_listener() -> Option<impl Fn(&ScrollEvent, &mut Window, &mut App) + 'static> {
    state()?;
    Some(|_: &ScrollEvent, _: &mut Window, _: &mut App| scroll_input())
}

/// The measured list rendered `rows` rows. The first call marks "list
/// interactive" and, in the scripted scenario, starts the timeline:
/// auto-scroll -> idle warm-up -> idle window -> write the report -> quit.
pub fn list_rendered<V: 'static>(rows: usize, window: &mut Window, cx: &mut Context<V>) {
    let Some(state) = state() else { return };
    if state.args.scenario.dashboard {
        return;
    }
    mark_ready_and_schedule(state, rows, window, cx);
}

/// The Dashboard rendered its content sections under `--perf-dashboard`. Feeds
/// the same scripted scroll -> idle warm-up -> idle window -> write -> quit
/// timeline as [`list_rendered`]. Returns `true` on the first ready frame so
/// scripted auto-scroll starts on the following frame.
pub fn dashboard_rendered<V: 'static>(
    sections: usize,
    window: &mut Window,
    cx: &mut Context<V>,
) -> bool {
    let Some(state) = state() else { return false };
    if !state.args.scenario.dashboard {
        return false;
    }
    mark_ready_and_schedule(state, sections, window, cx)
}

fn mark_ready_and_schedule<V: 'static>(
    state: &'static super::PerfState,
    count: usize,
    window: &mut Window,
    cx: &mut Context<V>,
) -> bool {
    let first = record(|recorder, at| {
        let first = recorder.list_ready_at().is_none();
        recorder.list_rendered(count);
        (first, at)
    });
    let Some((true, at)) = first else {
        return false;
    };
    let scenario = state.args.scenario;
    // `--perf-search` drives its own script (`shell/app_shell/perf_run.rs`).
    if scenario.mode != ScenarioMode::Script || scenario.search {
        return true;
    }
    let mut until = state
        .autoscroll_until
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if until.is_some() {
        return true;
    }
    *until = Some(at + scenario.scroll);
    drop(until);
    // Auto-scroll starts on the frame after the ready frame, so the
    // first layout is not counted as a scroll frame.
    if !scenario.scroll.is_zero() {
        window.request_animation_frame();
    }
    // One-shot timers of the scripted run only; none exist without the flag.
    cx.spawn(async move |_, cx| {
        let timer = |duration| cx.background_executor().timer(duration);
        timer(scenario.scroll + scenario.idle_warmup).await;
        record(|recorder, at| recorder.idle_started(at));
        timer(scenario.idle_window).await;
        record(|recorder, at| recorder.idle_ended(at));
        write_report();
        cx.update(|cx| cx.quit());
    })
    .detach();
    true
}

/// Whether a scripted perf run is currently inside its active auto-scroll phase.
pub fn autoscroll_active() -> bool {
    let Some(state) = state() else { return false };
    record(|recorder, at| {
        let ready = recorder.list_ready_at().is_some_and(|ready| at > ready);
        ready
            && state
                .autoscroll_until
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_some_and(|until| at < until)
    }) == Some(true)
}

/// Scripted auto-scroll: while the scroll phase runs, move `handle` down by
/// `step` (wrapping to the top at the end), mark a scroll input and ask for
/// the next frame. Call from the list owner's `render`.
pub fn drive_autoscroll(handle: &ScrollHandle, step: Pixels, window: &mut Window) {
    if !autoscroll_active() {
        return;
    }
    let mut offset = handle.offset();
    let max = handle.max_offset();
    offset.y = if -offset.y >= max.y {
        Pixels::ZERO
    } else {
        offset.y - step
    };
    handle.set_offset(offset);
    scroll_input();
    window.request_animation_frame();
}
