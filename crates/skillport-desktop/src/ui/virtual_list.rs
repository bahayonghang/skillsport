//! Fixed-row virtual list (`DESIGN.md` "Do": long lists are virtualized with
//! a fixed row height, rows as wide as the list and same-height skeletons).
//!
//! Wraps gpui-component's `v_virtual_list`; [`FixedRows`] caches the size
//! vector so a re-render with the same row count does not rebuild it, and
//! [`ListRow`] makes every row as wide as the list.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    relative, size, AnyElement, Context, ElementId, Entity, IntoElement, Length, Pixels, Render,
    Size, Styled, Window,
};
use gpui_component::{v_virtual_list, VirtualList};

pub use gpui_component::VirtualListScrollHandle;

/// Row sizes for a list whose rows all share one height.
pub struct FixedRows {
    height: Pixels,
    count: usize,
    clearance: Pixels,
    sizes: Rc<Vec<Size<Pixels>>>,
}

impl FixedRows {
    pub fn new(height: Pixels) -> Self {
        Self {
            height,
            count: 0,
            clearance: Pixels::ZERO,
            sizes: Rc::new(Vec::new()),
        }
    }

    pub fn height(&self) -> Pixels {
        self.height
    }

    /// Sizes for `count` rows; the same `Rc` while the count is unchanged.
    pub fn sizes(&mut self, count: usize) -> Rc<Vec<Size<Pixels>>> {
        self.sizes_with_clearance(count, Pixels::ZERO)
    }

    /// Sizes for `count` rows plus an optional trailing spacer of `clearance`
    /// height (e.g. to clear a floating bottom dock).
    pub fn sizes_with_clearance(
        &mut self,
        count: usize,
        clearance: Pixels,
    ) -> Rc<Vec<Size<Pixels>>> {
        let effective = if count == 0 { Pixels::ZERO } else { clearance };
        if self.count != count || self.clearance != effective {
            self.count = count;
            self.clearance = effective;
            let mut rows = vec![size(Pixels::ZERO, self.height); count];
            if effective > Pixels::ZERO {
                rows.push(size(Pixels::ZERO, effective));
            }
            self.sizes = Rc::new(rows);
        }
        self.sizes.clone()
    }
}

/// A row of a [`virtual_list`], at least as wide as the list.
///
/// The library lays out each row on its own, so a flex row that names no width
/// is as wide as its content: a short one leaves the rest of the list empty, a
/// long one pushes its last buttons out of sight. The width goes on the row
/// itself; a wrapper would add a box to lay out for every row.
///
/// Any element with styles converts into a row. A list with several kinds of
/// rows returns `ListRow`s where it would return `AnyElement`s.
pub struct ListRow(AnyElement);

impl<E: IntoElement + Styled> From<E> for ListRow {
    fn from(mut row: E) -> Self {
        let list_width = Length::from(relative(1.));
        let style = row.style();
        if style.size.width.is_none() {
            // Not a minimum: long content would still widen the row. A `min_w`
            // of the row's own applies on top, for a table that scrolls
            // sideways.
            style.size.width = Some(list_width);
        } else if style
            .min_size
            .width
            .is_none_or(|min| min == Pixels::ZERO.into())
        {
            style.min_size.width = Some(list_width);
        }
        Self(row.into_any_element())
    }
}

impl IntoElement for ListRow {
    type Element = AnyElement;

    fn into_element(self) -> AnyElement {
        self.0
    }
}

/// A vertical virtual list over `rows`. `render_rows` gets the visible range
/// and returns one element per index, each exactly the row height. Rows are as
/// wide as the list; one that needs more says so with `w` or `min_w`, and the
/// list then scrolls sideways.
pub fn virtual_list<V, R, E>(
    view: Entity<V>,
    id: impl Into<ElementId>,
    rows: Rc<Vec<Size<Pixels>>>,
    render_rows: R,
) -> VirtualList
where
    V: Render,
    R: Fn(&mut V, Range<usize>, &mut Window, &mut Context<V>) -> Vec<E> + 'static,
    E: Into<ListRow>,
{
    v_virtual_list(view, id, rows, move |view, range, window, cx| {
        render_rows(view, range, window, cx)
            .into_iter()
            .map(Into::<ListRow>::into)
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::FixedRows;
    use crate::theme::tokens::size;
    use std::rc::Rc;

    #[test]
    fn sizes_are_reused_until_the_count_changes() {
        let mut rows = FixedRows::new(size::LIST_ROW);
        let first = rows.sizes(3);
        assert_eq!(first.len(), 3);
        assert!(first.iter().all(|s| s.height == size::LIST_ROW));
        assert!(Rc::ptr_eq(&first, &rows.sizes(3)));
        let grown = rows.sizes(5);
        assert_eq!(grown.len(), 5);
        assert!(!Rc::ptr_eq(&first, &grown));
    }
}
