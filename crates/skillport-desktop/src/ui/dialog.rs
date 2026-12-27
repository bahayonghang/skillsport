//! Dialog and Sheet (drawer).
//!
//! Both are modal: a `scrim` covers the page below the title bar (translucent
//! dim veil in Mica chains, opaque fallback in solid / high-contrast /
//! reduced-transparency chains), focus moves into the surface and is trapped
//! there (`Tab` cycles), `Esc` closes the top modal and focus returns to where
//! it was. A centred dialog keeps the app's only outer shadow (`DESIGN.md`
//! "Do") with a glass `dialog_surface` and 1 px top specular inner highlight,
//! and supports an opt-in closable header bar with viewport-clamped scrolling;
//! with [`Dialog::step_back`] it sits on the system material instead of the
//! page. A sheet slides from the right edge, has no shadow and closes on a scrim
//! click.
//!
//! The body is any view, so a page can show loading / inline errors inside an
//! open dialog by re-rendering its own view (the 1.x async-error-feedback
//! contract keeps the dialog open on failure).

use std::rc::Rc;

use gpui::{
    point, AnyElement, AnyView, App, BoxShadow, Context, ElementId, Hsla, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Pixels, Role, SharedString, Size,
    StatefulInteractiveElement as _, Styled as _, Window,
};
use gpui_base::FocusTrapElement as _;

use super::button::{Button, ButtonVariant, IconButton};
use super::icon::IconName;
use super::layer::{with_layer, CloseModal, OpenModal, OverlayLayer, MODAL_CONTEXT};
use crate::i18n::{keys, t};
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, Tint};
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
    closable: bool,
    fixed_height: bool,
    merged_header: bool,
    pub(crate) step_back: bool,
    width: Option<Pixels>,
    max_height: Option<Pixels>,
    live_height: Option<Rc<std::cell::Cell<Pixels>>>,
    workspace: Option<(Rc<std::cell::Cell<bool>>, Size<Pixels>)>,
    pub(crate) on_close: Option<WindowHandler>,
    pub(crate) locked: Option<Rc<std::cell::Cell<bool>>>,
}

impl Dialog {
    /// Opt in for read-only details. Confirmations stay explicit.
    pub fn dismiss_on_backdrop(mut self) -> Self {
        self.dismiss_on_backdrop = true;
        self
    }

    /// Opt in to a standard header bar with a close `IconButton` and an
    /// internally scrollable body clamped to the viewport. Default
    /// [`Dialog::new`] omits this so confirmation dialogs keep their original
    /// Tab order (`Cancel -> primary action`).
    pub fn closable(mut self) -> Self {
        self.closable = true;
        self
    }

    /// Opt in to a fixed-height closable dialog (`min(max_height, available)`)
    /// whose body region is a non-scrolling flex column so the hosted view owns
    /// its fixed strips, flexible scroll area, and pinned action region.
    pub fn fixed_height(mut self) -> Self {
        self.closable = true;
        self.fixed_height = true;
        self
    }

    /// Opt in to a hosted-view merged header bar: `Dialog` omits its outer
    /// title strip and delegates the `52 px` top header bar (including
    /// [`dialog_close_button`]) to the hosted body view while retaining
    /// viewport clamping, the 1 px top specular highlight, `step_back()`,
    /// `dismiss_on_backdrop()`, `lock_while()`, focus trap, `Esc` dismissal,
    /// and focus restoration.
    pub fn merged_header(mut self) -> Self {
        self.merged_header = true;
        self
    }

    /// Opt in to the workspace step-back of a centred dialog: under Mica
    /// nothing below the title bar is painted while it is open except the
    /// dialog itself, what is stacked above it and the toasts, and its thinner
    /// scrim and fill let the system material through. The page and the modals
    /// below stay mounted. Opaque chains render as without it.
    pub fn step_back(mut self) -> Self {
        self.step_back = true;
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
            closable: false,
            fixed_height: false,
            merged_header: false,
            step_back: false,
            width: None,
            max_height: None,
            live_height: None,
            workspace: None,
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

    /// Optional maximum height cap for centred dialogs (still clamped to the
    /// available viewport below the title bar).
    pub fn max_height(mut self, max_h: Pixels) -> Self {
        self.max_height = Some(max_h);
        self
    }

    /// Height cap that the hosted view may change while the dialog is open,
    /// followed by [`notify_modal`]. Replaces [`Self::max_height`] and keeps
    /// the same viewport clamp.
    pub fn height_from(mut self, height: Rc<std::cell::Cell<Pixels>>) -> Self {
        self.live_height = Some(height);
        self
    }

    /// Expand a content-sized form into a bounded workspace for virtual lists
    /// without replacing the modal or its focus trap. Notify on mode changes.
    pub fn workspace_when(
        mut self,
        expanded: Rc<std::cell::Cell<bool>>,
        size: Size<Pixels>,
    ) -> Self {
        self.workspace = Some((expanded, size));
        self.closable()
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

/// Whether the open modal with `key` is currently locked by [`Dialog::lock_while`].
pub fn modal_locked(key: &str, window: &Window, cx: &App) -> bool {
    OverlayLayer::of(window, cx).is_some_and(|layer| layer.read(cx).is_locked(key))
}

/// Standard close `IconButton` for a [`Dialog::merged_header`] view.
/// Keeps the `dialog-close` debug selector, localized accessible name,
/// and [`Dialog::lock_while`] disabled state aligned with `OverlayLayer`.
pub fn dialog_close_button(key: impl Into<SharedString>, window: &Window, cx: &App) -> gpui::Div {
    let key = key.into();
    let is_locked = modal_locked(&key, window, cx);
    gpui::div().debug_selector(|| "dialog-close".into()).child(
        IconButton::new("close", IconName::Close, t(keys::common::close))
            .disabled(is_locked)
            .on_click(move |_, window, cx| close_dialog(&key, window, cx)),
    )
}

/// Notify the window's overlay layer after changing a value it shares with a
/// hosted view ([`Dialog::lock_while`], [`Dialog::height_from`]), so the open
/// dialog reflects it immediately.
pub fn notify_modal(window: &mut Window, cx: &mut App) {
    with_layer(window, cx, |_, window, cx| {
        cx.notify();
        window.refresh();
    });
}

/// Shared viewport clamping formula for centered dialogs.
pub fn clamp_dialog_size(
    viewport: Size<Pixels>,
    width: Pixels,
    max_height: Option<Pixels>,
) -> Size<Pixels> {
    let max_dialog_w = (viewport.width - size::DIALOG_VIEWPORT_MARGIN).max(size::DIALOG_MIN_W);
    let viewport_max_h =
        (viewport.height - size::TITLE_BAR - size::DIALOG_VIEWPORT_MARGIN).max(size::DIALOG_MIN_H);
    let dialog_w = width.min(max_dialog_w).min(viewport.width);
    let dialog_h = max_height.map_or(viewport_max_h, |limit| limit.min(viewport_max_h));
    gpui::size(dialog_w, dialog_h)
}

fn dialog_shadow(color: Tint) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: Hsla::from(color),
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

/// One modal: scrim + surface. Only the top one handles `Esc`.
/// A `covered` one stays mounted under a step-back dialog without painting.
pub(crate) fn render_modal(
    modal: &OpenModal,
    is_top: bool,
    covered: bool,
    window: &mut Window,
    cx: &mut Context<OverlayLayer>,
) -> AnyElement {
    let tokens = theme::tokens(cx);
    let dialog = &modal.dialog;
    let (scrim_fill, surface_fill, shadow) = if dialog.kind == ModalKind::Sheet {
        (tokens.scrim(), tokens.popup_surface(), None)
    } else if dialog.step_back {
        (
            tokens.step_back_scrim(),
            tokens.step_back_surface(),
            tokens.step_back_shadow(),
        )
    } else {
        (
            tokens.scrim(),
            tokens.dialog_surface(),
            Some(tokens.dialog_shadow()),
        )
    };
    let key = dialog.key.clone();
    let is_locked = dialog.locked.as_ref().is_some_and(|v| v.get());
    let viewport = window.viewport_size();
    let workspace = dialog
        .workspace
        .as_ref()
        .filter(|(expanded, _)| expanded.get())
        .map(|(_, size)| *size);
    let fixed_height = dialog.fixed_height || workspace.is_some();
    let clamped = clamp_dialog_size(
        viewport,
        workspace
            .map(|s| s.width)
            .or(dialog.width)
            .unwrap_or(size::DIALOG_W),
        workspace
            .map(|s| s.height)
            .or_else(|| dialog.live_height.as_ref().map(|height| height.get()))
            .or(dialog.max_height),
    );
    let dialog_w = clamped.width;
    let dialog_max_h = clamped.height;
    let title = gpui::div()
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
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
        .debug_selector(|| "modal-surface".into())
        .role(if dialog.alert {
            Role::AlertDialog
        } else {
            Role::Dialog
        })
        .aria_label(dialog.title.clone())
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .flex()
        .flex_col()
        .border_color(tokens.border)
        .text_role(TextRole::Body)
        .text_color(tokens.ink);
    if is_top {
        surface = surface.key_context(MODAL_CONTEXT).on_action(
            cx.listener(|layer, _: &CloseModal, window, cx| layer.close_top(window, cx)),
        );
    }

    let surface = match dialog.kind {
        ModalKind::Dialog => {
            let specular_top = gpui::div()
                .debug_selector(|| "dialog-top-highlight".into())
                .absolute()
                .top_0()
                .left(radius::DIALOG)
                .right(radius::DIALOG)
                .h(size::HAIRLINE)
                .bg(tokens.dialog_top_highlight());
            let mut base = surface
                .relative()
                .overflow_hidden()
                .bg(surface_fill)
                .w(dialog_w)
                .max_h(dialog_max_h)
                .border_1()
                .rounded(radius::DIALOG)
                .shadow(shadow.map(dialog_shadow).unwrap_or_default())
                .child(specular_top);
            if fixed_height {
                base = base.h(dialog_max_h);
            }
            let fixed_body = |text: Option<gpui::Div>, body: Option<AnyView>| {
                gpui::div()
                    .id("body")
                    .debug_selector(|| "dialog-body".into())
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .children(text.map(|t| gpui::div().px(spacing::XL).pt(spacing::LG).child(t)))
                    .children(body.map(|body| {
                        gpui::div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .child(body)
                    }))
            };
            let bordered_footer = |footer: Option<AnyElement>| {
                footer.map(|footer| {
                    gpui::div()
                        .flex_shrink_0()
                        .px(spacing::XL)
                        .py(spacing::LG)
                        .border_t_1()
                        .border_color(tokens.divider)
                        .child(footer)
                })
            };
            if dialog.merged_header {
                base.child(fixed_body(text, dialog.body.clone()))
                    .children(bordered_footer(footer))
            } else if dialog.closable {
                let close_key = key.clone();
                let layer = cx.entity();
                let body = if fixed_height {
                    fixed_body(text, dialog.body.clone())
                } else {
                    gpui::div()
                        .id("body")
                        .debug_selector(|| "dialog-body".into())
                        .flex()
                        .flex_col()
                        .gap(spacing::LG)
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .p(spacing::XL)
                        .children(text)
                        .children(dialog.body.clone())
                };
                base.child(
                    gpui::div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(spacing::SM)
                        .h(size::DIALOG_HEADER_H)
                        .flex_shrink_0()
                        .pl(spacing::XL)
                        .pr(spacing::MD)
                        .border_b_1()
                        .border_color(tokens.divider)
                        .child(gpui::div().flex_1().min_w_0().child(title))
                        .child(
                            gpui::div().debug_selector(|| "dialog-close".into()).child(
                                IconButton::new("close", IconName::Close, t(keys::common::close))
                                    .disabled(is_locked)
                                    .on_click(move |_, window, cx| {
                                        layer.update(cx, |layer, cx| {
                                            layer.close(&close_key, window, cx)
                                        })
                                    }),
                            ),
                        ),
                )
                .child(body)
                .children(bordered_footer(footer))
            } else {
                base.gap(spacing::LG)
                    .p(spacing::XL)
                    .child(title)
                    .children(text)
                    .children(dialog.body.clone())
                    .children(footer)
            }
        }
        ModalKind::Sheet => {
            let close_key = key.clone();
            let layer = cx.entity();
            surface
                .bg(surface_fill)
                .border_color(tokens.popup_edge())
                .h_full()
                .w(dialog.width.unwrap_or(size::SHEET_W).min(viewport.width))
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
                                .disabled(is_locked)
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
    // Trapped below the top modal too: the element path stays the same, so scroll
    // offsets and focus handles inside survive, and closing the top modal can
    // hand the focus back to the control that opened it.
    let surface = surface.focus_trap("trap", &modal.focus);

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
        .bg(scrim_fill)
        .flex();
    if covered {
        scrim = scrim.invisible();
    }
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
