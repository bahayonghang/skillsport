//! Fixed-row virtual list (`DESIGN.md` "Do": long lists are virtualized with
//! a fixed row height and same-height skeletons).
//!
//! Wraps gpui-component's `v_virtual_list`; [`FixedRows`] caches the size
//! vector so a re-render with the same row count does not rebuild it.

use std::ops::Range;
use std::rc::Rc;

use gpui::{size, Context, ElementId, Entity, IntoElement, Pixels, Render, Size, Window};
use gpui_component::{v_virtual_list, VirtualList};

pub use gpui_component::VirtualListScrollHandle;

/// Row sizes for a list whose rows all share one height.
pub struct FixedRows {
    height: Pixels,
    sizes: Rc<Vec<Size<Pixels>>>,
}

impl FixedRows {
    pub fn new(height: Pixels) -> Self {
        Self {
            height,
            sizes: Rc::new(Vec::new()),
        }
    }

    pub fn height(&self) -> Pixels {
        self.height
    }

    /// Sizes for `count` rows; the same `Rc` while the count is unchanged.
    pub fn sizes(&mut self, count: usize) -> Rc<Vec<Size<Pixels>>> {
        if self.sizes.len() != count {
            self.sizes = Rc::new(vec![size(Pixels::ZERO, self.height); count]);
        }
        self.sizes.clone()
    }
}

/// A vertical virtual list over `rows`. `render_rows` gets the visible range
/// and returns one element per index, each exactly the row height.
pub fn virtual_list<V, R, E>(
    view: Entity<V>,
    id: impl Into<ElementId>,
    rows: Rc<Vec<Size<Pixels>>>,
    render_rows: R,
) -> VirtualList
where
    V: Render,
    R: Fn(&mut V, Range<usize>, &mut Window, &mut Context<V>) -> Vec<E> + 'static,
    E: IntoElement,
{
    v_virtual_list(view, id, rows, render_rows)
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
