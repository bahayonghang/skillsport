//! `TextInput` against a clipboard and the accessibility tree: pasting never
//! adds characters the clipboard did not hold, and a masked value stays out of
//! what a screen reader can read.

mod support;

use gpui::{
    ClipboardItem, Context, Entity, Focusable as _, IntoElement, ParentElement as _, Render,
    Styled as _, TestAppContext, VisualTestContext, Window,
};
use skillport_desktop::ui::{input_state, InputEvent, InputState, TextInput};
use support::ui::{accessible_tree, focus, mount, press, redraw, Log};

struct Form {
    state: Entity<InputState>,
    disabled: bool,
    log: Log,
}

impl Form {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = input_state("Password", window, cx);
        cx.subscribe(&state, |form, _, event: &InputEvent, _| {
            if matches!(event, InputEvent::Change) {
                form.log.push("change");
            }
        })
        .detach();
        Self {
            state,
            disabled: false,
            log: Log::default(),
        }
    }
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div().w_full().child(
            TextInput::new("password", &self.state)
                .label("Password")
                .disabled(self.disabled),
        )
    }
}

fn paste(cx: &mut VisualTestContext, text: &str) {
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(text.into())));
    press(cx, "secondary-v");
}

fn text(form: &Entity<Form>, cx: &mut VisualTestContext) -> String {
    form.read_with(cx, |form, cx| form.state.read(cx).value().to_string())
}

#[gpui::test]
fn pasted_line_breaks_leave_nothing_behind(cx: &mut TestAppContext) {
    let (form, cx) = mount(cx, Form::new);
    let handle = cx.update(|_, cx| form.read(cx).state.read(cx).focus_handle(cx));
    focus(cx, &handle);

    // Copied from a terminal or a password manager, a secret often ends with
    // a line break. A trailing space instead of it would be a wrong password.
    for (clipboard, expected) in [
        ("s3cret\n", "s3cret"),
        ("s3cret\r\n", "s3cret"),
        ("https://example.com/a\nb", "https://example.com/ab"),
        ("two words ", "two words "),
    ] {
        press(cx, "secondary-a");
        paste(cx, clipboard);
        assert_eq!(text(&form, cx), expected, "pasting {clipboard:?}");
    }
}

#[gpui::test]
fn a_pasted_line_replaces_the_selection_as_one_undoable_edit(cx: &mut TestAppContext) {
    let (form, cx) = mount(cx, Form::new);
    let handle = cx.update(|_, cx| form.read(cx).state.read(cx).focus_handle(cx));
    focus(cx, &handle);
    cx.simulate_input("typed");
    press(cx, "secondary-a");
    form.read_with(cx, |form, _| form.log.take());

    paste(cx, "pasted\n");
    assert_eq!(text(&form, cx), "pasted");
    assert!(
        !form.read_with(cx, |form, _| form.log.entries()).is_empty(),
        "a form that enables its button on change hears about the paste"
    );
    // The caret is at the end of what was pasted.
    cx.simulate_input("!");
    assert_eq!(text(&form, cx), "pasted!");
    press(cx, "secondary-z secondary-z");
    assert_eq!(text(&form, cx), "typed");
}

#[gpui::test]
fn a_disabled_field_refuses_a_pasted_line(cx: &mut TestAppContext) {
    let (form, cx) = mount(cx, Form::new);
    let handle = cx.update(|_, cx| form.read(cx).state.read(cx).focus_handle(cx));
    focus(cx, &handle);
    cx.simulate_input("kept");
    form.update(cx, |form, cx| {
        form.disabled = true;
        cx.notify();
    });
    redraw(cx);

    paste(cx, "late\n");
    assert_eq!(text(&form, cx), "kept");
}

#[gpui::test]
fn a_masked_value_stays_out_of_the_accessibility_tree(cx: &mut TestAppContext) {
    let (form, cx) = mount(cx, |window, cx| {
        let form = Form::new(window, cx);
        form.state.update(cx, |state, cx| {
            state.set_masked(true, window, cx);
            state.set_value("hunter2", window, cx);
        });
        form
    });
    let handle = cx.update(|_, cx| form.read(cx).state.read(cx).focus_handle(cx));
    focus(cx, &handle);
    cx.simulate_accessibility_activation();
    redraw(cx);

    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("accessibility tree is active");
    let tree = accessible_tree(&json);
    let field = tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .find(|node| node["aria"]["label"] == "Password")
        .unwrap_or_else(|| panic!("no named field in {json}"));
    assert_eq!(field["aria"]["role"], "PasswordInput");
    assert!(!json.contains("hunter2"), "the value is readable: {json}");
}
