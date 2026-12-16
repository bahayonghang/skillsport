//! List / grid geometry: the presentation choice and how a grid packs cards
//! into virtual rows. Pure.

use std::ops::Range;

use gpui::Pixels;

use crate::theme::tokens::skill_card as geo;

/// How a page shows its cards. Each page remembers its own choice
/// (`SettingsModel::presentation`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Presentation {
    #[default]
    List,
    Grid,
}

impl Presentation {
    pub const ALL: [Presentation; 2] = [Presentation::List, Presentation::Grid];

    /// The persisted value.
    pub fn as_str(self) -> &'static str {
        match self {
            Presentation::List => "list",
            Presentation::Grid => "grid",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "list" => Some(Presentation::List),
            "grid" => Some(Presentation::Grid),
            _ => None,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Presentation::List => 0,
            Presentation::Grid => 1,
        }
    }

    /// Height of one virtual row: a list row, or a grid card plus its gap.
    pub fn row_height(self) -> Pixels {
        match self {
            Presentation::List => geo::ROW_H,
            Presentation::Grid => geo::GRID_H + geo::GRID_GAP,
        }
    }
}

/// Grid columns that fit `width` (the content width, padding excluded) with
/// every card at least `GRID_MIN_W` wide; at least one.
pub fn grid_columns(width: Pixels) -> usize {
    let fit = (width + geo::GRID_GAP) / (geo::GRID_MIN_W + geo::GRID_GAP);
    if fit.is_finite() && fit >= 1. {
        fit.floor() as usize
    } else {
        1
    }
}

/// Virtual rows needed for `count` cards in `columns` columns.
pub fn grid_rows(count: usize, columns: usize) -> usize {
    count.div_ceil(columns.max(1))
}

/// The cards on virtual row `row`.
pub fn row_items(row: usize, columns: usize, count: usize) -> Range<usize> {
    let columns = columns.max(1);
    let start = (row * columns).min(count);
    start..(start + columns).min(count)
}

/// The virtual row that holds card `index`.
pub fn row_of(index: usize, columns: usize) -> usize {
    index / columns.max(1)
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    #[test]
    fn presentation_round_trips() {
        for p in Presentation::ALL {
            assert_eq!(Presentation::parse(p.as_str()), Some(p));
        }
        assert_eq!(Presentation::parse("table"), None);
        assert_eq!(Presentation::default(), Presentation::List);
        assert_eq!(Presentation::List.row_height(), px(40.));
        assert_eq!(Presentation::Grid.row_height(), px(124.));
    }

    #[test]
    fn columns_keep_cards_at_least_260_wide() {
        assert_eq!(grid_columns(px(0.)), 1);
        assert_eq!(grid_columns(px(259.)), 1);
        assert_eq!(grid_columns(px(531.)), 1);
        // 2 x 260 + 12 gap.
        assert_eq!(grid_columns(px(532.)), 2);
        assert_eq!(grid_columns(px(1200.)), 4);
        for width in [300., 532., 800., 1111., 1600.] {
            let columns = grid_columns(px(width)) as f32;
            let card = (width - 12. * (columns - 1.)) / columns;
            assert!(card >= 260., "{width}: {columns} columns, {card} wide");
        }
    }

    #[test]
    fn rows_pack_cards() {
        assert_eq!(grid_rows(0, 3), 0);
        assert_eq!(grid_rows(7, 3), 3);
        assert_eq!(grid_rows(7, 0), 7);
        assert_eq!(row_items(2, 3, 7), 6..7);
        assert_eq!(row_items(5, 3, 7), 7..7);
        assert_eq!(row_of(6, 3), 2);
    }
}
