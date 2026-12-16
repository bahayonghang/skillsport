//! Key caps for one shortcut combo (1.x `ShortcutsSheet` `KeyCombo`): each
//! key on a small `meta` cap with a hairline. The caps are decoration; the
//! owning row announces the combo (`aria_keyshortcuts`, e.g. "Ctrl+K").

use gpui::{App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Window};

use crate::theme;
use crate::theme::tokens::{palette as geo, radius, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};

#[derive(IntoElement)]
pub struct Keycaps {
    tokens: Vec<SharedString>,
}

impl Keycaps {
    /// `tokens` are the display caps, for example `["Ctrl", "K"]`.
    pub fn new(tokens: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        Self {
            tokens: tokens.into_iter().map(Into::into).collect(),
        }
    }
}

impl RenderOnce for Keycaps {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        gpui::div()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(geo::KEYCAP_GAP)
            .children(self.tokens.into_iter().map(|token| {
                gpui::div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(geo::KEYCAP_H)
                    .min_w(geo::KEYCAP_MIN_W)
                    .px(spacing::XS)
                    .rounded(radius::CHECK)
                    .border_1()
                    .border_color(tokens.border)
                    .bg(tokens.card_bg)
                    .text_role(TextRole::Meta)
                    .text_color(tokens.muted)
                    .child(token)
            }))
    }
}
