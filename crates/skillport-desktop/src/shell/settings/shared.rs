//! Shared presentation for the settings backed by core operations.
use super::SettingsPage;
use crate::i18n::{format_backend_error, keys, t, Key};
use crate::theme::{
    self,
    tokens::{radius, settings as geo, spacing},
    typography::{TextRole, TypographyExt as _},
};
use crate::ui::{
    ring, settings_icon, Button, Dialog, DialogAction, Icon, InputState, KubaiIcon, KubaiVariant,
    SettingExpander, SettingRow, TextInput,
};
use crate::views::settings::entry;
use gpui::{
    AnyElement, App, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window,
};
use skillport_core::ipc_error::IpcError;

/// Section-specific unique retry button ids so concurrent failures across merged
/// tabs never collide in GPUI's element ID namespace.
pub(super) const RETRY_SOURCES: &str = "settings-retry-sources";
pub(super) const RETRY_PLATFORMS: &str = "settings-retry-platforms";
pub(super) const RETRY_INTEGRATIONS: &str = "settings-retry-integrations";

impl SettingsPage {
    pub(super) fn section(&self, id: &'static str, cx: &App) -> SettingExpander {
        let meta = entry(id).expect("registered settings section");
        let open = self.expander_open(id, cx);
        let title = t(meta.title);
        SettingExpander::new(id, title.clone(), self.toggle_label(&title, open), open)
            .icon(settings_icon(id).expect("registered settings icon"))
            .description(t(meta.description.expect("section description")))
            .highlighted(self.is_highlighted(id))
            .on_toggle(self.toggle_handler(id))
    }

    pub(super) fn item(&self, id: &'static str, row: SettingRow) -> AnyElement {
        self.anchor(id, row.highlighted(self.is_highlighted(id)))
    }

    /// Unwrapped section header (`About`, `Platforms`, `Remote Targets`):
    /// consistent `Role::Heading` + `TextRole::Title`, invariant padding so
    /// search highlight rings never shift layout, and anchored for search jumps.
    pub(super) fn section_header(
        &self,
        id: &'static str,
        icon: Option<KubaiIcon>,
        title: SharedString,
        description: SharedString,
        cx: &App,
    ) -> AnyElement {
        let tokens = theme::tokens(cx);
        let selector = format!("setting-{id}");
        let mut header = gpui::div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .role(Role::Heading)
            .aria_label(title.clone())
            .flex()
            .flex_row()
            .items_center()
            .gap(geo::CARD_ICON_GAP)
            .w_full()
            .px(spacing::XS)
            .py(spacing::XS)
            .rounded(radius::CARD)
            .children(icon.map(|glyph| {
                let icon_selector =
                    format!("setting-{id}-icon:{}", glyph.path(KubaiVariant::Outline));
                gpui::div()
                    .debug_selector(move || icon_selector)
                    .flex_shrink_0()
                    .text_color(tokens.ink)
                    .child(Icon::new(glyph).size(geo::CARD_ICON))
            }))
            .child(
                gpui::div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        gpui::div()
                            .text_role(TextRole::Title)
                            .text_color(tokens.ink)
                            .child(title),
                    )
                    .child(
                        gpui::div()
                            .text_role(TextRole::Meta)
                            .text_color(tokens.muted)
                            .child(description),
                    ),
            );
        if self.is_highlighted(id) {
            header = header.bg(tokens.selection).shadow(ring(tokens.accent));
        }
        self.anchor(id, header)
    }
}

pub(super) fn actions() -> gpui::Div {
    gpui::div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(spacing::SM)
}

pub(super) fn stack() -> gpui::Div {
    gpui::div()
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .gap(spacing::SM)
}

pub(super) fn note(text: SharedString, is_error: bool, cx: &App) -> gpui::Div {
    let tokens = theme::tokens(cx);
    gpui::div()
        .text_role(TextRole::Meta)
        .text_color(if is_error {
            tokens.danger
        } else {
            tokens.muted
        })
        .child(text)
}

pub(super) fn issue(error: &IpcError, cx: &App) -> AnyElement {
    note(format_backend_error(error), true, cx).into_any_element()
}

pub(super) fn retry(
    id: &'static str,
    error: &IpcError,
    handler: impl Fn(&mut App) + 'static,
    cx: &App,
) -> AnyElement {
    actions()
        .child(issue(error, cx))
        .child(
            gpui::div().debug_selector(move || id.into()).child(
                Button::new(id, t(keys::common::retry)).on_click(move |_, _, cx| handler(cx)),
            ),
        )
        .into_any_element()
}

pub(super) fn confirm(
    title: SharedString,
    action: Key,
    handler: impl Fn(&mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    Dialog::new("settings-confirm", title)
        .alert(true)
        .action(DialogAction::cancel())
        .action(DialogAction::new("confirm", t(action), move |_, cx| handler(cx)).destructive())
        .open(window, cx);
}

/// The editor may have been dismissed while a save was in flight. Check
/// that the original view still owns the dialog before touching the layer.
pub(super) fn completion<V: 'static>(
    key: &'static str,
    window: &Window,
    cx: &gpui::Context<V>,
    feedback: fn(&mut V) -> &mut crate::ui::ActionFeedback,
) -> crate::models::settings_data::Done {
    let view = cx.weak_entity();
    let handle = window.window_handle();
    Box::new(move |result, cx| {
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                let _ = view.update(cx, |editor, cx| match result {
                    Ok(()) => crate::ui::close_dialog(key, window, cx),
                    Err(error) => {
                        crate::ui::report_failure(
                            feedback(editor),
                            format_backend_error(&error),
                            window,
                            cx,
                        );
                        cx.notify();
                    }
                });
            });
        });
    })
}

pub(super) fn field(id: &'static str, title: Key, input: &Entity<InputState>) -> gpui::Div {
    stack()
        .child(gpui::div().text_role(TextRole::Meta).child(t(title)))
        .child(TextInput::new(id, input).label(t(title)))
}

/// Two equal-width cards placed side-by-side on wide viewports (`>= 1080 px`).
pub(super) fn card_pair(left: AnyElement, right: AnyElement, stretch: bool) -> AnyElement {
    let row = gpui::div()
        .flex()
        .flex_row()
        .w_full()
        .gap(geo::GRID_GAP)
        .child(gpui::div().flex().flex_col().flex_1().min_w_0().child(left))
        .child(
            gpui::div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(right),
        );
    if stretch {
        row.items_stretch().into_any_element()
    } else {
        row.items_start().into_any_element()
    }
}

/// Two [`SettingRow`]s placed side-by-side inside a [`SettingExpander`] with a
/// 1 px hairline divider between columns (no nested cards).
pub(super) fn row_pair(left: AnyElement, right: AnyElement, cx: &App) -> AnyElement {
    let tokens = theme::tokens(cx);
    gpui::div()
        .flex()
        .flex_row()
        .items_stretch()
        .w_full()
        .border_t_1()
        .border_color(tokens.divider)
        .child(gpui::div().flex().flex_col().flex_1().min_w_0().child(left))
        .child(
            gpui::div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .border_l_1()
                .border_color(tokens.divider)
                .child(right),
        )
        .into_any_element()
}

/// Arrange a sequence of expander rows into balanced 2-column pairs when
/// `wide`, keeping any lone trailing row full-width.
pub(super) fn layout_expander_rows(rows: Vec<SettingRow>, wide: bool, cx: &App) -> Vec<AnyElement> {
    if !wide || rows.len() < 2 {
        return rows
            .into_iter()
            .map(IntoElement::into_any_element)
            .collect();
    }
    let mut out = Vec::with_capacity(rows.len().div_ceil(2));
    let mut iter = rows.into_iter();
    while let Some(first) = iter.next() {
        if let Some(second) = iter.next() {
            out.push(row_pair(
                first.no_top_border().fill_height().into_any_element(),
                second
                    .no_top_border()
                    .compact_indent()
                    .fill_height()
                    .into_any_element(),
                cx,
            ));
        } else {
            out.push(first.into_any_element());
        }
    }
    out
}

/// Arrange switch/action items into `cols` equal-width columns (or a clean
/// vertical single-column stack when `cols <= 1`).
pub(super) fn switch_grid(items: Vec<AnyElement>, cols: usize) -> AnyElement {
    let cols = cols.max(1);
    if cols == 1 {
        return gpui::div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .gap(spacing::XS)
            .children(items)
            .into_any_element();
    }
    let mut container = gpui::div()
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .gap(spacing::SM);
    let mut iter = items.into_iter().peekable();
    while iter.peek().is_some() {
        let mut row = gpui::div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .min_w_0()
            .gap(geo::GRID_GAP);
        for _ in 0..cols {
            let cell = match iter.next() {
                Some(item) => gpui::div().flex_1().min_w_0().child(item),
                None => gpui::div().flex_1().min_w_0(),
            };
            row = row.child(cell);
        }
        container = container.child(row);
    }
    container.into_any_element()
}
