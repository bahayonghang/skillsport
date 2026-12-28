//! Toast: a high-coverage notice in the bottom-right corner (spec §4.5).
//!
//! Every toast carries a status icon and text, never colour alone. Success
//! and info expire after 4 s, warning and error after 8 s; a persistent toast
//! (gallery) stays until closed. At most [`MAX_TOASTS`](super::MAX_TOASTS) are shown.

use std::time::Duration;

use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window,
};

use super::button::IconButton;
use super::icon::{Icon, IconName};
use super::layer::{with_layer, OpenToast, OverlayLayer};
use super::status::Tone;
use crate::i18n::{keys, t};
use crate::theme;
use crate::theme::tokens::{radius, size, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Info,
    Warning,
    Error,
}

impl ToastKind {
    fn tone(self) -> Tone {
        match self {
            ToastKind::Success => Tone::Success,
            ToastKind::Info => Tone::Info,
            ToastKind::Warning => Tone::Warning,
            ToastKind::Error => Tone::Danger,
        }
    }

    /// Auto-dismiss delay.
    pub fn duration(self) -> Duration {
        match self {
            ToastKind::Success | ToastKind::Info => Duration::from_secs(4),
            ToastKind::Warning | ToastKind::Error => Duration::from_secs(8),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub kind: ToastKind,
    /// Already localized. Backend failures go through
    /// `i18n::format_backend_error` first; never `error.to_string()`.
    pub message: SharedString,
    pub persistent: bool,
}

impl Toast {
    pub fn new(kind: ToastKind, message: impl Into<SharedString>) -> Self {
        Self {
            kind,
            message: message.into(),
            persistent: false,
        }
    }

    pub fn success(message: impl Into<SharedString>) -> Self {
        Self::new(ToastKind::Success, message)
    }

    pub fn info(message: impl Into<SharedString>) -> Self {
        Self::new(ToastKind::Info, message)
    }

    pub fn warning(message: impl Into<SharedString>) -> Self {
        Self::new(ToastKind::Warning, message)
    }

    pub fn error(message: impl Into<SharedString>) -> Self {
        Self::new(ToastKind::Error, message)
    }

    /// Stay until closed (gallery screenshots).
    pub fn persistent(mut self) -> Self {
        self.persistent = true;
        self
    }

    pub(crate) fn duration(&self) -> Option<Duration> {
        (!self.persistent).then(|| self.kind.duration())
    }

    /// Show the toast in `window`'s overlay layer.
    pub fn push(self, window: &mut Window, cx: &mut App) {
        with_layer(window, cx, |layer, _, cx| {
            layer.push_toast(self, cx);
        });
    }
}

/// The toast stack, newest at the bottom.
pub(crate) fn render_toasts(
    toasts: &[OpenToast],
    bottom_offset: gpui::Pixels,
    cx: &mut Context<OverlayLayer>,
) -> Option<AnyElement> {
    if toasts.is_empty() {
        return None;
    }
    let tokens = theme::tokens(cx);
    let cards = toasts.iter().map(|open| {
        let id = open.id;
        let tone = open.toast.kind.tone();
        let (_, accent) = tone.colors(&tokens);
        let layer = cx.entity();
        let is_error = open.toast.kind == ToastKind::Error;
        gpui::div()
            .id(("toast", id as usize))
            .debug_selector(|| "toast".into())
            .role(if is_error { Role::Alert } else { Role::Status })
            .aria_label(open.toast.message.clone())
            .occlude()
            // 关闭通知仍触发点击，但不要把键盘焦点从正在编辑的控件移走。
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .flex()
            .flex_row()
            .items_start()
            .gap(spacing::SM)
            .w(size::TOAST_W)
            .p(spacing::MD)
            .bg(tokens.notice_surface())
            .border_1()
            .border_color(tokens.popup_edge())
            .rounded(radius::CARD)
            .shadow_none()
            .child(
                gpui::div()
                    .flex_shrink_0()
                    .pt(spacing::XS)
                    .text_color(accent)
                    .children(tone.icon().map(|icon| Icon::new(icon).size(size::ICON))),
            )
            .child(
                gpui::div()
                    .flex_1()
                    .min_w_0()
                    .pt(spacing::XS)
                    .text_role(TextRole::Body)
                    .text_color(tokens.ink)
                    .child(open.toast.message.clone()),
            )
            .child(
                IconButton::new("close", IconName::Close, t(keys::ui::closeNotification)).on_click(
                    move |_, _, cx| layer.update(cx, |layer, cx| layer.dismiss_toast(id, cx)),
                ),
            )
    });
    Some(
        gpui::div()
            .id("ui-toasts")
            .role(Role::Group)
            .aria_label(t(keys::ui::notifications))
            .absolute()
            .bottom(bottom_offset)
            .right_0()
            .p(spacing::LG)
            .flex()
            .flex_col()
            .gap(spacing::SM)
            .children(cards)
            .into_any_element(),
    )
}
