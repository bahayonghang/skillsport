//! Virtualized searchable `ui::FontPicker` interaction tests (UI-02):
//! bilingual EN/ZH filtering, custom-entry option, keyboard navigation
//! (`Up` / `Down` / `Home` / `End` / `Enter` / `Esc`), and focus restoration.

mod support;

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    Context, FocusHandle, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    TestAppContext, Window,
};
use skillport_desktop::platform::fonts::{build_font_entries, FontEntry};
use skillport_desktop::ui::{build_picker_rows, Dialog, FontPicker, PickerRow};
use support::ui::{bounds, click, focus, is_focused, modal_ids, mount, press, redraw, Log};

fn sample_entries() -> Arc<[FontEntry]> {
    let aliases = HashMap::from([
        (
            "microsoft yahei".into(),
            vec![
                ("en-US".into(), "Microsoft YaHei".into()),
                ("zh-CN".into(), "微软雅黑".into()),
            ],
        ),
        (
            "simsun".into(),
            vec![
                ("en-US".into(), "SimSun".into()),
                ("zh-CN".into(), "宋体".into()),
            ],
        ),
    ]);
    Arc::from(build_font_entries(
        vec![
            "Cascadia Code".into(),
            "Microsoft YaHei".into(),
            "Segoe UI Variable".into(),
            "SimSun".into(),
        ],
        &aliases,
        true,
    ))
}

fn many_entries(count: usize) -> Arc<[FontEntry]> {
    let names = (1..=count).map(|i| format!("Test Font {i:03}")).collect();
    Arc::from(build_font_entries(names, &HashMap::new(), false))
}

struct PickerHarness {
    trigger: FocusHandle,
    entries: Arc<[FontEntry]>,
    selected: Option<SharedString>,
    log: Log,
}

impl Render for PickerHarness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let log = self.log.clone();
        gpui::div().size_full().child(
            FontPicker::new("test-font-picker", "Interface font")
                .debug_id("font-picker")
                .entries(self.entries.clone())
                .selected(self.selected.clone())
                .system_label("System default")
                .search_placeholder("Search fonts...")
                .track_focus(&self.trigger)
                .on_select(move |choice, _, cx| {
                    log.push(choice.clone().unwrap_or_else(|| "<system>".into()));
                    view.update(cx, |harness, cx| {
                        harness.selected = choice.map(SharedString::from);
                        cx.notify();
                    });
                }),
        )
    }
}

fn mount_picker<'a>(
    cx: &'a mut TestAppContext,
    entries: Arc<[FontEntry]>,
    selected: Option<&str>,
) -> (
    gpui::Entity<PickerHarness>,
    FocusHandle,
    Log,
    &'a mut gpui::VisualTestContext,
) {
    let log = Log::default();
    let recorder = log.clone();
    let initial = selected.map(|s| SharedString::from(s.to_string()));
    let (view, vcx) = mount(cx, move |_, cx| PickerHarness {
        trigger: cx.focus_handle(),
        entries,
        selected: initial,
        log: recorder,
    });
    let trigger = vcx.update(|_, cx| view.read(cx).trigger.clone());
    (view, trigger, log, vcx)
}

#[test]
fn build_picker_rows_includes_system_default_bilingual_hits_and_custom_option() {
    let entries = sample_entries();

    let empty = build_picker_rows(&entries, "", "System default");
    assert_eq!(empty.first(), Some(&PickerRow::SystemDefault));
    assert_eq!(empty.len(), 1 + entries.len());

    // System query keeps SystemDefault row.
    let sys_zh = build_picker_rows(&entries, "默认", "System default");
    assert_eq!(sys_zh.first(), Some(&PickerRow::SystemDefault));

    // Bilingual Chinese query resolves to the canonical GPUI family without a redundant custom row.
    let zh_exact = build_picker_rows(&entries, "微软雅黑", "System default");
    assert_eq!(
        zh_exact,
        vec![PickerRow::Installed {
            family: "Microsoft YaHei".into(),
            localized: Some("微软雅黑".into()),
        }]
    );

    // Non-installed custom query offers Custom option.
    let custom = build_picker_rows(&entries, "My Custom Font", "System default");
    assert_eq!(custom, vec![PickerRow::Custom("My Custom Font".into())]);
}

#[gpui::test]
fn keyboard_navigation_bilingual_filter_and_focus_restoration(cx: &mut TestAppContext) {
    let (_view, trigger, log, cx) = mount_picker(cx, sample_entries(), None);
    focus(cx, &trigger);

    // Open with Enter: search input takes focus, flyout is visible.
    cx.simulate_keystrokes("enter");
    redraw(cx);
    assert!(!is_focused(cx, &trigger), "flyout search should take focus");
    assert!(cx.debug_bounds("font-picker-flyout").is_some());

    // Esc cancels without changing selection and restores focus to trigger.
    cx.simulate_keystrokes("escape");
    redraw(cx);
    assert!(log.entries().is_empty());
    assert!(cx.debug_bounds("font-picker-flyout").is_none());
    assert!(is_focused(cx, &trigger), "Esc restores focus to trigger");

    // Re-open with Space, filter by Chinese localized alias, press Enter.
    cx.simulate_keystrokes("space");
    redraw(cx);
    assert!(cx.debug_bounds("font-picker-flyout").is_some());
    cx.simulate_input("雅黑");
    redraw(cx);
    cx.simulate_keystrokes("enter");
    redraw(cx);
    assert_eq!(log.entries(), ["Microsoft YaHei"]);
    assert!(cx.debug_bounds("font-picker-flyout").is_none());
    assert!(is_focused(cx, &trigger), "Enter restores focus to trigger");

    // Re-open, use Home to jump to System default (row 0), press Enter.
    cx.simulate_keystrokes("enter");
    redraw(cx);
    cx.simulate_keystrokes("home enter");
    redraw(cx);
    assert_eq!(log.entries(), ["Microsoft YaHei", "<system>"]);
    assert!(is_focused(cx, &trigger));

    // Re-open, type a custom non-installed font name, press Enter -> applies custom value.
    cx.simulate_keystrokes("enter");
    redraw(cx);
    cx.simulate_input("Custom Serif Pro");
    redraw(cx);
    cx.simulate_keystrokes("enter");
    redraw(cx);
    assert_eq!(
        log.entries(),
        ["Microsoft YaHei", "<system>", "Custom Serif Pro"]
    );
    assert!(is_focused(cx, &trigger));
}

#[gpui::test]
fn a_dialog_supersedes_the_font_flyout_and_its_search(cx: &mut TestAppContext) {
    let (_, trigger, log, cx) = mount_picker(cx, sample_entries(), None);
    focus(cx, &trigger);
    press(cx, "enter");
    cx.simulate_input("雅黑");
    let old = bounds(cx, "font-picker-row-0").center();
    assert!(modal_ids(cx).is_empty());

    cx.update(|window, cx| Dialog::new("confirm", "Confirm").open(window, cx));
    redraw(cx);
    click(cx, old.x, old.y);
    assert!(
        log.entries().is_empty(),
        "covered font row received a click"
    );
    assert!(cx.debug_bounds("font-picker-flyout").is_none());
    assert_eq!(modal_ids(cx).len(), 1);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    assert!(cx.debug_bounds("font-picker-flyout").is_none());

    focus(cx, &trigger);
    press(cx, "enter home enter");
    assert_eq!(log.entries(), ["<system>"], "the old query is gone");
    assert!(is_focused(cx, &trigger));
}

#[gpui::test]
fn virtualized_large_list_supports_end_up_down_and_mouse_click(cx: &mut TestAppContext) {
    let (_view, trigger, log, cx) = mount_picker(cx, many_entries(240), None);
    focus(cx, &trigger);

    // Open, jump to End (240th font), step Up once (239th font), press Enter.
    cx.simulate_keystrokes("enter");
    redraw(cx);
    cx.simulate_keystrokes("end up enter");
    redraw(cx);
    assert_eq!(log.entries(), ["Test Font 239"]);
    assert!(is_focused(cx, &trigger));

    // Open by mouse click on trigger, filter to a unique font, click row 0.
    let trigger_area = bounds(cx, "font-picker");
    click(cx, trigger_area.center().x, trigger_area.center().y);
    assert!(cx.debug_bounds("font-picker-flyout").is_some());
    cx.simulate_input("Test Font 042");
    redraw(cx);
    let row = bounds(cx, "font-picker-row-0");
    click(cx, row.center().x, row.center().y);
    assert_eq!(log.entries(), ["Test Font 239", "Test Font 042"]);
    assert!(cx.debug_bounds("font-picker-flyout").is_none());
    assert!(is_focused(cx, &trigger));
}
