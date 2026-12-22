//! One virtual scroll surface, including collapsible group headings. A
//! displayed index maps to an underlying card and a packed virtual row.
use std::ops::Range;
use std::rc::Rc;

use gpui::{size, Pixels, SharedString, Size};

use super::{nav_target, Nav, Presentation};
use crate::theme::tokens::skill_card as geo;
use crate::theme::typography::FontScale;

pub struct CardGroup<S> {
    pub key: SharedString,
    pub label: SharedString,
    pub cards: Vec<S>,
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
        }
    }
}

pub(super) struct Section {
    pub key: SharedString,
    pub label: SharedString,
    pub source: Range<usize>,
    pub collapsed: bool,
}

#[derive(Clone)]
pub(super) enum Line {
    Heading(usize),
    Cards(Range<usize>),
    Spacer,
}

#[derive(Default)]
pub(super) struct Layout {
    pub sections: Vec<Section>,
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
                if group.collapsed {
                    continue;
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
        Line::Heading(_) | Line::Spacer => None,
        Line::Cards(range) => Some(range),
    }
}
