//! Dialog and Sheet (drawer).
//!
//! Both are modal: an opaque `scrim` covers the page, focus moves into the
//! surface and is trapped there (`Tab` cycles), `Esc` closes the top modal and
//! focus returns to where it was. A dialog keeps the app's only outer shadow
//! (`DESIGN.md` "Do"); a sheet slides from the right edge, has no shadow and
//! also closes on a scrim click.
//!
//! The body is any view, so a page can show loading / inline errors inside an
//! open dialog by re-rendering its own view (the 1.x async-error-feedback
//! contract keeps the dialog open on failure).

use std::rc::Rc;

use gpui::{
    point, AnyElement, AnyView, App, BoxShadow, Context, ElementId, Hsla, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Pixels, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window,
};
use gpui_base::FocusTrapElement as _;

use super::button::{Button, ButtonVariant, IconButton};
use super::icon::IconName;
use super::layer::{with_layer, CloseModal, OpenModal, OverlayLayer, MODAL_CONTEXT};
use crate::i18n::{keys, t};
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, Tokens};
use crate::theme::typography::{TextRole, TypographyExt as _};

/// A callback that only needs the window and app.
pub type WindowHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// A footer button of a dialog or sheet.
#[derive(Clone)]
pub struct DialogAction {
    pub id: SharedString,
    pub label: SharedString,
    pub variant: ButtonVariant,
    /// Close the modal before running `on_click` (default `true`). Async
    /// submits that must keep the dialog open on failure set `false` and
    /// close it themselves on success.
    pub closes: bool,
    pub on_click: WindowHandler,
}

impl DialogAction {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            variant: ButtonVariant::Secondary,
            closes: true,
            on_click: Rc::new(on_click),
        }
    }

    /// The localized "Cancel" button that only closes.
    pub fn cancel() -> Self {
        Self::new("cancel", t(keys::common::cancel), |_, _| {})
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn primary(self) -> Self {
        self.variant(ButtonVariant::Primary)
    }

    pub fn destructive(self) -> Self {
        self.variant(ButtonVariant::Destructive)
    }

    pub fn keep_open(mut self) -> Self {
        self.closes = false;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModalKind {
    Dialog,
    Sheet,
}

/// A dialog or sheet description; open it with [`Dialog::open`].
#[derive(Clone)]
pub struct Dialog {
    pub(crate) key: SharedString,
    pub(crate) kind: ModalKind,
    title: SharedString,
    text: Option<SharedString>,
    body: Option<AnyView>,
    actions: Vec<DialogAction>,
    alert: bool,
    dismiss_on_backdrop: bool,
    width: Option<Pixels>,
    pub(crate) on_close: Option<WindowHandler>,
    pub(crate) locked: Option<Rc<std::cell::Cell<bool>>>,
}

impl Dialog {
    /// Opt in for read-only details. Confirmations stay explicit.
    pub fn dismiss_on_backdrop(mut self) -> Self {
        self.dismiss_on_backdrop = true;
        self
    }

    /// A centred dialog. `key` identifies it for [`close_dialog`].
    pub fn new(key: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            key: key.into(),
            kind: ModalKind::Dialog,
            title: title.into(),
            text: None,
            body: None,
            actions: Vec::new(),
            alert: false,
            dismiss_on_backdrop: false,
            width: None,
            on_close: None,
            locked: None,
        }
    }

    /// Surface width (a `tokens` size) instead of the default dialog /
    /// sheet width; the command palette is wider than a dialog.
    pub fn width(mut self, width: Pixels) -> Self {
        self.width = Some(width);
        self
    }

    /// A right-edge sheet / drawer.
    pub fn sheet(key: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            kind: ModalKind::Sheet,
            ..Self::new(key, title)
        }
    }

    /// A plain paragraph under the title.
    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// Any view as the body; it re-renders on its own notifications.
    pub fn body(mut self, view: impl Into<AnyView>) -> Self {
        self.body = Some(view.into());
        self
    }

    pub fn action(mut self, action: DialogAction) -> Self {
        self.actions.push(action);
        self
    }

    /// Announce as an alert dialog (destructive confirmations).
    pub fn alert(mut self, alert: bool) -> Self {
        self.alert = alert;
        self
    }

    /// Runs after the modal closed by any path (button, `Esc`, scrim); the
    /// place to clear dialog-local inline errors.
    pub fn on_close(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }

    /// Keep a committing operation visible through Esc and scrim clicks.
    pub fn lock_while(mut self, locked: Rc<std::cell::Cell<bool>>) -> Self {
        self.locked = Some(locked);
        self
    }

    pub fn open(self, window: &mut Window, cx: &mut App) {
        with_layer(window, cx, |layer, window, cx| layer.open(self, window, cx));
    }
}

/// Close the modal opened with `key`, restoring focus.
pub fn close_dialog(key: &str, window: &mut Window, cx: &mut App) {
    let key = key.to_string();
    with_layer(window, cx, move |layer, window, cx| {
        layer.close(&key, window, cx)
    });
}

fn dialog_shadow(tokens: &Tokens) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: Hsla::from(tokens.dialog_shadow()),
        offset: point(Pixels::ZERO, size::DIALOG_SHADOW_Y),
        blur_radius: size::DIALOG_SHADOW_BLUR,
        spread_radius: Pixels::ZERO,
        inset: false,
    }]
}

fn footer(dialog: &Dialog, cx: &mut Context<OverlayLayer>) -> Option<AnyElement> {
    if dialog.actions.is_empty() {
        return None;
    }
    let buttons = dialog.actions.iter().map(|action| {
        let key = dialog.key.clone();
        let action = action.clone();
        let layer = cx.entity();
        Button::new(ElementId::Name(action.id.clone()), action.label.clone())
            .variant(action.variant)
            .on_click(move |_, window, cx| {
                if action.closes {
                    layer.update(cx, |layer, cx| layer.close(&key, window, cx));
                }
                (action.on_click)(window, cx);
            })
    });
    Some(
        gpui::div()
            .flex()
            .flex_row()
            .justify_end()
            .gap(spacing::SM)
            .children(buttons)
            .into_any_element(),
    )
}

/// One modal: scrim + surface. Only the top one traps focus and handles `Esc`.
pub(crate) fn render_modal(
    modal: &OpenModal,
    is_top: bool,
    _: &mut Window,
    cx: &mut Context<OverlayLayer>,
) -> AnyElement {
    let tokens = theme::tokens(cx);
    let dialog = &modal.dialog;
    let key = dialog.key.clone();
    let title = gpui::div()
        .text_role(TextRole::Title)
        .text_color(tokens.ink)
        .child(dialog.title.clone());
    let text = dialog.text.clone().map(|text| {
        gpui::div()
            .text_role(TextRole::Body)
            .text_color(tokens.ink)
            .child(text)
    });
    let footer = footer(dialog, cx);

    let mut surface = gpui::div()
        .id("surface")
        .role(if dialog.alert {
            Role::AlertDialog
        } else {
            Role::Dialog
        })
        .aria_label(dialog.title.clone())
        .occlude()
        .flex()
        .flex_col()
        .bg(tokens.flyout())
        .border_color(tokens.border)
        .text_role(TextRole::Body)
        .text_color(tokens.ink);
    if is_top {
        surface = surface
            .key_context(MODAL_CONTEXT)
            .track_focus(&modal.focus)
            .on_action(
                cx.listener(|layer, _: &CloseModal, window, cx| layer.close_top(window, cx)),
            );
    }

    let surface = match dialog.kind {
        ModalKind::Dialog => surface
            .w(dialog.width.unwrap_or(size::DIALOG_W))
            .gap(spacing::LG)
            .p(spacing::XL)
            .border_1()
            .rounded(radius::DIALOG)
            .shadow(dialog_shadow(&tokens))
            .child(title)
            .children(text)
            .children(dialog.body.clone())
            .children(footer),
        ModalKind::Sheet => {
            let close_key = key.clone();
            let layer = cx.entity();
            surface
                .h_full()
                .w(dialog.width.unwrap_or(size::SHEET_W))
                .border_l_1()
                .shadow_none()
                .child(
                    gpui::div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .h(size::PAGE_HEADER)
                        .flex_shrink_0()
                        .pl(spacing::XL)
                        .pr(spacing::MD)
                        .border_b_1()
                        .border_color(tokens.divider)
                        .child(title)
                        .child(
                            IconButton::new("close", IconName::Close, t(keys::common::close))
                                .on_click(move |_, window, cx| {
                                    layer
                                        .update(cx, |layer, cx| layer.close(&close_key, window, cx))
                                }),
                        ),
                )
                .child(
                    gpui::div()
                        .id("body")
                        .flex()
                        .flex_col()
                        .gap(spacing::LG)
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .p(spacing::XL)
                        .children(text)
                        .children(dialog.body.clone()),
                )
                .children(footer.map(|footer| {
                    gpui::div()
                        .flex_shrink_0()
                        .p(spacing::LG)
                        .border_t_1()
                        .border_color(tokens.divider)
                        .child(footer)
                }))
        }
    };
    let surface = if is_top {
        surface.focus_trap("trap", &modal.focus).into_any_element()
    } else {
        surface.into_any_element()
    };

    // The scrim starts below the self-drawn title bar, so the caption buttons
    // and the drag region stay usable while a modal is open.
    let mut scrim = gpui::div()
        .id(ElementId::Name(key.clone()))
        .absolute()
        .top(size::TITLE_BAR)
        .left_0()
        .right_0()
        .bottom_0()
        .occlude()
        .bg(tokens.scrim())
        .flex();
    scrim = match dialog.kind {
        ModalKind::Dialog => {
            let centered = scrim.items_center().justify_center();
            if dialog.dismiss_on_backdrop {
                let layer = cx.entity();
                centered.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    layer.update(cx, |layer, cx| layer.close(&key, window, cx))
                })
            } else {
                centered
            }
        }
        ModalKind::Sheet => {
            let layer = cx.entity();
            scrim
                .justify_end()
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    layer.update(cx, |layer, cx| layer.close(&key, window, cx))
                })
        }
    };
    scrim.child(surface).into_any_element()
}
