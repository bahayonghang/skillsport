//! Responsive layout math for the Skill Audit workbench (SA-04).
//!
//! Pure calculations driven solely by available width and [`FontScale`],
//! reusing `Usage`'s split breakpoint (`>= 940 px`) and aside clamping
//! (`28%`, `360..=520 px`).

use gpui::Pixels;

use crate::theme::{
    tokens::{size, skill_audit as geo, spacing},
    typography::{FontScale, TextRole},
};

/// Content width inside the page after subtracting horizontal page padding.
pub fn content_w(page_w: Pixels) -> Pixels {
    (page_w - spacing::PAGE * 2.).max(Pixels::ZERO)
}

/// Whether the workbench has room for the wide list + inspector split pane.
pub fn is_split(content_w: Pixels) -> bool {
    content_w >= geo::SPLIT_MIN_W
}

/// Width of the inspector column when wide split mode is active.
pub fn aside_w(content_w: Pixels) -> Pixels {
    if is_split(content_w) {
        (content_w * geo::ASIDE_SHARE)
            .clamp(geo::ASIDE_MIN_W, geo::ASIDE_MAX_W)
            .round()
    } else {
        content_w
    }
}

/// Horizontal padding + 1 px borders on both sides of a card.
pub fn card_edges() -> Pixels {
    (spacing::LG + size::HAIRLINE) * 2.
}

/// Inner width available to the Skill Audit table inside its card.
pub fn list_w(content_w: Pixels) -> Pixels {
    let aside = if is_split(content_w) {
        aside_w(content_w) + spacing::XL
    } else {
        Pixels::ZERO
    };
    (content_w - size::HAIRLINE - aside - card_edges()).max(Pixels::ZERO)
}

/// Line height of `role` at `scale`.
pub fn line_h(role: TextRole, scale: FontScale) -> Pixels {
    role.size_at(scale) * role.line_height()
}

/// Height of one table row: grows smoothly with font scale, floored at `size::LIST_ROW`.
pub fn row_h(scale: FontScale) -> Pixels {
    (line_h(TextRole::Body, scale) + spacing::LG).max(size::LIST_ROW)
}

/// Width of a table cell whose text needs `text_w` at 100% scale.
pub fn cell_w(text_w: Pixels, scale: FontScale) -> Pixels {
    text_w * scale.factor() + spacing::SM * 2.
}

/// Keep the columns that fit in `width`, dropping `spare` columns in order.
/// Columns not listed in `spare` are always preserved.
pub fn fit_columns<C: Copy + PartialEq>(
    width: Pixels,
    columns: &[(C, Pixels)],
    spare: &[C],
    scale: FontScale,
) -> Vec<C> {
    let mut shown = columns.to_vec();
    for drop_col in spare {
        let taken = shown.iter().fold(Pixels::ZERO, |sum, &(_, text_w)| {
            sum + cell_w(text_w, scale)
        });
        if taken <= width {
            break;
        }
        shown.retain(|(col, _)| col != drop_col);
    }
    shown.into_iter().map(|(col, _)| col).collect()
}
