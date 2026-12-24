//! A test window with the component layer installed (`gpui_kit::init`,
//! `theme::init`, `ui::init`, gpui-base `Root` at the window root), plus a
//! call recorder for component callbacks.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    point, AppContext as _, Bounds, Context, Entity, FocusHandle, KeyDownEvent, KeyUpEvent,
    Keystroke, Modifiers, Pixels, Render, SharedString, TestAppContext, VisualTestContext, Window,
};
use skillport_desktop::platform::material::Backdrop;
use skillport_desktop::theme::{self, tokens::Mode};
use skillport_desktop::ui::{self, OverlayLayer};

/// Records the callbacks a component ran, in order.
#[derive(Clone, Default)]
pub struct Log(Rc<RefCell<Vec<String>>>);

impl Log {
    pub fn push(&self, entry: impl Into<String>) {
        self.0.borrow_mut().push(entry.into());
    }

    pub fn entries(&self) -> Vec<String> {
        self.0.borrow().clone()
    }

    /// The entries so far, leaving the log empty.
    pub fn take(&self) -> Vec<String> {
        self.0.take()
    }

    /// A `Fn(&mut Window, &mut App)` that records `entry`.
    pub fn recorder(&self, entry: &'static str) -> impl Fn(&mut Window, &mut gpui::App) + 'static {
        let log = self.clone();
        move |_, _| log.push(entry)
    }
}

/// An accessibility tree dump with the names Windows reads out: a plain text
/// (`Role::Label`) is named by its value, and a label on one is lost.
pub fn accessible_tree(json: &str) -> serde_json::Value {
    let mut tree: serde_json::Value = serde_json::from_str(json).unwrap();
    for node in tree["nodes"].as_object_mut().unwrap().values_mut() {
        let aria = &mut node["aria"];
        if aria["role"] == "Label" {
            aria["label"] = aria["value"].clone();
        }
    }
    tree
}

/// Open a window whose root is a gpui-base `Root` around the view `build`
/// returns, with the theme and component layer installed first.
pub fn mount<V: Render + 'static>(
    cx: &mut TestAppContext,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V,
) -> (Entity<V>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(Backdrop::Opaque, Mode::Light, cx);
        ui::init(cx);
    });
    let mut view = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let inner = cx.new(|cx| build(window, cx));
        view = Some(inner.clone());
        gpui_base::Root::new(inner, window, cx)
    });
    cx.update(|window, cx| {
        window.activate_window();
        window.draw(cx).clear(cx);
    });
    (view.expect("view built"), cx)
}

pub fn focus(cx: &mut VisualTestContext, handle: &FocusHandle) {
    cx.update(|window, cx| {
        handle.focus(window, cx);
        window.draw(cx).clear(cx);
    });
}

pub fn is_focused(cx: &mut VisualTestContext, handle: &FocusHandle) -> bool {
    cx.update(|window, _| handle.is_focused(window))
}

/// Press and release each key with a frame in between. GPUI turns Enter /
/// Space into a click on key-up (`simulate_keystrokes` sends key-down only),
/// so activating a focused button needs the full press.
pub fn press(cx: &mut VisualTestContext, keys: &str) {
    for key in keys.split_whitespace() {
        redraw(cx);
        let keystroke =
            cx.update(|_, cx| Keystroke::parse_with_os(key, cx.platform_info().os).unwrap());
        cx.simulate_event(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        redraw(cx);
        cx.simulate_event(KeyUpEvent { keystroke });
        redraw(cx);
    }
}

/// Draw a frame so the latest state is laid out and hit-testable.
pub fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
}

pub fn click(cx: &mut VisualTestContext, x: Pixels, y: Pixels) {
    redraw(cx);
    cx.simulate_click(point(x, y), Modifiers::default());
    redraw(cx);
}

pub fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    redraw(cx);
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("no element tagged {selector:?}"))
}

pub fn modal_ids(cx: &mut VisualTestContext) -> Vec<SharedString> {
    cx.update(|window, cx| layer(window, cx).read(cx).modal_ids())
}

pub fn toast_messages(cx: &mut VisualTestContext) -> Vec<SharedString> {
    cx.update(|window, cx| layer(window, cx).read(cx).toast_messages())
}

fn layer(window: &Window, cx: &gpui::App) -> Entity<OverlayLayer> {
    OverlayLayer::of(window, cx).expect("ui::init registered the overlay layer")
}
