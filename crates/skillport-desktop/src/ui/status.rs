//! StatusChip and Badge (`DESIGN.md` "状态与徽章"): 20 px, `rounded.check`,
//! `meta` text on a wash, always with text so status is never colour-only.

use gpui::{App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Window};

use super::icon::{Icon, IconName};
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, Tint, Tokens};
use crate::theme::typography::{TextRole, TypographyExt as _};

/// Which wash a chip uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Installed / done: `accent-wash` + `accent-text`.
    Success,
    /// Updatable / conflict / pending: `warning-wash` + `warning-text`.
    Warning,
    /// Error: `danger-wash` + `danger`.
    Danger,
    /// Read-only / plugin source / hint: `info-wash` + `info-text`.
    Info,
    /// Skills CLI source: `secondary-wash` + `secondary-text`.
    Secondary,
    /// Counts and neutral labels: `hover` + `muted`.
    Neutral,
}

impl Tone {
    /// (wash, text) in the current chain.
    pub fn colors(self, tokens: &Tokens) -> (Tint, Tint) {
        match self {
            Tone::Success => (tokens.accent_wash, tokens.accent_text),
            Tone::Warning => (tokens.warning_wash, tokens.warning_text),
            Tone::Danger => (tokens.danger_wash, tokens.danger),
            Tone::Info => (tokens.info_wash, tokens.info_text),
            Tone::Secondary => (tokens.secondary_wash, tokens.secondary_text),
            Tone::Neutral => (tokens.hover, tokens.muted),
        }
    }

    /// The default glyph, so a chip never relies on colour alone.
    pub fn icon(self) -> Option<IconName> {
        match self {
            Tone::Success => Some(IconName::CircleCheck),
            Tone::Warning => Some(IconName::TriangleAlert),
            Tone::Danger => Some(IconName::CircleX),
            Tone::Info => Some(IconName::Info),
            Tone::Secondary | Tone::Neutral => None,
        }
    }
}

/// Icon + text status chip.
#[derive(IntoElement)]
pub struct StatusChip {
    tone: Tone,
    label: SharedString,
    icon: Option<IconName>,
}

impl StatusChip {
    pub fn new(tone: Tone, label: impl Into<SharedString>) -> Self {
        Self {
            tone,
            label: label.into(),
            icon: tone.icon(),
        }
    }

    pub fn icon(mut self, icon: Option<IconName>) -> Self {
        self.icon = icon;
        self
    }
}

impl RenderOnce for StatusChip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (wash, text) = self.tone.colors(&theme::tokens(cx));
        gpui::div()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(spacing::XS)
            .h(size::BADGE_H)
            .px(spacing::SM)
            .rounded(radius::CHECK)
            .bg(wash)
            .text_color(text)
            .text_role(TextRole::Meta)
            .whitespace_nowrap()
            .children(
                self.icon
                    .map(|icon| Icon::new(icon).size(size::CHECK_GLYPH)),
            )
            .child(self.label)
    }
}

/// A neutral pill for counts ("+3", "12").
#[derive(IntoElement)]
pub struct Badge {
    label: SharedString,
    tone: Tone,
}

impl Badge {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            tone: Tone::Neutral,
        }
    }

    pub fn count(count: usize) -> Self {
        Self::new(count.to_string())
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
}

impl RenderOnce for Badge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (wash, text) = self.tone.colors(&theme::tokens(cx));
        gpui::div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .h(size::BADGE_H)
            .min_w(size::BADGE_H)
            .px(spacing::SM)
            .rounded(radius::PILL)
            .bg(wash)
            .text_color(text)
            .text_role(TextRole::Meta)
            .child(self.label)
    }
}
