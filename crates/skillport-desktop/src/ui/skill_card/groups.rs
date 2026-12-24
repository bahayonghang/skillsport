//! One virtual scroll surface, including collapsible group headings. A
//! displayed index maps to an underlying card and a packed virtual row.
use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{size, AnyElement, App, Pixels, SharedString, Size, Window};

use super::{nav_target, Nav, Presentation};
use crate::theme::tokens::skill_card as geo;
use crate::theme::typography::FontScale;

/// Draws the one row a group without cards can have below its heading.
pub type GroupNote = Arc<dyn Fn(&mut Window, &mut App) -> AnyElement + Send + Sync>;

pub struct CardGroup<S> {
    pub key: SharedString,
    pub label: SharedString,
    pub cards: Vec<S>,
    note: Option<GroupNote>,
    counted: bool,
}

impl<S> CardGroup<S> {
    pub fn new(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        cards: Vec<S>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            cards,
            note: None,
            counted: true,
        }
    }

    /// Why the group has no cards, as one list row high element.
    pub fn note(
        mut self,
        note: impl Fn(&mut Window, &mut App) -> AnyElement + Send + Sync + 'static,
    ) -> Self {
        self.note = Some(Arc::new(note));
        self
    }

    /// The number of cards is not known (yet): no number in the heading.
    pub fn uncounted(mut self) -> Self {
        self.counted = false;
        self
    }

    pub(super) fn section(self, source: Range<usize>) -> (Section, Vec<S>) {
        let section = Section {
            key: self.key,
            label: self.label,
            source,
            note: self.note.filter(|_| self.cards.is_empty()),
            counted: self.counted,
        };
        (section, self.cards)
    }
}

pub(super) struct Section {
    pub key: SharedString,
    pub label: SharedString,
    pub source: Range<usize>,
    pub note: Option<GroupNote>,
    pub counted: bool,
}

#[derive(Clone)]
pub(super) enum Line {
    Heading(usize),
    Note(usize),
    Cards(Range<usize>),
    Spacer,
}

#[derive(Default)]
pub(super) struct Layout {
    pub sections: Vec<Section>,
    /// The keys of the groups the user folded.
    pub collapsed: HashSet<SharedString>,
    pub lines: Vec<Line>,
    pub sizes: Rc<Vec<Size<Pixels>>>,
    source: Vec<usize>,
    pub row_of: Vec<usize>,
}

impl Layout {
    pub fn source(&self, i: usize) -> usize {
        if self.sections.is_empty() {
            i
        } else {
            self.source[i]
        }
    }

    pub fn repack(
        &mut self,
        count: usize,
        presentation: Presentation,
        columns: usize,
        font_scale: FontScale,
        bottom_clearance: Pixels,
    ) {
        self.lines.clear();
        self.source.clear();
        self.row_of.clear();
        let mut sizes = Vec::new();
        for section in 0..self.sections.len().max(1) {
            let range = if let Some(group) = self.sections.get(section) {
                self.lines.push(Line::Heading(section));
                sizes.push(size(Pixels::ZERO, geo::ROW_H));
                if self.collapsed.contains(&group.key) {
                    continue;
                }
                if group.note.is_some() {
                    self.lines.push(Line::Note(section));
                    sizes.push(size(Pixels::ZERO, geo::ROW_H));
                }
                let start = self.source.len();
                self.source.extend(group.source.clone());
                start..self.source.len()
            } else {
                0..count
            };
            for start in range.clone().step_by(columns) {
                let end = (start + columns).min(range.end);
                self.row_of.resize(end, self.lines.len());
                self.lines.push(Line::Cards(start..end));
                sizes.push(size(Pixels::ZERO, presentation.row_height_at(font_scale)));
            }
        }
        if bottom_clearance > Pixels::ZERO && !self.lines.is_empty() {
            self.lines.push(Line::Spacer);
            sizes.push(size(Pixels::ZERO, bottom_clearance));
        }
        self.sizes = Rc::new(sizes);
    }

    pub fn adjacent(&self, a: usize, b: usize) -> bool {
        self.row_of[a].abs_diff(self.row_of[b]) <= 1
    }

    pub fn navigate(&self, nav: Nav, active: Option<usize>, columns: usize) -> Option<usize> {
        if let Some(index) =
            active.filter(|_| !self.sections.is_empty() && matches!(nav, Nav::Up | Nav::Down))
        {
            let row = self.row_of[index];
            let Line::Cards(range) = &self.lines[row] else {
                return None;
            };
            let column = index - range.start;
            let next = if nav == Nav::Down {
                self.lines[row + 1..].iter().find_map(cards)
            } else {
                self.lines[..row].iter().rev().find_map(cards)
            };
            return Some(next.map_or(index, |r| (r.start + column).min(r.end - 1)));
        }
        nav_target(nav, active, self.row_of.len(), columns)
    }
}

fn cards(line: &Line) -> Option<&Range<usize>> {
    match line {
        Line::Heading(_) | Line::Note(_) | Line::Spacer => None,
        Line::Cards(range) => Some(range),
    }
}
