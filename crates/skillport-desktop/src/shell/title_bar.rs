//! 40 px self-drawn title bar (DESIGN.md "App Shell"): sidebar toggle
//! (`Ctrl+B`), app identity, target switcher, the centred command palette
//! trigger (`Ctrl+K`, W1-08) between free drag spaces, light / dark
//! toggle and the 46 x 32 px caption buttons with a drag strip under them.
//!
//! Never wrap this in `.cached(..)`: GPUI's `reuse_prepaint` / `reuse_paint`
//! do not replay `window_control_hitboxes`, so a cached title bar stops
//! answering `WM_NCHITTEST` with caption codes (no drag, no Snap Layouts).
//!
//! Interactive controls are siblings of the drag areas, never inside one:
//! `HTCAPTION` would swallow their clicks.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, Entity, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    Styled as _, Window, WindowControlArea,
};

use super::shortcuts::{format_combo, ShortcutPlatform};
use super::target_switcher::TargetSwitcher;
use crate::i18n::{keys, t};
use crate::models::appearance::ThemePreference;
use crate::models::settings::SettingsModel;
use crate::models::target::TargetModel;
use crate::theme;
use crate::theme::tokens::{palette as geo, size, spacing, Mode};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{Button, Icon, IconButton, IconName, Keycaps, KubaiIcon};

type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct TitleBar {
    sidebar_expanded: bool,
    on_toggle_sidebar: Option<Handler>,
    on_search: Option<Handler>,
    update: Option<(gpui::SharedString, Handler)>,
    target: Option<Entity<TargetModel>>,
}

impl TitleBar {
    pub fn new(
        sidebar_expanded: bool,
        target: Entity<TargetModel>,
        on_toggle_sidebar: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            sidebar_expanded,
            on_toggle_sidebar: Some(Rc::new(on_toggle_sidebar)),
            on_search: None,
            update: None,
            target: Some(target),
        }
    }

    /// Identity, theme toggle and captions only (the debug gallery window).
    pub fn bare() -> Self {
        Self {
            sidebar_expanded: false,
            on_toggle_sidebar: None,
            on_search: None,
            update: None,
            target: None,
        }
    }

    /// The centred search trigger (`Ctrl+K`, W1-08) opening the command
    /// palette.
    pub fn on_search(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_search = Some(Rc::new(handler));
        self
    }

    pub fn on_update(
        mut self,
        label: Option<gpui::SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        if let Some(label) = label {
            self.update = Some((label, Rc::new(handler)));
        }
        self
    }
}

/// The field-like command palette trigger: icon and `muted` hint (DESIGN.md
/// "App Shell"), `Ctrl K` caps at the right edge.
fn search_trigger(on_search: Handler, blocked: bool, cx: &App) -> impl IntoElement {
    let caps = format_combo("ctrl-k", ShortcutPlatform::current());
    let hint = gpui::div()
        .flex()
        .flex_row()
        .items_center()
        .gap(spacing::SM)
        .min_w_0()
        .overflow_hidden()
        .text_color(theme::tokens(cx).muted)
        .child(Icon::new(KubaiIcon::Search).size(size::ICON))
        .child(
            gpui::div()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child(t(keys::palette::trigger)),
        );
    gpui::div()
        .debug_selector(|| "title-search".into())
        .flex()
        .min_w_0()
        .w(geo::TRIGGER_W)
        .child(
            Button::new("title-search", "")
                .disabled(blocked)
                .accessible_name(t(keys::palette::trigger))
                .leading(hint)
                .trailing(Keycaps::new(caps.tokens))
                .full_width()
                .on_click(move |event, window, cx| on_search(event, window, cx)),
        )
}

fn caption(
    id: &'static str,
    icon: IconName,
    area: WindowControlArea,
    is_close: bool,
    cx: &App,
) -> impl IntoElement {
    let tokens = theme::tokens(cx);
    let hover = if is_close {
        tokens.danger
    } else {
        tokens.hover
    };
    gpui::div()
        .id(id)
        .w(size::CAPTION_W)
        .h(size::CAPTION_H)
        .flex()
        .items_center()
        .justify_center()
        .text_color(tokens.ink)
        .hover(move |style| style.bg(hover))
        .window_control_area(area)
        .child(Icon::new(icon).size(size::CAPTION_ICON))
}

fn drag_area(id: &'static str) -> gpui::Stateful<gpui::Div> {
    gpui::div()
        .id(id)
        .h_full()
        .window_control_area(WindowControlArea::Drag)
}

/// The title button and command palette describe the same next theme.
pub(super) fn theme_toggle(cx: &App) -> (KubaiIcon, gpui::SharedString, ThemePreference) {
    match cx.global::<theme::Appearance>().mode {
        Mode::Dark => (
            KubaiIcon::Sun,
            t(keys::sidebar::themeToggleLight),
            ThemePreference::Light,
        ),
        Mode::Light => (
            KubaiIcon::Moon,
            t(keys::sidebar::themeToggleDark),
            ThemePreference::Dark,
        ),
    }
}

impl RenderOnce for TitleBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let blocked = crate::ui::OverlayLayer::blocking(window, cx);
        let maximize_icon = if window.is_maximized() {
            IconName::WindowRestore
        } else {
            IconName::WindowMaximize
        };
        let (theme_icon, theme_label, next_theme) = theme_toggle(cx);
        let (toggle_icon, toggle_label) = if self.sidebar_expanded {
            (KubaiIcon::PanelLeftClose, t(keys::sidebar::collapseSidebar))
        } else {
            (KubaiIcon::PanelLeftOpen, t(keys::sidebar::expandSidebar))
        };
        let expanded = self.sidebar_expanded;
        let toggle = self.on_toggle_sidebar.map(|on_toggle| {
            gpui::div()
                .debug_selector(|| "title-sidebar-toggle".into())
                .flex_shrink_0()
                .pl(spacing::SM)
                .child(
                    IconButton::new("title-sidebar-toggle", toggle_icon, toggle_label)
                        .disabled(blocked)
                        .expanded(expanded)
                        .on_click(move |event, window, cx| on_toggle(event, window, cx)),
                )
        });
        let identity_pad = if toggle.is_some() {
            spacing::SM
        } else {
            spacing::LG
        };

        gpui::div()
            .id("title-bar")
            .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                if blocked {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .h(size::TITLE_BAR)
            .w_full()
            .children(toggle)
            .child(
                drag_area("title-bar-identity")
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .pl(identity_pad)
                    .pr(spacing::SM)
                    .text_role(TextRole::Body)
                    .semibold()
                    .child(t(keys::app::name)),
            )
            .children(
                self.target
                    .map(|target| gpui::div().min_w_0().child(TargetSwitcher::new(target))),
            )
            .child(
                drag_area("title-bar-drag")
                    .flex_1()
                    .min_w(size::TITLE_DRAG_MIN_W),
            )
            // Free drag space stays on both sides of the trigger.
            .children(
                self.on_search
                    .map(|on_search| {
                        [
                            search_trigger(on_search, blocked, cx).into_any_element(),
                            drag_area("title-bar-drag-end")
                                .flex_1()
                                .min_w(size::TITLE_DRAG_MIN_W)
                                .into_any_element(),
                        ]
                    })
                    .into_iter()
                    .flatten(),
            )
            .children(self.update.map(|(label, on_click)| {
                let hint = if window.viewport_size().width >= size::WINDOW_W {
                    Button::new("title-update", t(keys::settingsPage::about::updates))
                        .disabled(blocked)
                        .icon(KubaiIcon::ArrowUp)
                        .accessible_name(label)
                        .on_click(move |event, window, cx| on_click(event, window, cx))
                        .into_any_element()
                } else {
                    IconButton::new("title-update", KubaiIcon::Bell, label)
                        .disabled(blocked)
                        .on_click(move |event, window, cx| on_click(event, window, cx))
                        .into_any_element()
                };
                gpui::div()
                    .debug_selector(|| "title-update".into())
                    .flex_shrink_0()
                    .pr(spacing::XS)
                    .child(hint)
            }))
            .child(
                gpui::div().flex_shrink_0().pr(spacing::XS).child(
                    IconButton::new("title-theme-toggle", theme_icon, theme_label)
                        .disabled(blocked)
                        .on_click(move |_, _, cx| SettingsModel::set_theme(next_theme, cx)),
                ),
            )
            .child(
                gpui::div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .h_full()
                    .child(
                        gpui::div()
                            .flex()
                            .flex_row()
                            .child(caption(
                                "caption-min",
                                IconName::WindowMinimize,
                                WindowControlArea::Min,
                                false,
                                cx,
                            ))
                            .child(caption(
                                "caption-max",
                                maximize_icon,
                                WindowControlArea::Max,
                                false,
                                cx,
                            ))
                            .child(caption(
                                "caption-close",
                                IconName::WindowClose,
                                WindowControlArea::Close,
                                true,
                                cx,
                            )),
                    )
                    // Continuous drag strip under the caption buttons.
                    .child(drag_area("title-bar-drag-strip").flex_1().w_full()),
            )
    }
}
