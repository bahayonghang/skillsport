//! The selection model of a card list: a set of selected keys plus the
//! anchor that Shift extends from, the joined selection bar
//! (`desktop-shell-settings.md`) and keyboard navigation targets. Pure; the
//! list view owns one [`Selection`] and asks it what to draw.

use std::collections::HashSet;

use gpui::SharedString;

/// Selected keys (stable across reloads and filtering) and the Shift anchor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    selected: HashSet<SharedString>,
    disabled: HashSet<SharedString>,
    anchor: Option<SharedString>,
}

impl Selection {
    pub(super) fn set_disabled(&mut self, keys: impl Iterator<Item = SharedString>) {
        self.disabled.clear();
        self.disabled.extend(keys);
        self.selected.retain(|key| !self.disabled.contains(key));
        if self
            .anchor
            .as_ref()
            .is_some_and(|key| self.disabled.contains(key))
        {
            self.anchor = None;
        }
    }

    pub fn is_selected(&self, key: &str) -> bool {
        self.selected.contains(key)
    }

    pub fn len(&self) -> usize {
        self.selected.len()
    }

    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    pub fn anchor(&self) -> Option<&SharedString> {
        self.anchor.as_ref()
    }

    /// The selected keys in list order.
    pub fn ordered<'a>(&self, keys: &'a [SharedString]) -> Vec<&'a SharedString> {
        let mut seen = HashSet::new();
        keys.iter()
            .filter(|key| self.is_selected(key) && seen.insert(*key))
            .collect()
    }

    /// Checkbox, Ctrl+click or Space: flip one key and make it the anchor.
    pub fn toggle(&mut self, key: &SharedString) {
        if self.disabled.contains(key) {
            return;
        }
        if !self.selected.remove(key) {
            self.selected.insert(key.clone());
        }
        self.anchor = Some(key.clone());
    }

    /// Shift+click / Shift+arrow / Shift+Space: add every key from the anchor
    /// to `to` (inclusive, either direction). Without an anchor (or when the
    /// anchor has gone from `keys`) the range starts at `from` (the active
    /// card), else at `to` alone, and anchors there. The anchor does not
    /// move, so the range can grow and shrink back toward it, but keys
    /// outside the range stay selected (additive, like 1.x).
    pub fn extend(&mut self, keys: &[SharedString], from: Option<usize>, to: usize) {
        if to >= keys.len() {
            return;
        }
        let anchored = self
            .anchor
            .as_ref()
            .and_then(|anchor| keys.iter().position(|key| key == anchor));
        let from = match anchored {
            Some(from) => from,
            None => {
                let start = from.filter(|from| *from < keys.len()).unwrap_or(to);
                self.anchor = Some(keys[start].clone());
                start
            }
        };
        let (lo, hi) = if from <= to { (from, to) } else { (to, from) };
        self.select_all(&keys[lo..=hi]);
    }

    pub fn select_all(&mut self, keys: &[SharedString]) {
        self.selected.extend(
            keys.iter()
                .filter(|key| !self.disabled.contains(*key))
                .cloned(),
        );
    }

    pub fn clear(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }

    /// Drop keys no longer in the list (after a reload or a filter change).
    pub fn retain(&mut self, keys: &[SharedString]) {
        let present: HashSet<&SharedString> = keys.iter().collect();
        self.selected.retain(|key| present.contains(key));
        if self.anchor.as_ref().is_some_and(|a| !present.contains(a)) {
            self.anchor = None;
        }
    }
}

/// How a selected row's 3 px bar meets its neighbours. Contiguous selected
/// rows read as one block: the first keeps its top inset, the last its
/// bottom inset, rows between join at both ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarJoin {
    /// Not selected: no bar.
    None,
    /// Alone: inset at both ends, pill shaped.
    Single,
    /// Joined to the row below.
    First,
    /// Joined at both ends.
    Middle,
    /// Joined to the row above.
    Last,
}

/// The bar of row `index`, given which rows are selected.
pub fn bar_join(selected: impl Fn(usize) -> bool, index: usize, count: usize) -> BarJoin {
    if index >= count || !selected(index) {
        return BarJoin::None;
    }
    let above = index > 0 && selected(index - 1);
    let below = index + 1 < count && selected(index + 1);
    match (above, below) {
        (false, false) => BarJoin::Single,
        (false, true) => BarJoin::First,
        (true, true) => BarJoin::Middle,
        (true, false) => BarJoin::Last,
    }
}

/// A keyboard move inside the list or grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
}

impl Nav {
    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "up" => Nav::Up,
            "down" => Nav::Down,
            "left" => Nav::Left,
            "right" => Nav::Right,
            "home" => Nav::Home,
            "end" => Nav::End,
            _ => return None,
        })
    }
}

/// Where `nav` moves the active card. `columns` is 1 for the list (Left and
/// Right do nothing there). Moves stop at the edges; with no active card
/// every move lands on the first card (End on the last).
pub fn nav_target(nav: Nav, current: Option<usize>, count: usize, columns: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let last = count - 1;
    let columns = columns.max(1);
    let Some(current) = current.map(|c| c.min(last)) else {
        return Some(if nav == Nav::End { last } else { 0 });
    };
    Some(match nav {
        Nav::Up => current.checked_sub(columns).unwrap_or(current),
        Nav::Down if current + columns <= last => current + columns,
        // The last grid row may be short: land on its last card.
        Nav::Down if current / columns < last / columns => last,
        Nav::Down => current,
        Nav::Left if columns > 1 => current.saturating_sub(1),
        Nav::Right if columns > 1 => (current + 1).min(last),
        Nav::Left | Nav::Right => current,
        Nav::Home => 0,
        Nav::End => last,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(n: usize) -> Vec<SharedString> {
        (0..n)
            .map(|i| SharedString::from(format!("k{i}")))
            .collect()
    }

    fn selected(sel: &Selection, keys: &[SharedString]) -> Vec<usize> {
        (0..keys.len())
            .filter(|i| sel.is_selected(&keys[*i]))
            .collect()
    }

    #[test]
    fn toggle_flips_and_anchors() {
        let k = keys(3);
        let mut sel = Selection::default();
        sel.toggle(&k[1]);
        assert_eq!(selected(&sel, &k), [1]);
        assert_eq!(sel.anchor(), Some(&k[1]));
        sel.toggle(&k[1]);
        assert!(sel.is_empty());
        assert_eq!(
            sel.anchor(),
            Some(&k[1]),
            "the anchor stays on the toggled key"
        );
    }

    #[test]
    fn shift_extend_selects_the_range_from_the_anchor_either_way() {
        let k = keys(8);
        let mut sel = Selection::default();
        sel.toggle(&k[2]);
        sel.extend(&k, Some(7), 5);
        assert_eq!(
            selected(&sel, &k),
            [2, 3, 4, 5],
            "the anchor wins over the active card"
        );
        sel.extend(&k, None, 0);
        assert_eq!(
            selected(&sel, &k),
            [0, 1, 2, 3, 4, 5],
            "additive, anchored at 2"
        );
        assert_eq!(sel.anchor(), Some(&k[2]));
    }

    #[test]
    fn extend_without_anchor_starts_at_the_active_card() {
        let k = keys(6);
        let mut sel = Selection::default();
        sel.extend(&k, Some(1), 3);
        assert_eq!(selected(&sel, &k), [1, 2, 3]);
        assert_eq!(sel.anchor(), Some(&k[1]));

        let mut sel = Selection::default();
        sel.extend(&k, None, 4);
        assert_eq!(selected(&sel, &k), [4], "no active card: the target alone");
        assert_eq!(sel.anchor(), Some(&k[4]));
        sel.extend(&k, None, 9);
        assert_eq!(selected(&sel, &k), [4], "out of range is ignored");
    }

    #[test]
    fn retain_drops_vanished_keys_and_anchor() {
        let k = keys(4);
        let mut sel = Selection::default();
        sel.select_all(&k);
        sel.toggle(&k[3]);
        sel.toggle(&k[3]);
        sel.retain(&k[..2]);
        assert_eq!(sel.len(), 2);
        assert_eq!(sel.anchor(), None);
        assert_eq!(sel.ordered(&k), [&k[0], &k[1]]);
        sel.clear();
        assert!(sel.is_empty());
    }

    #[test]
    fn contiguous_selection_joins_the_bar() {
        // Rows 1-3 and 5 selected.
        let on = |i: usize| matches!(i, 1..=3 | 5);
        let bars: Vec<_> = (0..7).map(|i| bar_join(on, i, 7)).collect();
        assert_eq!(
            bars,
            [
                BarJoin::None,
                BarJoin::First,
                BarJoin::Middle,
                BarJoin::Last,
                BarJoin::None,
                BarJoin::Single,
                BarJoin::None,
            ]
        );
        assert_eq!(bar_join(|_| true, 0, 1), BarJoin::Single);
        assert_eq!(bar_join(|_| true, 3, 3), BarJoin::None);
    }

    #[test]
    fn list_navigation_clamps_at_the_edges() {
        assert_eq!(nav_target(Nav::Down, None, 5, 1), Some(0));
        assert_eq!(nav_target(Nav::End, None, 5, 1), Some(4));
        assert_eq!(nav_target(Nav::Down, Some(1), 5, 1), Some(2));
        assert_eq!(nav_target(Nav::Down, Some(4), 5, 1), Some(4));
        assert_eq!(nav_target(Nav::Up, Some(0), 5, 1), Some(0));
        assert_eq!(nav_target(Nav::Left, Some(2), 5, 1), Some(2));
        assert_eq!(nav_target(Nav::Right, Some(2), 5, 1), Some(2));
        assert_eq!(nav_target(Nav::Home, Some(3), 5, 1), Some(0));
        assert_eq!(
            nav_target(Nav::Up, Some(9), 5, 1),
            Some(3),
            "stale index clamps"
        );
        assert_eq!(nav_target(Nav::Down, None, 0, 1), None);
    }

    #[test]
    fn grid_navigation_moves_by_row_and_column() {
        // 3 columns, 8 cards: rows [0 1 2] [3 4 5] [6 7].
        assert_eq!(nav_target(Nav::Down, Some(1), 8, 3), Some(4));
        assert_eq!(
            nav_target(Nav::Down, Some(5), 8, 3),
            Some(7),
            "short last row"
        );
        assert_eq!(nav_target(Nav::Down, Some(7), 8, 3), Some(7));
        assert_eq!(nav_target(Nav::Up, Some(4), 8, 3), Some(1));
        assert_eq!(nav_target(Nav::Up, Some(2), 8, 3), Some(2));
        assert_eq!(nav_target(Nav::Right, Some(2), 8, 3), Some(3));
        assert_eq!(nav_target(Nav::Right, Some(7), 8, 3), Some(7));
        assert_eq!(nav_target(Nav::Left, Some(3), 8, 3), Some(2));
        assert_eq!(nav_target(Nav::Left, Some(0), 8, 3), Some(0));
    }

    #[test]
    fn nav_keys_parse() {
        assert_eq!(Nav::from_key("down"), Some(Nav::Down));
        assert_eq!(Nav::from_key("end"), Some(Nav::End));
        assert_eq!(Nav::from_key("space"), None);
    }
}
