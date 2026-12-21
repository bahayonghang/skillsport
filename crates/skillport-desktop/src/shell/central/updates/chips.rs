//! Single-line neutral metadata chip strip for Update Center inventory rows.
//!
//! Renders Repository, Path, URL, and short Hash chips on one non-wrapping row
//! using neutral surface tokens (`tokens.hover` + 1 px `tokens.border`). When
//! horizontal width is tight, chips shrink in order URL -> Path -> Repository
//! while Hash stays fixed; hovering any chip displays its full value in a flat
//! tooltip.

use gpui::{div, App, Div, InteractiveElement as _, ParentElement as _, Styled as _};

use crate::theme;
use crate::theme::tokens::{radius, size, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui;
use crate::views::central::updates::{MetaChip, MetaChipKind};

const TRUNCATION_FLOOR_MIN_CHARS: usize = 12;

fn chip_element_id(kind: MetaChipKind, row_index: usize) -> (&'static str, usize) {
    let prefix = match kind {
        MetaChipKind::Repository => "update-chip-repo",
        MetaChipKind::Path => "update-chip-path",
        MetaChipKind::Url => "update-chip-url",
        MetaChipKind::Hash => "update-chip-hash",
    };
    (prefix, row_index)
}

pub(super) fn meta_chip_strip(row_index: usize, chips: &[MetaChip], cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    let mut strip = div()
        .debug_selector(move || format!("update-row-{row_index}-chips"))
        .flex()
        .flex_row()
        .flex_nowrap()
        .items_center()
        .gap(spacing::XS)
        .w_full()
        .min_w_0()
        .overflow_hidden();

    for chip in chips {
        let value_role = if chip.mono {
            TextRole::Code
        } else {
            TextRole::Meta
        };
        let value_el = if chip.kind == MetaChipKind::Hash {
            div()
                .flex_shrink_0()
                .whitespace_nowrap()
                .text_role(value_role)
                .text_color(tokens.ink)
                .child(chip.value.clone())
        } else {
            div()
                .flex_shrink(1.0)
                .min_w_0()
                .truncate()
                .text_role(value_role)
                .text_color(tokens.ink)
                .child(chip.value.clone())
        };

        let body = div()
            .flex()
            .flex_row()
            .flex_shrink(1.0)
            .items_center()
            .gap(spacing::XS)
            .min_h(size::BADGE_H)
            .px(spacing::SM)
            .rounded(radius::CHECK)
            .border_1()
            .border_color(tokens.border)
            .bg(tokens.hover)
            .min_w_0()
            .max_w_full()
            .overflow_hidden()
            .child(
                div()
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .text_role(TextRole::Meta)
                    .text_color(tokens.muted)
                    .child(chip.label.clone()),
            )
            .child(value_el);

        let selector = format!(
            "update-row-{row_index}-chip-{}",
            chip.kind.selector_suffix()
        );
        let mut host = ui::with_tooltip(
            chip_element_id(chip.kind, row_index),
            chip.tooltip.clone(),
            body,
        )
        .debug_selector(move || selector.clone())
        .flex()
        .flex_row()
        .overflow_hidden();

        if chip.kind == MetaChipKind::Hash {
            host = host.flex_shrink_0();
        } else {
            host = host.min_w_0().flex_shrink(chip.kind.flex_shrink());
            if chip.value.chars().count() > TRUNCATION_FLOOR_MIN_CHARS {
                host = host.min_w(size::UPDATE_CHIP_MIN_W);
            }
        }

        strip = strip.child(host);
    }

    strip
}
