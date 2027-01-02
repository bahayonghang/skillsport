//! Spinner, ProgressBar and Skeleton.
//!
//! `DESIGN.md` "Motion": a loading indicator exists only while a task is in
//! flight, and nothing repeats while idle. The spinner is the only repeating
//! animation; GPUI skips to the final frame when reduced motion is on.
//! Skeletons are static fixed-height blocks (no shimmer), so lists do not jump
//! when rows arrive.

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
};
use gpui_component::spinner::Spinner as KitSpinner;
use gpui_component::Sizable as _;

use crate::i18n::{keys, t};
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, Tint};

/// A 16 px rotating loader in `accent` (or the given colour).
#[derive(IntoElement, Default)]
pub struct Spinner {
    color: Option<Tint>,
    size: Option<Pixels>,
}

impl Spinner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn color(mut self, color: Tint) -> Self {
        self.color = Some(color);
        self
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = Some(size);
        self
    }
}

impl RenderOnce for Spinner {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or(theme::tokens(cx).accent);
        KitSpinner::new()
            .color(color.into())
            .with_size(self.size.unwrap_or(size::SPINNER))
    }
}

/// Determinate progress, `value` in `0.0..=1.0`. Defaults to a 4 px track, `accent` fill.
#[derive(IntoElement)]
pub struct ProgressBar {
    id: ElementId,
    value: f32,
    label: SharedString,
    height: Pixels,
}

impl ProgressBar {
    /// `label` is the accessible name ("Importing skills").
    pub fn new(id: impl Into<ElementId>, value: f32, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            value: value.clamp(0.0, 1.0),
            label: label.into(),
            height: size::PROGRESS_H,
        }
    }

    /// Override the track height with a theme size token (e.g. `size::PROGRESS_HERO_H`).
    pub fn height(mut self, height: Pixels) -> Self {
        self.height = height;
        self
    }
}

impl RenderOnce for ProgressBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        gpui::div()
            .id(self.id)
            .role(Role::ProgressIndicator)
            .aria_label(self.label)
            .aria_numeric_value(f64::from(self.value * 100.0))
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(100.0)
            .w_full()
            .h(self.height)
            .rounded(radius::PILL)
            .bg(tokens.pressed)
            .overflow_hidden()
            .child(
                gpui::div()
                    .h_full()
                    .w(gpui::relative(self.value))
                    .rounded(radius::PILL)
                    .bg(tokens.accent),
            )
    }
}

/// A static placeholder block. Defaults to the full width of one text line.
#[derive(IntoElement)]
pub struct Skeleton {
    height: Pixels,
    width: Option<gpui::DefiniteLength>,
}

impl Skeleton {
    pub fn new(height: Pixels) -> Self {
        Self {
            height,
            width: None,
        }
    }

    pub fn w(mut self, width: impl Into<gpui::DefiniteLength>) -> Self {
        self.width = Some(width.into());
        self
    }
}

impl RenderOnce for Skeleton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let block = gpui::div()
            .h(self.height)
            .rounded(radius::CHECK)
            .bg(tokens.pressed);
        match self.width {
            Some(width) => block.w(width),
            None => block.w_full(),
        }
    }
}

/// `count` skeleton rows of a fixed-height list (same row height as the
/// loaded list, 1 px dividers), announced once as "Loading...".
pub fn skeleton_rows(
    id: impl Into<ElementId>,
    count: usize,
    row_height: Pixels,
) -> impl IntoElement {
    gpui::div()
        .id(id.into())
        .role(Role::ProgressIndicator)
        .aria_label(t(keys::common::loading))
        .flex()
        .flex_col()
        .w_full()
        .children((0..count).map(move |index| {
            // Alternate widths so the block reads as text, not as a table.
            let width = if index % 2 == 0 { 0.6 } else { 0.4 };
            SkeletonRow {
                height: row_height,
                width,
            }
        }))
}

#[derive(IntoElement)]
struct SkeletonRow {
    height: Pixels,
    width: f32,
}

impl RenderOnce for SkeletonRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        gpui::div()
            .h(self.height)
            .w_full()
            .flex()
            .items_center()
            .gap(spacing::MD)
            .px(spacing::PAGE)
            .border_b_1()
            .border_color(tokens.divider)
            .child(Skeleton::new(size::CHECK).w(size::CHECK))
            .child(Skeleton::new(spacing::MD).w(gpui::relative(self.width)))
    }
}
