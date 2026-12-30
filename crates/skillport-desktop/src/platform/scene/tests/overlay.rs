//! 让挂载窗口的实际绘制区间经过生产 Source、异步滤波和提交计数。
//! 无头平台仅转交四边形，不代替 Windows 的字形、原生纹理或前台像素验收。

use super::*;
use crate::platform::material::Backdrop;
use crate::theme::{self, tokens::Mode, Appearance};
use crate::ui::{self, Dialog, InputState, OverlayLayer, TextInput};
use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, VisualTestContext,
};

struct Page(u64);

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::workspace(
            gpui::div().size_full().bg(theme::tokens(cx).window_bg),
            self.0,
            window,
            cx,
        )
    }
}

struct Credentials {
    field: Entity<InputState>,
    paints: Rc<Cell<usize>>,
}

impl Render for Credentials {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let paints = self.paints.clone();
        gpui::div()
            .child(TextInput::new("password", &self.field))
            .child(ui::sensitive_content(
                gpui::canvas(|_, _, _| (), move |_, _, _, _| paints.set(paints.get() + 1))
                    .size(px(40.)),
            ))
    }
}

fn mount(cx: &mut TestAppContext) -> (Rc<Source>, Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(Backdrop::Mica, Mode::Light, cx);
        ui::init(cx);
    });
    let mut mounted = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let id = window.window_handle().window_id();
        let source = Rc::new(Source::new(
            id,
            Atlas::new(Arc::new(HeadlessAtlas::default())),
            Arc::new(NoopTextSystem),
        ));
        SOURCES.with_borrow_mut(|sources| sources.insert(id, Rc::downgrade(&source)));
        let page = cx.new(|_| Page(0));
        mounted = Some((source, page.clone()));
        gpui_base::Root::new(page, window, cx)
    });
    let (source, page) = mounted.unwrap();
    cx.simulate_resize(size(px(760.), px(480.)));
    cx.update(|w, _| w.activate_window());
    (source, page, cx)
}

fn stats(cx: &mut VisualTestContext) -> GlassStats {
    cx.update(|w, cx| OverlayLayer::of(w, cx).unwrap().read(cx).glass_stats(w))
}

fn present(cx: &mut VisualTestContext, source: &Source) {
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        source.finish_submission();
        if source.request.borrow().is_some() {
            let mut scene = Scene::default();
            for quad in window.painted_quads() {
                scene.insert_primitive(quad);
            }
            scene.finish();
            source.presented(&scene, window.is_visible(), window.scale_factor());
        }
    });
}

fn ready(cx: &mut VisualTestContext, source: &Source) -> GlassStats {
    present(cx, source);
    cx.run_until_parked();
    present(cx, source);
    let result = stats(cx);
    assert_eq!(result.failure, None);
    assert!(result.ready.is_some(), "{result:?}");
    assert_eq!((result.active_sessions, result.in_flight), (0, 0));
    result
}

#[gpui::test]
fn excludes_both_sensitive_regions_on_push_rebuild_and_pop(cx: &mut TestAppContext) {
    let (source, _, cx) = mount(cx);
    let paints = Rc::new(Cell::new(0));
    cx.update(|w, cx| {
        let field = cx.new(|cx| InputState::new(w, cx).masked(true).default_value("fixture"));
        let form = cx.new(|_| Credentials {
            field,
            paints: paints.clone(),
        });
        Dialog::new("form", "Form").body(form).open(w, cx);
    });
    let start = ready(cx, &source);
    let before = paints.get();
    assert!(before > 0);
    assert_eq!((start.captures, start.rebuilds), (1, 1));
    let mut previous = start;
    for step in 0..5 {
        match step {
            0 => cx.update(|w, cx| Dialog::new("child", "Child").open(w, cx)),
            1 => cx.simulate_resize(size(px(900.), px(620.))),
            2 => cx.update(|_, cx| {
                theme::set_appearance(
                    Appearance {
                        backdrop: Backdrop::Mica,
                        mode: Mode::Dark,
                    },
                    cx,
                )
            }),
            3 => cx.update(|w, cx| Dialog::new("confirm", "Confirm").open(w, cx)),
            _ => cx.update(|w, cx| ui::close_dialog("confirm", w, cx)),
        }
        let now = ready(cx, &source);
        assert_eq!(paints.get(), before);
        assert_eq!(now.captures, previous.captures + 1);
        assert_eq!(now.rebuilds, previous.rebuilds + 1);
        assert!(now.exclusions >= previous.exclusions + 2);
        assert!(now.excluded_at.unwrap() < now.captured_at.unwrap());
        previous = now;
    }
    cx.update(|w, cx| ui::close_dialog("child", w, cx));
    let resumed = ready(cx, &source);
    assert!(paints.get() > before);
    assert_eq!(resumed.excluded_at, None);
    assert_eq!(resumed.captures, previous.captures + 1);
}

#[gpui::test]
fn revoked_frames_never_replace_the_current_stack(cx: &mut TestAppContext) {
    let (source, page, cx) = mount(cx);
    cx.update(|w, cx| Dialog::new("first", "First").open(w, cx));
    let baseline = ready(cx, &source);
    assert_eq!(
        (baseline.captures, baseline.rebuilds, baseline.textures),
        (1, 1, 1)
    );
    for _ in 0..3 {
        cx.update(ui::notify_modal);
        present(cx, &source);
        assert_eq!(stats(cx), baseline);
    }
    cx.update(|w, cx| Dialog::new("second", "Second").open(w, cx));
    present(cx, &source);
    let pending = stats(cx);
    assert_eq!((pending.captures, pending.in_flight), (2, 1));
    cx.update(|w, cx| ui::close_dialog("first", w, cx));
    cx.run_until_parked();
    assert_eq!(stats(cx).ready, None);
    assert_eq!(stats(cx).textures, 0);
    let rebuilt = ready(cx, &source);
    assert_eq!((rebuilt.captures, rebuilt.rebuilds), (3, 2));
    for revision in 1..=2 {
        page.update(cx, |page, cx| {
            page.0 = revision;
            cx.notify();
        });
        present(cx, &source);
        assert_eq!(stats(cx).ready, None);
        cx.update(|w, cx| Dialog::new("second", "Replacement").open(w, cx));
        cx.run_until_parked();
        let next = ready(cx, &source);
        assert_eq!(next.captures, rebuilt.captures + revision * 2);
        assert_eq!(next.rebuilds, rebuilt.rebuilds + revision);
    }
    cx.update(|w, cx| ui::close_dialog("second", w, cx));
    cx.run_until_parked();
    let drained = stats(cx);
    assert_eq!(
        (drained.active_sessions, drained.in_flight, drained.textures),
        (0, 0, 0)
    );
    assert_eq!(drained.ready, None);
    // 同名窗连续关开：第一次已交给后台，最后一次未呈现就关闭。
    cx.update(|w, cx| Dialog::new("task", "First").open(w, cx));
    present(cx, &source);
    assert_eq!(stats(cx).in_flight, 1);
    cx.update(|w, cx| {
        ui::close_dialog("task", w, cx);
        Dialog::new("task", "New").open(w, cx);
        ui::close_dialog("task", w, cx);
    });
    cx.run_until_parked();
    present(cx, &source);
    let closed = stats(cx);
    assert_eq!(closed.rebuilds, drained.rebuilds);
    assert_eq!(closed.captures, drained.captures + 1);
    assert_eq!(
        (closed.active_sessions, closed.in_flight, closed.textures),
        (0, 0, 0)
    );
    assert_eq!(closed.ready, None);
}

#[gpui::test]
fn destroying_a_window_with_an_unpresented_request_releases_its_source(cx: &mut TestAppContext) {
    let (source, _, cx) = mount(cx);
    cx.update(|w, cx| {
        Dialog::new("task", "Progress").open(w, cx);
        w.draw(cx).clear(cx);
    });
    let counters = source.stats.borrow().upgrade().unwrap();
    assert_eq!(source.counts(), (0, 1, 0));
    assert_eq!(counters.get().in_flight, 1);
    let pending = Rc::downgrade(&source);
    cx.update(|w, _| w.remove_window());
    drop(source);
    cx.run_until_parked();
    assert!(
        pending.upgrade().is_none(),
        "task kept its own sender alive"
    );
    assert_eq!(counters.get().in_flight, 0);
    assert_eq!(counters.get().rebuilds, 0);
}

#[gpui::test]
fn destroying_a_window_with_an_open_dialog_frees_the_submitted_texture(cx: &mut TestAppContext) {
    let (source, _, cx) = mount(cx);
    cx.update(|w, cx| Dialog::new("task", "Progress").open(w, cx));
    assert_eq!(ready(cx, &source).textures, 1);
    let atlas = source.atlas.clone();
    cx.update(|w, _| w.remove_window());
    drop(source);
    cx.run_until_parked();
    assert!(atlas.textures.borrow().is_empty());
}

struct Progress(f32);

impl Render for Progress {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        ui::ProgressBar::new("progress", self.0, "Progress")
    }
}

#[gpui::test]
fn repeated_open_progress_and_close_return_to_the_warm_baseline(cx: &mut TestAppContext) {
    let (source, _, cx) = mount(cx);
    let mut last = stats(cx);
    for _ in 0..=20 {
        let progress = cx.update(|w, cx| {
            let progress = cx.new(|_| Progress(0.25));
            Dialog::new("task", "Progress")
                .body(progress.clone())
                .open(w, cx);
            progress
        });
        let active = ready(cx, &source);
        assert_eq!(active.captures, last.captures + 1);
        assert_eq!(active.rebuilds, last.rebuilds + 1);
        assert_eq!(active.textures, 1);
        progress.update(cx, |bar, cx| {
            bar.0 = 0.8;
            cx.notify();
        });
        present(cx, &source);
        assert_eq!(stats(cx), active);
        cx.update(|w, cx| ui::close_dialog("task", w, cx));
        cx.run_until_parked();
        last = stats(cx);
        assert_eq!(
            (last.active_sessions, last.in_flight, last.textures),
            (0, 0, 0)
        );
    }
}

#[gpui::test]
fn top_modal_switches_from_fallback_surface_to_glass_surface_when_ready(cx: &mut TestAppContext) {
    let (source, _, cx) = mount(cx);
    let tokens = Tokens::light();
    cx.update(|w, cx| Dialog::new("glass-check", "Glass").open(w, cx));
    present(cx, &source);
    let modal_bounds = cx.debug_bounds("modal-surface").unwrap();
    let pending_fills = cx.update(|window, _| {
        let target = modal_bounds.scale(window.scale_factor());
        window
            .painted_quads()
            .into_iter()
            .filter(|q| q.bounds == target)
            .filter_map(|q| q.background.as_solid())
            .collect::<Vec<_>>()
    });
    assert!(
        pending_fills.contains(&Hsla::from(tokens.dialog_surface())),
        "fallback fill expected before blur completes: {pending_fills:?}"
    );
    ready(cx, &source);
    let modal_bounds = cx.debug_bounds("modal-surface").unwrap();
    let ready_fills = cx.update(|window, _| {
        let target = modal_bounds.scale(window.scale_factor());
        window
            .painted_quads()
            .into_iter()
            .filter(|q| q.bounds == target)
            .filter_map(|q| q.background.as_solid())
            .collect::<Vec<_>>()
    });
    assert!(
        ready_fills.contains(&Hsla::from(tokens.dialog_glass_surface())),
        "glass fill expected once blur is ready: {ready_fills:?}"
    );
    assert!(!ready_fills.contains(&Hsla::from(tokens.dialog_surface())));
}
