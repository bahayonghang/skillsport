//! How the page divides the room it has. Everything follows from its width and
//! the text size, so it is known before anything is laid out.

use crate::theme::{
    tokens::{size, spacing, usage as geo},
    typography::{FontScale, TextRole},
};
use gpui::{point, Pixels, Point};

/// What the page padding leaves of a page that is `page_w` wide. The limits
/// below are about this width.
pub fn content_w(page_w: Pixels) -> Pixels {
    page_w - spacing::PAGE * 2.
}

/// Whether there is room for a column beside the list.
pub fn is_split(content_w: Pixels) -> bool {
    content_w >= geo::SPLIT_MIN_W
}

/// Whether what takes the list's place is wide enough for two parts next to
/// each other, both at least as wide as the column.
pub fn is_paired(content_w: Pixels) -> bool {
    !is_split(content_w) && content_w >= geo::ASIDE_MIN_W * 2. + spacing::XL
}

/// The width of a card with a heatmap: that of the column, or half of the
/// list's place. Below each other the cards span the page, but the heatmap is
/// no larger than in the widest column. Whole pixels where it is a share of
/// the page, so that the heatmap is drawn sharp.
pub fn aside_w(content_w: Pixels) -> Pixels {
    if is_split(content_w) {
        (content_w * geo::ASIDE_SHARE)
            .clamp(geo::ASIDE_MIN_W, geo::ASIDE_MAX_W)
            .round()
    } else if is_paired(content_w) {
        ((content_w - spacing::XL) / 2.).floor()
    } else {
        content_w.min(geo::ASIDE_MAX_W)
    }
}

/// The padding of a card and the line around it, on both sides together.
pub fn card_edges() -> Pixels {
    (spacing::LG + size::HAIRLINE) * 2.
}

/// The width the card of a list has for it.
pub fn list_w(content_w: Pixels) -> Pixels {
    let column = if is_split(content_w) {
        aside_w(content_w) + spacing::XL
    } else {
        Pixels::ZERO
    };
    // The workspace starts with a line.
    content_w - size::HAIRLINE - column - card_edges()
}

/// The height of a line of `role`.
pub fn line_h(role: TextRole, scale: FontScale) -> Pixels {
    role.size_at(scale) * role.line_height()
}

/// The height of a row of a list: one line of text or a button.
pub fn row_h(scale: FontScale) -> Pixels {
    (line_h(TextRole::Body, scale) + spacing::LG).max(size::LIST_ROW)
}

/// The height of a recent call: two lines and their padding.
pub fn call_h(scale: FontScale) -> Pixels {
    let lines = line_h(TextRole::Body, scale) + line_h(TextRole::Meta, scale);
    (lines + spacing::SM + size::HAIRLINE).ceil()
}

/// The least height of the heatmap and the recent calls together: all of the
/// one, and [`geo::RECENT_MIN_ROWS`] of the others.
pub fn aside_min_h(content_w: Pixels, scale: FontScale) -> Pixels {
    let title = card_edges() + line_h(TextRole::Title, scale) + spacing::MD;
    let heatmap = title + heat_h(aside_w(content_w) - card_edges(), scale);
    let calls = title + call_h(scale) * geo::RECENT_MIN_ROWS;
    if is_paired(content_w) {
        heatmap.max(calls)
    } else {
        heatmap + spacing::XL + calls
    }
}

/// The width of a table cell whose text needs `text_w` at 100 % text size.
pub fn cell_w(text_w: Pixels, scale: FontScale) -> Pixels {
    text_w * scale.factor() + spacing::SM * 2.
}

/// Those of `columns` that a list `width` wide has room for, in their order.
/// Each comes with the width of its text. The ones in `spare` go one after the
/// other, the first one first; the rest stay whatever the width is. A row ends
/// with the places of `buttons` buttons.
pub fn columns<C: Copy + PartialEq>(
    width: Pixels,
    columns: &[(C, Pixels)],
    spare: &[C],
    buttons: usize,
    scale: FontScale,
) -> Vec<C> {
    let buttons = (size::CONTROL_H + spacing::XS) * buttons as f32;
    let mut shown = columns.to_vec();
    for spare in spare {
        let taken = shown
            .iter()
            .fold(buttons, |sum, &(_, text_w)| sum + cell_w(text_w, scale));
        if taken <= width {
            break;
        }
        shown.retain(|(column, _)| column != spare);
    }
    shown.into_iter().map(|(column, _)| column).collect()
}

/// Columns of the heatmap.
pub const HEAT_WEEKS: f32 = 16.;

/// Side of the square a day has when the heatmap is `width` wide. The compact
/// one has no weekday names beside it.
pub fn heat_step(compact: bool, width: Pixels) -> Pixels {
    let axis = if compact {
        Pixels::ZERO
    } else {
        geo::HEAT_AXIS_W
    };
    (width - axis) / HEAT_WEEKS
}

/// Where day `i` goes in the grid, both to be painted and to be clicked. On
/// whole pixels, or some of the squares would come out blurred.
pub fn heat_corner(step: Pixels, i: usize) -> Point<Pixels> {
    let at = |n: usize| (step * n as f32).round();
    point(at(i / 7), at(i % 7))
}

/// Height of a heatmap `width` wide: the days, and a line each for the months,
/// the key and the day under the cursor.
pub fn heat_h(width: Pixels, scale: FontScale) -> Pixels {
    heat_step(false, width) * 7. + (line_h(TextRole::Meta, scale) + spacing::XS) * 3.
}

/// Height of the days of a compact heatmap.
pub fn compact_heat_h(width: Pixels) -> Pixels {
    heat_step(true, width) * 7.
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::px;

    fn near(a: Pixels, b: f32) -> bool {
        (a - px(b)).abs() < px(0.01)
    }

    fn percent(percent: u16) -> FontScale {
        FontScale::from_percent(percent).unwrap()
    }

    #[test]
    fn the_page_gets_a_column_at_940_and_two_cards_in_a_row_at_744() {
        // A window of 1220 beside a sidebar of 232.
        assert_eq!(content_w(px(1220. - 232.)), px(940.));
        for (content, split, paired) in [
            (712., false, false),
            (743.9, false, false),
            (744., false, true),
            (939.9, false, true),
            (940., true, false),
            (2280., true, false),
        ] {
            assert_eq!(is_split(px(content)), split, "{content}");
            assert_eq!(is_paired(px(content)), paired, "{content}");
        }
    }

    #[test]
    fn the_list_has_what_the_column_leaves() {
        for (content, aside, list) in [
            // One below the other: as wide as the page, then the widest column.
            (480., 480., 445.),
            (712., 520., 677.),
            // Half of the page.
            (744., 360., 709.),
            (939., 457., 904.),
            // The column: the least there is, 28 %, the most there is.
            (940., 360., 521.),
            (1160., 360., 741.),
            (1768., 495., 1214.),
            (2280., 520., 1701.),
        ] {
            assert_eq!(aside_w(px(content)), px(aside), "{content}");
            assert_eq!(list_w(px(content)), px(list), "{content}");
        }
    }

    #[test]
    fn rows_and_calls_grow_with_the_text() {
        // Below 100 % a row is as tall as its buttons still need it.
        for (scale, row, call) in [(80, 40., 38.), (100, 40., 45.), (150, 44.275, 63.)] {
            let scale = percent(scale);
            assert!(near(row_h(scale), row), "{scale:?}: {}", row_h(scale));
            assert_eq!(call_h(scale), px(call), "{scale:?}");
        }
    }

    #[test]
    fn a_day_is_a_square_on_whole_pixels() {
        // The narrowest column, less the card around it.
        let step = heat_step(false, px(326.));
        assert_eq!(step, px(17.875));
        assert_eq!(heat_step(true, px(326.)), px(20.375));
        for (day, x, y) in [
            (0, 0., 0.),
            (6, 0., 107.),
            (7, 18., 0.),
            (58, 143., 36.),
            (111, 268., 107.),
        ] {
            assert_eq!(heat_corner(step, day), point(px(x), px(y)), "day {day}");
        }
    }

    #[test]
    fn the_least_height_has_all_of_the_heatmap_and_two_calls() {
        // Seven days, and three lines of 16.8 with 4 each.
        assert!(near(heat_h(px(326.), percent(100)), 125.125 + 62.4));
        assert_eq!(compact_heat_h(px(326.)), px(142.625));
        // Both cards have 34 of padding, a title of 21 and 12 below it.
        let title = 34. + 21. + 12.;
        let (heatmap, calls) = (title + 187.525, title + 90.);
        let height = |content| aside_min_h(px(content), percent(100));
        assert!(near(height(1160.), heatmap + 24. + calls));
        assert!(near(height(744.), heatmap), "next to each other");
    }

    #[test]
    fn columns_go_in_the_order_of_the_spare_ones() {
        // 216, 64 and 84 with their padding, and 36 for each button.
        let all = [('n', px(200.)), ('s', px(48.)), ('c', px(68.))];
        for (width, buttons, scale, shown) in [
            (436., 2, 100, "nsc"),
            (435., 2, 100, "ns"),
            (352., 2, 100, "ns"),
            (351., 2, 100, "n"),
            (0., 2, 100, "n"),
            (364., 0, 100, "nsc"),
            (363., 0, 100, "ns"),
            // Only the text changes its size.
            (373., 2, 80, "nsc"),
            (372., 2, 80, "ns"),
        ] {
            let fit = columns(px(width), &all, &['c', 's'], buttons, percent(scale));
            let at = format!("{width} with {buttons} buttons at {scale} %");
            assert_eq!(fit.into_iter().collect::<String>(), shown, "{at}");
        }
        assert_eq!(columns(px(0.), &all, &[], 0, percent(100)), ['n', 's', 'c']);
    }
}
