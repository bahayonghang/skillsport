//! Quiet single-line metadata of an Update Center inventory row.
//!
//! Renders the values only, in muted text separated by spacing: Repository,
//! Path, the URL of an unresolved repository, and the short Hash. When
//! horizontal width is tight, segments shrink in order URL -> Path ->
//! Repository while Hash stays fixed. Hovering a segment shows its full value
//! in a flat tooltip; its accessible name adds the field name.

use gpui::{
    div, App, Div, InteractiveElement as _, ParentElement as _, Role,
    StatefulInteractiveElement as _, Styled as _,
};

use crate::theme;
use crate::theme::tokens::{size, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui;
use crate::views::central::updates::{MetaChip, MetaChipKind};

/// Longer values are wider than `UPDATE_CHIP_MIN_W`, so the floor never adds empty space.
const TRUNCATION_FLOOR_MIN_CHARS: usize = 20;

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
        .gap(spacing::MD)
        .w_full()
        .min_w_0()
        .overflow_hidden();

    for chip in chips {
        let value = div()
            .whitespace_nowrap()
            .text_role(if chip.mono {
                TextRole::Code
            } else {
                TextRole::Meta
            })
            .text_color(tokens.muted)
            .child(chip.value.clone());
        let value = if chip.kind == MetaChipKind::Hash {
            value.flex_shrink_0()
        } else {
            value.flex_shrink(1.0).min_w_0().truncate()
        };

        let selector = format!(
            "update-row-{row_index}-chip-{}",
            chip.kind.selector_suffix()
        );
        let mut host = ui::with_tooltip(
            chip_element_id(chip.kind, row_index),
            chip.tooltip.clone(),
            value,
        )
        .debug_selector(move || selector.clone())
        .role(Role::Group)
        .aria_label(chip.accessible_name.clone())
        .flex()
        .flex_row()
        .items_center()
        .min_h(size::BADGE_H)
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
