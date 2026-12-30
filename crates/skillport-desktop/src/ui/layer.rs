//! The overlay layer: one gpui-base `RootPlugin` per window that draws the
//! dialog stack and the toast stack above the page.
//!
//! Pages never hold overlay views; they call [`Dialog::open`](super::Dialog)
//! or [`Toast::push`](super::Toast) with the window. Opening a modal saves the
//! focused handle and moves focus into the modal; closing it (button, `Esc`,
//! dismissible scrim) gives focus back. A modal whose focused control goes away
//! takes the focus itself.

use std::cell::Cell;
use std::time::Duration;

use gpui::{
    actions, App, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, KeyBinding,
    ParentElement as _, Pixels, Render, SharedString, Styled as _, Task, Window,
};
use gpui_base::{Root, RootPlugin};

use super::dialog::{render_modal, Dialog};
use super::glass::{self, Glass, GlassStats};
use super::toast::{render_toasts, Toast};

actions!(ui_modal, [CloseModal]);

pub(crate) const MODAL_CONTEXT: &str = "UiModal";

/// How many toasts are visible at once; the oldest goes first.
pub const MAX_TOASTS: usize = 3;

pub(crate) fn init(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", CloseModal, Some(MODAL_CONTEXT))]);
    Root::register_plugin::<OverlayLayer>(cx, |window, cx| {
        cx.on_focus_lost(window, OverlayLayer::keep_focus).detach();
        let layer = cx.weak_entity();
        window
            .observe_window_visibility(move |_, window, cx| {
                let _ = layer.update(cx, |layer, cx| {
                    if layer.glass.active {
                        layer.glass.visibility_changed(window);
                        cx.notify();
                    }
                });
            })
            .detach();
        let layer = OverlayLayer::default();
        #[cfg(windows)]
        if let Some(source) = crate::platform::scene::source(window) {
            source.attach(window, &layer.glass.stats);
        }
        layer
    });
}

/// One open dialog.
pub(crate) struct OpenModal {
    pub instance: usize,
    _guard: gpui::Subscription,
    pub dialog: Dialog,
    pub focus: FocusHandle,
    /// Focus to give back on close (`None` when nothing was focused).
    pub restore: Option<FocusHandle>,
}

/// One visible toast.
pub(crate) struct OpenToast {
    pub id: u64,
    pub toast: Toast,
    _timer: Option<Task<()>>,
}

#[derive(Default)]
pub struct OverlayLayer {
    pub(super) glass: Glass,
    pub(super) hover: super::tooltip::HoverOwner,
    pub(crate) modals: Vec<OpenModal>,
    next_modal: usize,
    workspace_focus: Option<FocusHandle>,
    pending_restore: Option<FocusHandle>,
    pub(crate) toasts: Vec<OpenToast>,
    next_toast: u64,
    toast_bottom_offset: Cell<Pixels>,
}

impl OverlayLayer {
    /// The layer of `window`; `None` when the window has no gpui-base `Root`
    /// or `ui::init` did not run before it opened.
    pub fn of(window: &Window, cx: &App) -> Option<Entity<OverlayLayer>> {
        window
            .root::<Root>()
            .flatten()
            .and_then(|root| root.read(cx).plugin::<OverlayLayer>())
    }

    pub(crate) fn blocking(window: &Window, cx: &App) -> bool {
        Self::of(window, cx).is_some_and(|layer| !layer.read(cx).modals.is_empty())
    }

    /// 新目标开始加载前即撤销旧场景，不能等下一次布局才拒收旧结果。
    pub(crate) fn target_changed(window: &mut Window, cx: &mut App) {
        with_layer(window, cx, |layer, window, cx| {
            if layer.glass.active {
                layer.glass.changed(true, window);
                cx.notify();
            }
        });
    }

    pub(crate) fn bind_workspace(focus: FocusHandle, window: &mut Window, cx: &mut App) {
        with_layer(window, cx, |layer, window, cx| {
            // 被覆盖的页面仍可能在异步完成时主动请求焦点。
            cx.on_focus_in(&focus, window, Self::keep_focus).detach();
            layer.workspace_focus = Some(focus);
        });
    }

    pub(super) fn accepts(&self, instance: usize) -> bool {
        self.modals.last().is_some_and(|top| {
            top.instance == instance && !top.dialog.locked.as_ref().is_some_and(|lock| lock.get())
        })
    }

    /// Read-only in-memory measurements, scoped to this window.
    pub fn glass_stats(&self, window: &Window) -> GlassStats {
        self.glass.stats(window)
    }

    fn stack_changed(&mut self, window: &mut Window) {
        self.hover.invalidate();
        self.glass.changed(!self.modals.is_empty(), window);
    }

    /// Ids of the open modals, bottom to top.
    pub fn modal_ids(&self) -> Vec<SharedString> {
        self.modals
            .iter()
            .map(|modal| modal.dialog.key.clone())
            .collect()
    }

    /// Whether the open modal with `key` is currently locked by `Dialog::lock_while`.
    pub(crate) fn is_locked(&self, key: &str) -> bool {
        self.modals
            .iter()
            .find(|modal| modal.dialog.key == key)
            .is_some_and(|modal| modal.dialog.locked.as_ref().is_some_and(|v| v.get()))
    }

    /// Messages of the visible toasts, oldest first.
    pub fn toast_messages(&self) -> Vec<SharedString> {
        self.toasts
            .iter()
            .map(|open| open.toast.message.clone())
            .collect()
    }

    pub(crate) fn open(&mut self, dialog: Dialog, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.modals.iter().position(|m| m.dialog.key == dialog.key);
        if index.is_some() && self.is_locked(&dialog.key) {
            return;
        }
        self.next_modal += 1;
        let instance = self.next_modal;
        let focus = cx.focus_handle();
        let guard = cx.on_focus_in(&focus, window, move |layer, window, cx| {
            if layer
                .modals
                .last()
                .is_some_and(|top| top.instance != instance)
            {
                layer.keep_focus(window, cx);
            }
        });
        self.pending_restore = None;
        let mut modal = OpenModal {
            instance,
            _guard: guard,
            dialog,
            focus,
            restore: None,
        };
        if let Some(index) = index {
            // 替换只更新这一层，不能把它自己的旧控件当成返回目标。
            modal.restore = self.modals[index].restore.take();
            if let Some(child) = self.modals.get_mut(index + 1) {
                child.restore = Some(modal.focus.clone());
            } else {
                modal.focus.focus(window, cx);
            }
            self.modals[index] = modal;
        } else {
            modal.restore = window.focused(cx);
            modal.focus.focus(window, cx);
            self.modals.push(modal);
        }
        self.stack_changed(window);
        cx.notify();
    }

    pub(super) fn close(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<super::dialog::WindowHandler> {
        let index = self.modals.iter().position(|m| m.dialog.key == key)?;
        if self.modals[index]
            .dialog
            .locked
            .as_ref()
            .is_some_and(|v| v.get())
        {
            return None;
        }
        let modal = self.modals.remove(index);
        self.stack_changed(window);
        if let Some(child) = self.modals.get_mut(index) {
            // 中间层先结束时只接续返回链，不碰正在输入的栈顶。
            child.restore = modal.restore;
        } else {
            self.pending_restore = modal.restore.filter(|restore| {
                if restore.is_rendered(window) {
                    restore.focus(window, cx);
                    false
                } else {
                    // 敏感字段在被覆盖时没有命中树；父窗恢复绘制后才能判断是否仍然存在。
                    true
                }
            });
            if let Some(scope) = self.focus_scope() {
                if !scope.contains_focused(window, cx) {
                    scope.focus(window, cx);
                }
            }
        }
        cx.notify();
        modal.dialog.on_close
    }

    fn focus_scope(&self) -> Option<&FocusHandle> {
        self.modals
            .last()
            .map(|top| &top.focus)
            .or(self.workspace_focus.as_ref())
    }

    /// The focused control went away, for example because a dialog reloaded after
    /// the dialog above it saved. Without focus the modal would miss `Esc`.
    fn keep_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.modals.last() else {
            return;
        };
        top.focus.focus(window, cx);
        // GPUI does not redraw for focus moved by a focus-lost listener.
        window.defer(cx, |window, _| window.refresh());
    }

    pub(crate) fn push_toast(&mut self, toast: Toast, cx: &mut Context<Self>) -> u64 {
        let id = self.next_toast;
        self.next_toast += 1;
        let timer = toast
            .duration()
            .map(|duration| Self::expire(id, duration, cx));
        self.toasts.push(OpenToast {
            id,
            toast,
            _timer: timer,
        });
        while self.toasts.len() > MAX_TOASTS {
            self.toasts.remove(0);
        }
        cx.notify();
        id
    }

    pub(crate) fn dismiss_toast(&mut self, id: u64, cx: &mut Context<Self>) {
        self.toasts.retain(|open| open.id != id);
        cx.notify();
    }

    fn expire(id: u64, duration: Duration, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(duration).await;
            this.update(cx, |layer, cx| layer.dismiss_toast(id, cx))
                .ok();
        })
    }
}

impl Render for OverlayLayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(restore) = self.pending_restore.take() {
            let scope = self.focus_scope().cloned();
            let current = window.focused(cx);
            window.defer(cx, move |window, cx| {
                if window.focused(cx) != current
                    || scope.as_ref().is_some_and(|s| !s.is_focused(window))
                {
                    return;
                }
                if restore.is_rendered(window) {
                    restore.focus(window, cx);
                } else if scope.is_none() {
                    window.focus_next(cx);
                }
            });
        }
        let top = self.modals.len().saturating_sub(1);
        let mut modals = Vec::with_capacity(self.modals.len() + 1);
        let mut glass_ready = false;
        for (index, modal) in self.modals.iter().enumerate() {
            if index == top {
                modals.extend(self.glass.render(self.modals.len(), window, cx));
                glass_ready = self.glass.is_ready();
            }
            let element = render_modal(modal, index == top, glass_ready, window, cx);
            modals.push(if index == top {
                element
            } else {
                glass::parent(element)
            });
        }
        let toast_offset = if self.modals.is_empty() {
            self.toast_bottom_offset.get()
        } else {
            Pixels::ZERO
        };
        gpui::div()
            .id("ui-overlay")
            .relative()
            .size_full()
            .children(modals)
            .children(render_toasts(&self.toasts, toast_offset, cx))
            .children(self.hover.track())
    }
}

impl RootPlugin for OverlayLayer {
    fn has_open_layers(&self, _: &App) -> bool {
        !self.modals.is_empty() || !self.toasts.is_empty() || self.pending_restore.is_some()
    }
}

/// Lift bottom-right toasts above an active bottom-anchored floating bar
/// (such as the Central floating bulk dock). Safe to call from both render
/// paths and event handlers; notifies the overlay only when toasts are live.
pub fn set_toast_bottom_offset(offset: Pixels, window: &mut Window, cx: &mut App) {
    let offset = offset.max(Pixels::ZERO);
    let Some(layer) = OverlayLayer::of(window, cx) else {
        return;
    };
    let (changed, has_toasts) = {
        let state = layer.read(cx);
        let prev = state.toast_bottom_offset.replace(offset);
        (prev != offset, !state.toasts.is_empty())
    };
    if changed && has_toasts {
        layer.update(cx, |_, cx| cx.notify());
    }
}

/// Run `f` on the window's overlay layer; logs and does nothing when the
/// window has none (it was opened without `gpui_kit::open_window` / `Root`).
pub(crate) fn with_layer(
    window: &mut Window,
    cx: &mut App,
    f: impl FnOnce(&mut OverlayLayer, &mut Window, &mut Context<OverlayLayer>),
) {
    match OverlayLayer::of(window, cx) {
        Some(layer) => layer.update(cx, |layer, cx| f(layer, window, cx)),
        None => tracing::warn!(
            code = "ui_overlay_layer_missing",
            "Window has no overlay layer; call ui::init before opening windows"
        ),
    }
}
