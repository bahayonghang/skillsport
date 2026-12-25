//! EmptyState (`DESIGN.md` "空态 / 加载 / 错误"): one sentence of reason and
//! one executable action, no illustration. The error variant says what
//! happened and offers the retry.

use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
};

use super::icon::{Icon, IconName};
use crate::theme;
use crate::theme::tokens::{size, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};

#[derive(IntoElement)]
pub struct EmptyState {
    id: ElementId,
    title: SharedString,
    description: Option<SharedString>,
    action: Option<AnyElement>,
    error: bool,
}

impl EmptyState {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: None,
            action: None,
            error: false,
        }
    }

    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// The one action (usually a `ui::Button`).
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }

    /// Error state: `danger` glyph, announced as an alert.
    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let (icon, color) = if self.error {
            (IconName::CircleAlert, tokens.danger)
        } else {
            (IconName::Inbox, tokens.muted)
        };
        let mut root = gpui::div()
            .id(self.id)
            .role(if self.error {
                Role::Alert
            } else {
                Role::Status
            })
            .aria_label(self.title.clone());
        if let Some(text) = &self.description {
            root = root.aria_description(text.clone());
        }
        root.flex()
            .flex_col()
            .items_center()
            .gap(spacing::SM)
            .p(spacing::XL)
            .max_w(size::EMPTY_MAX_W)
            .mx_auto()
            .child(
                gpui::div()
                    .text_color(color)
                    .child(Icon::new(icon).size(size::CONTROL_H)),
            )
            .child(
                gpui::div()
                    .text_role(TextRole::Title)
                    .text_color(tokens.ink)
                    .text_center()
                    .child(self.title),
            )
            .children(self.description.map(|text| {
                gpui::div()
                    .text_role(TextRole::Body)
                    .text_color(tokens.muted)
                    .text_center()
                    .child(text)
            }))
            .children(
                self.action
                    .map(|action| gpui::div().pt(spacing::SM).child(action)),
            )
    }
}
