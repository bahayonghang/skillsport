//! A table: a header, and rows below it that share its columns. It knows no
//! list; a tab brings its own columns, cells and order.
//!
//! A list names its columns once, in a [`Table`]. [`Table::fit`] picks those a
//! given width has room for, and [`Fitted`] draws the header, the rows and the
//! placeholder from that one choice, so they cannot get out of line.
//!
//! To make a column sortable, give it a key with [`Column::sorts`]; the first
//! direction of a click is the key's own ([`SortKey::first`]).

use super::*;
use crate::i18n::Key;
use crate::theme::typography::{fonts, FontScale};
use gpui::AnyElement;
use view::{Direction, Order, SortKey};

/// One column. `C` tells a list which cell to draw, `K` is what it sorts by.
pub(super) struct Column<C, K> {
    id: C,
    /// Names the column in element ids.
    tag: &'static str,
    title: Option<Key>,
    /// Room for its text at 100 % text size.
    width: Pixels,
    fills: bool,
    shortens: bool,
    end: bool,
    sort: Option<K>,
}

impl<C: Copy, K: Copy> Column<C, K> {
    pub(super) const fn new(id: C, tag: &'static str, title: Key, width: Pixels) -> Self {
        Self {
            title: Some(title),
            ..Self::untitled(id, tag, width)
        }
    }

    /// A column that belongs to the one after it.
    pub(super) const fn untitled(id: C, tag: &'static str, width: Pixels) -> Self {
        Self {
            id,
            tag,
            title: None,
            width,
            fills: false,
            shortens: false,
            end: false,
            sort: None,
        }
    }

    /// Takes the width the others leave, and shrinks when they leave less than
    /// its own. One column of a table does.
    pub(super) const fn fills(self) -> Self {
        Self {
            fills: true,
            ..self
        }
    }

    /// Holds names of any length and cuts off what goes past its width, for the
    /// tooltip to make up for.
    pub(super) const fn shortens(self) -> Self {
        Self {
            shortens: true,
            ..self
        }
    }

    /// Lines up at the end, for numbers.
    pub(super) const fn end(self) -> Self {
        Self { end: true, ..self }
    }

    pub(super) const fn sorts(self, key: K) -> Self {
        Self {
            sort: Some(key),
            ..self
        }
    }

    fn title(&self) -> Option<SharedString> {
        self.title.map(t)
    }

    fn cell_width(&self, scale: FontScale) -> Pixels {
        self.width * scale.factor() + spacing::SM * 2.
    }
}

pub(super) struct Table<C: 'static, K: 'static> {
    /// Starts the element ids of the header and the cells.
    pub(super) id: &'static str,
    pub(super) columns: &'static [Column<C, K>],
    /// What a list too narrow for all columns goes without, first one first.
    /// The others always stay.
    pub(super) spare: &'static [C],
    /// Buttons at the end of a row. A row without one leaves its place empty.
    pub(super) actions: usize,
}

impl<C: Copy + PartialEq, K: Copy> Table<C, K> {
    /// The columns for a list `width` wide.
    pub(super) fn fit(&'static self, width: Pixels) -> Fitted<C, K> {
        self.fit_at(width, fonts().scale)
    }

    fn fit_at(&'static self, width: Pixels, scale: FontScale) -> Fitted<C, K> {
        let buttons = (size::CONTROL_H + spacing::XS) * self.actions as f32;
        let mut shown = self.columns.iter().collect::<Vec<_>>();
        for spare in self.spare {
            let taken = shown
                .iter()
                .fold(buttons, |sum, column| sum + column.cell_width(scale));
            if taken <= width {
                break;
            }
            shown.retain(|column| column.id != *spare);
        }
        Fitted {
            table: self,
            shown,
            scale,
        }
    }
}

/// A [`Table`] with the columns that fit.
pub(super) struct Fitted<C: 'static, K: 'static> {
    table: &'static Table<C, K>,
    shown: Vec<&'static Column<C, K>>,
    scale: FontScale,
}

impl<C: Copy + PartialEq, K: SortKey + 'static> Fitted<C, K> {
    /// The columns this width has no room for.
    fn left_out(&self) -> impl Iterator<Item = &'static Column<C, K>> + '_ {
        let shown = |id| self.shown.iter().any(|column| column.id == id);
        self.table.columns.iter().filter(move |c| !shown(c.id))
    }

    /// The lines of a row's tooltip: its whole `name`, and what the columns do
    /// not show of it. `figure` has the text of a cell, if it is one.
    pub(super) fn tip(
        &self,
        name: &str,
        figure: impl Fn(C) -> Option<SharedString>,
    ) -> Vec<String> {
        let left_out = |id| self.left_out().any(|column| column.id == id);
        let missing = self
            .table
            .columns
            .iter()
            .filter(|column| column.shortens || left_out(column.id))
            .filter_map(|column| Some((column.title()?, figure(column.id)?)))
            .map(|(title, figure)| format!("{title} {figure}"))
            .collect::<Vec<_>>();
        let missing = (!missing.is_empty()).then(|| missing.join(" · "));
        [name.to_owned()].into_iter().chain(missing).collect()
    }

    fn cell(&self, column: &Column<C, K>) -> Div {
        let width = column.cell_width(self.scale);
        let cell = div()
            .flex()
            .flex_row()
            .items_center()
            .h_full()
            .px(spacing::SM)
            .overflow_hidden()
            .whitespace_nowrap();
        let cell = if column.fills {
            cell.flex_1().min_w_0()
        } else {
            cell.w(width).flex_shrink_0()
        };
        if column.end {
            cell.justify_end()
        } else {
            cell
        }
    }

    /// The titles; those with a sort key are buttons. `on_sort` gets the key.
    pub(super) fn header(
        &self,
        order: Order<K>,
        on_sort: impl Fn(K, &mut Window, &mut App) + Clone + 'static,
        cx: &App,
    ) -> Div {
        let tokens = theme::tokens(cx);
        let titles = self.shown.iter().map(|column| {
            let tag = format!("{}-head-{}", self.table.id, column.tag);
            let selector = tag.clone();
            let cell = self.cell(column).debug_selector(move || selector);
            let Some(title) = column.title() else {
                return cell.into_any_element();
            };
            let selector = format!("{tag}-title");
            let label = div().debug_selector(move || selector).child(title.clone());
            let Some(key) = column.sort else {
                return cell.child(label).into_any_element();
            };
            let sorted = (order.key == key).then_some(order.direction);
            let name = match sorted {
                None => title,
                Some(direction) => {
                    let state = match direction {
                        Direction::Ascending => k::sorted::ascending,
                        Direction::Descending => k::sorted::descending,
                    };
                    t_with(state, &[("column", &title)])
                }
            };
            let arrow = sorted.map(|direction| {
                Icon::new(match direction {
                    Direction::Ascending => IconName::ArrowUp,
                    Direction::Descending => IconName::ArrowDown,
                })
                .size(geo::ARROW)
                .flex_shrink_0()
            });
            // On the inner side, so that the title stays over its column.
            let (before, after) = if column.end {
                (arrow, None)
            } else {
                (None, arrow)
            };
            let on_sort = on_sort.clone();
            let cell = cell
                .id(SharedString::from(tag))
                .role(Role::Button)
                .aria_label(name)
                .focusable()
                .tab_stop(true)
                .gap(spacing::XS)
                .rounded(radius::CONTROL)
                .cursor_pointer()
                .hover(move |s| s.bg(tokens.hover))
                .focus_visible(move |s| s.shadow(ui::ring(tokens.accent)))
                .on_click(move |_, w, cx| on_sort(key, w, cx));
            let cell = if sorted.is_some() {
                cell.text_color(tokens.ink).semibold()
            } else {
                cell
            };
            cell.children(before)
                .child(label)
                .children(after)
                .into_any_element()
        });
        self.line(
            geo::HEAD_H,
            row().gap_0().h_full().flex_1().children(titles),
            [],
            cx,
        )
        .flex_shrink_0()
        .text_role(TextRole::Meta)
        .text_color(tokens.muted)
    }

    /// The cells of row `index`, without its buttons.
    pub(super) fn cells(&self, index: usize, draw: impl Fn(C) -> Div) -> Div {
        row()
            .gap_0()
            .size_full()
            .children(self.shown.iter().map(|column| {
                let (table, tag) = (self.table.id, column.tag);
                let content = draw(column.id)
                    .debug_selector(move || format!("{table}-content-{index}-{tag}"));
                // A cell cuts off what it has no room for. Only names have text
                // that shortens itself.
                let content = if column.fills || column.shortens {
                    content
                } else {
                    content.flex_shrink_0()
                };
                self.cell(column)
                    .debug_selector(move || format!("{table}-cell-{index}-{tag}"))
                    .child(content)
            }))
    }

    /// `cells` with the `buttons` behind them, `None` for one the row lacks.
    pub(super) fn line(
        &self,
        height: Pixels,
        cells: impl IntoElement,
        buttons: impl IntoIterator<Item = Option<AnyElement>>,
        cx: &App,
    ) -> Div {
        let mut buttons = buttons.into_iter();
        row()
            .gap(spacing::XS)
            .h(height)
            .border_b_1()
            .border_color(theme::tokens(cx).divider)
            .child(div().flex_1().min_w_0().h_full().child(cells))
            .children((0..self.table.actions).map(|_| {
                div()
                    .flex_shrink_0()
                    .w(size::CONTROL_H)
                    .children(buttons.next().flatten())
            }))
    }
}

/// One line of text or a button, at any text size.
pub(super) fn row_height() -> Pixels {
    let text = TextRole::Body.scaled_size() * TextRole::Body.line_height();
    (text + spacing::LG).max(size::LIST_ROW)
}

/// Placeholder rows down to the end of any table in this window.
pub(super) fn loading(id: &'static str, window: &Window) -> Div {
    let count = (window.viewport_size().height / row_height()).ceil() as usize;
    rows_area()
        .overflow_hidden()
        .child(cover(ui::skeleton_rows(id, count, row_height())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::px;

    #[derive(Clone, Copy, PartialEq)]
    struct Unsorted;

    impl SortKey for Unsorted {
        fn first(self) -> Direction {
            Direction::Ascending
        }
    }

    static TABLE: Table<char, Unsorted> = Table {
        id: "table",
        columns: &[
            Column::untitled('n', "name", px(100.)).fills(),
            Column::untitled('a', "a", px(50.)),
            Column::untitled('b', "b", px(50.)),
            Column::untitled('c', "c", px(50.)),
        ],
        spare: &['b', 'a'],
        actions: 1,
    };

    #[test]
    fn a_narrow_list_goes_without_the_spare_columns_in_their_order() {
        // 116 for the name, 66 for each other column, 36 for the button.
        for (width, percent, shown, left_out) in [
            (350., 100, "nabc", ""),
            (349., 100, "nac", "b"),
            (284., 100, "nac", "b"),
            (283., 100, "nc", "ab"),
            (0., 100, "nc", "ab"),
            // Larger text needs larger columns; padding and button stay.
            (475., 150, "nabc", ""),
            (474., 150, "nac", "b"),
        ] {
            let scale = FontScale::from_percent(percent).unwrap();
            let table = TABLE.fit_at(px(width), scale);
            let ids = table.shown.iter().map(|column| column.id);
            assert_eq!(ids.collect::<String>(), shown, "{width} at {percent} %");
            let ids = table.left_out().map(|column| column.id);
            assert_eq!(ids.collect::<String>(), left_out, "{width} at {percent} %");
        }
    }
}
