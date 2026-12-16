//! List / grid geometry: the presentation choice and how a grid packs cards
//! into virtual rows. Pure.

use std::ops::Range;

use gpui::Pixels;

use crate::theme::tokens::skill_card as geo;
use crate::theme::typography::{self, FontScale};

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

    /// Height of one virtual row at `scale`: a fixed 40 px list row, or a
    /// font-scaled grid card plus its vertical gap.
    pub fn row_height_at(self, scale: FontScale) -> Pixels {
        match self {
            Presentation::List => geo::ROW_H,
            Presentation::Grid => geo::grid_height(scale) + geo::GRID_GAP,
        }
    }

    /// Height of one virtual row at the current UI font scale.
    pub fn row_height(self) -> Pixels {
        self.row_height_at(typography::fonts().scale)
    }
}

/// Grid columns that fit `width` (the content width, padding excluded) with
/// every card at least `GRID_MIN_W` wide; between 1 and `GRID_MAX_COLS`.
pub fn grid_columns(width: Pixels) -> usize {
    let fit = (width + geo::GRID_GAP) / (geo::GRID_MIN_W + geo::GRID_GAP);
    if fit.is_finite() && fit >= 1. {
        (fit.floor() as usize).clamp(1, geo::GRID_MAX_COLS)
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
    use crate::theme::typography::FontScale;

    #[test]
    fn presentation_round_trips() {
        for p in Presentation::ALL {
            assert_eq!(Presentation::parse(p.as_str()), Some(p));
        }
        assert_eq!(Presentation::parse("table"), None);
        assert_eq!(Presentation::default(), Presentation::List);
        assert_eq!(Presentation::List.row_height(), px(40.));
        assert_eq!(
            Presentation::Grid.row_height_at(FontScale::DEFAULT),
            px(244.)
        );
    }

    #[test]
    fn grid_row_height_scales_with_font_scale_while_list_stays_fixed() {
        let small = FontScale::from_percent(80).unwrap();
        let normal = FontScale::DEFAULT;
        let large = FontScale::from_percent(150).unwrap();
        assert_eq!(Presentation::List.row_height_at(small), px(40.));
        assert_eq!(Presentation::List.row_height_at(normal), px(40.));
        assert_eq!(Presentation::List.row_height_at(large), px(40.));
        let h_small = Presentation::Grid.row_height_at(small);
        let h_normal = Presentation::Grid.row_height_at(normal);
        let h_large = Presentation::Grid.row_height_at(large);
        assert!(h_small < h_normal && h_normal < h_large);
        assert!(geo::grid_height(normal) >= px(216.) && geo::grid_height(normal) <= px(240.));
        assert!(geo::grid_height(large) >= px(260.));
    }

    #[test]
    fn columns_keep_cards_at_least_320_wide_and_cap_at_four() {
        assert_eq!(grid_columns(px(0.)), 1);
        assert_eq!(grid_columns(px(319.)), 1);
        assert_eq!(grid_columns(px(659.)), 1);
        // 2 x 320 + 20 gap.
        assert_eq!(grid_columns(px(660.)), 2);
        // 3 x 320 + 40 gap.
        assert_eq!(grid_columns(px(1000.)), 3);
        // 4 x 320 + 60 gap.
        assert_eq!(grid_columns(px(1340.)), 4);
        // Capped at 4 columns on ultra-wide viewports.
        assert_eq!(grid_columns(px(2400.)), 4);
        for width in [320., 660., 1000., 1340., 1800., 2400.] {
            let columns = grid_columns(px(width));
            assert!(columns <= 4, "{width}: capped at 4, got {columns}");
            let cols = columns as f32;
            let card = (width - 20. * (cols - 1.)) / cols;
            assert!(card >= 320., "{width}: {cols} columns, {card} wide");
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
