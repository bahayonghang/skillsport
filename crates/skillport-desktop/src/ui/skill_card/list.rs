//! [`CardList`]: a virtualized list or grid of [`SkillCard`]s with
//! selection, hover tracking, keyboard navigation and skeleton rows.
//!
//! A page owns an `Entity<CardList<S>>`, feeds it cards with
//! [`CardList::set_cards`], renders it as a child, and subscribes to
//! [`CardListEvent`]s for actions, selection changes and presentation
//! changes (which it persists through `SettingsModel::set_presentation`).
//!
//! Keyboard (the list is one Tab stop; the active card's actions follow it):
//! arrows / Home / End move the active card (Left / Right only in the grid),
//! Shift+move extends the selection, Space toggles, Shift+Space extends,
//! Ctrl+A selects all, Escape clears, Enter opens the detail (or runs the
//! primary action). Pointer: plain click activates and opens detail when the
//! scenario defines one (preserving selection), Ctrl+click toggles,
//! Shift+click extends; the checkbox toggles (Shift extends).

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent,
    Pixels, ScrollStrategy, SharedString, Window,
};

use super::columns::RowColumns;
use super::groups::{CardGroup, Layout};
use super::layout::Presentation;
use super::model::CardModel;
use super::scenario::{Scenario, SelectableScenario};
use super::selection::{Nav, Selection};
use crate::i18n::{self, Language};
use crate::theme::typography::{self, FontScale};
use crate::ui::VirtualListScrollHandle;

mod rows;
pub use rows::{presentation_item, presentation_toggle, presentation_toggle_width};

/// Skeleton rows / cards shown while a page loads.
pub const SKELETON_COUNT: usize = 6;

/// What a [`CardList`] reports to its page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardListEvent<A> {
    /// Run `action` on the card keyed `key`.
    Action { key: SharedString, action: A },
    /// Toggle a skill on `platform_id` from an inline platform button.
    PlatformToggle {
        key: SharedString,
        platform_id: SharedString,
    },
    /// The selection changed (read it with [`CardList::selection`]).
    SelectionChanged,
    /// The user switched list / grid; persist it.
    PresentationChanged(Presentation),
}

type GroupActions<S> = Box<dyn Fn(usize, bool, &Context<CardList<S>>) -> AnyElement>;

pub struct CardList<S: Scenario> {
    group_actions: Option<GroupActions<S>>,
    remember_folds: bool,
    id: SharedString,
    cards: Vec<S>,
    keys: Vec<SharedString>,
    /// Built on first draw, dropped when the cards or the language change.
    models: Vec<Option<Rc<CardModel<S::Action>>>>,
    language: Language,
    presentation: Presentation,
    selectable: bool,
    action_filter: fn(S::Action, bool) -> bool,
    selection: Selection,
    active: Option<usize>,
    hovered: Option<usize>,
    busy: HashSet<SharedString>,
    loading: bool,
    perf_hooks: bool,
    focus: FocusHandle,
    scroll: VirtualListScrollHandle,
    layout: Layout,
    columns: usize,
    /// The List columns that fit; every row draws the same ones.
    list_columns: RowColumns,
    /// The most action buttons any card has, so rows reserve the same room.
    action_slots: usize,
    font_scale: FontScale,
    bottom_clearance: Pixels,
}

impl<S: Scenario> EventEmitter<CardListEvent<S::Action>> for CardList<S> {}

impl<S: Scenario> Focusable for CardList<S> {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl<S: Scenario> CardList<S> {
    /// An empty list; `id` must be unique in the window.
    pub fn new(
        id: impl Into<SharedString>,
        presentation: Presentation,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            group_actions: None,
            remember_folds: false,
            id: id.into(),
            cards: Vec::new(),
            keys: Vec::new(),
            models: Vec::new(),
            language: i18n::language(),
            presentation,
            selectable: false,
            action_filter: |_, _| true,
            selection: Selection::default(),
            active: None,
            hovered: None,
            busy: HashSet::new(),
            loading: false,
            perf_hooks: false,
            focus: cx.focus_handle().tab_stop(true),
            scroll: VirtualListScrollHandle::new(),
            layout: Layout::default(),
            columns: 1,
            list_columns: Vec::new(),
            action_slots: 0,
            font_scale: typography::fonts().scale,
            bottom_clearance: Pixels::ZERO,
        }
    }

    /// Report the first render and drive the scripted auto-scroll of
    /// `--perf-report` (only one list per window may do this).
    pub fn perf_hooks(mut self, on: bool) -> Self {
        self.perf_hooks = on;
        self
    }

    pub fn set_cards(&mut self, cards: Vec<S>, cx: &mut Context<Self>) {
        self.layout.sections.clear();
        self.layout.collapsed.clear();
        self.cards = cards;
        self.replace(cx);
    }

    /// Keep the name link and Enter shortcut without mutation actions.
    pub fn detail_only(self) -> Self {
        self.actions(|_, _| false)
    }

    pub fn actions(mut self, keep: fn(S::Action, bool) -> bool) -> Self {
        self.action_filter = keep;
        self
    }

    /// A group that is away for a while comes back folded if it was.
    pub fn remember_folds(mut self) -> Self {
        self.remember_folds = true;
        self
    }

    /// Optional controls for pages that display their own count in the label.
    pub fn group_actions(
        mut self,
        actions: impl Fn(usize, bool, &Context<Self>) -> AnyElement + 'static,
    ) -> Self {
        self.group_actions = Some(Box::new(actions));
        self
    }

    pub fn group_keys(&self, index: usize) -> Vec<SharedString> {
        let Some(section) = self.layout.sections.get(index) else {
            return vec![];
        };
        self.cards[section.source.clone()]
            .iter()
            .map(|s| s.core().key.clone())
            .collect()
    }

    pub fn toggle_group(&mut self, index: usize, cx: &mut Context<Self>) {
        if !self.selectable {
            return;
        }
        let keys = self.group_keys(index);
        if keys.is_empty() {
            return;
        }
        let group = self.layout.sections[index].key.clone();
        self.set_collapsed(&group, false, cx);
        if keys.iter().all(|k| self.selection.is_selected(k)) {
            for key in keys {
                self.selection.toggle(&key);
            }
        } else {
            self.selection.select_all(&keys);
        }
        cx.emit(CardListEvent::SelectionChanged);
        cx.notify();
    }

    pub fn set_groups(&mut self, groups: Vec<CardGroup<S>>, cx: &mut Context<Self>) {
        self.layout.sections.clear();
        self.cards.clear();
        for group in groups {
            let start = self.cards.len();
            let end = start + group.cards.len();
            let (section, cards) = group.section(start..end);
            self.cards.extend(cards);
            self.layout.sections.push(section);
        }
        if !self.remember_folds {
            let sections = &self.layout.sections;
            let shown = |key: &SharedString| sections.iter().any(|s| s.key == *key);
            self.layout.collapsed.retain(shown);
        }
        self.replace(cx);
    }

    /// Whether the group keyed `key` is folded, shown right now or not.
    pub fn is_collapsed(&self, key: &str) -> bool {
        self.layout.collapsed.contains(key)
    }

    pub fn set_collapsed(&mut self, key: &SharedString, collapsed: bool, cx: &mut Context<Self>) {
        let changed = if collapsed {
            self.layout.collapsed.insert(key.clone())
        } else {
            self.layout.collapsed.remove(key)
        };
        if changed {
            self.replace(cx);
        }
    }

    fn repack(&mut self) {
        self.layout.repack(
            self.cards.len(),
            self.presentation,
            self.columns(),
            self.font_scale,
            self.bottom_clearance,
        );
    }

    fn replace(&mut self, cx: &mut Context<Self>) {
        let active = self.active.and_then(|i| self.keys.get(i).cloned());
        self.repack();
        self.action_slots = self.cards.iter().map(S::action_slots).max().unwrap_or(0);
        self.keys = (0..self.layout.row_of.len())
            .map(|i| self.cards[self.layout.source(i)].core().key.clone())
            .collect();
        self.models = vec![None; self.keys.len()];
        self.loading = false;
        let before = self.selection.len();
        self.selection.set_disabled(
            self.cards
                .iter()
                .filter(|card| card.selection_disabled())
                .map(|card| card.core().key.clone()),
        );
        self.selection.retain(&self.keys);
        self.active = active.and_then(|key| self.keys.iter().position(|k| *k == key));
        if self.selection.len() != before {
            cx.emit(CardListEvent::SelectionChanged);
        }
        cx.notify();
    }

    pub fn set_loading(&mut self, loading: bool, cx: &mut Context<Self>) {
        self.loading = loading;
        cx.notify();
    }

    pub fn set_busy(&mut self, key: SharedString, busy: bool, cx: &mut Context<Self>) {
        let changed = if busy {
            self.busy.insert(key)
        } else {
            self.busy.remove(&key)
        };
        if changed {
            cx.notify();
        }
    }

    pub fn len(&self) -> usize {
        self.cards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    pub fn keys(&self) -> &[SharedString] {
        &self.keys
    }

    pub fn presentation(&self) -> Presentation {
        self.presentation
    }

    /// Switch list / grid (from the page's toggle; also emits the change so
    /// the page can persist it).
    pub fn set_presentation(&mut self, presentation: Presentation, cx: &mut Context<Self>) {
        if self.presentation != presentation {
            self.show_presentation(presentation, cx);
            cx.emit(CardListEvent::PresentationChanged(presentation));
        }
    }

    /// Take the presentation the settings now give this page. Nothing is
    /// emitted: a page that follows Central must not store a choice itself.
    pub fn show_presentation(&mut self, presentation: Presentation, cx: &mut Context<Self>) {
        if self.presentation == presentation {
            return;
        }
        let anchor = self.active.unwrap_or(0);
        self.presentation = presentation;
        self.repack();
        self.scroll_to(anchor);
        cx.notify();
    }

    pub fn active(&self) -> Option<usize> {
        self.active
    }

    /// Give the keyboard back to the card keyed `key`, or without it to the
    /// one now at `index` (else the last): its focused control went away.
    pub fn focus_card(
        &mut self,
        key: &str,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let found = self.keys.iter().position(|k| k.as_ref() == key);
        self.active = found.or_else(|| self.keys.len().checked_sub(1).map(|last| index.min(last)));
        if let Some(active) = self.active {
            self.scroll_to(active);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub fn scroll_handle(&self) -> &VirtualListScrollHandle {
        &self.scroll
    }

    pub fn bottom_clearance(&self) -> Pixels {
        self.bottom_clearance
    }

    /// Opt-in trailing scroll clearance so the final row can clear a floating bottom bar.
    pub fn set_bottom_clearance(&mut self, clearance: Pixels, cx: &mut Context<Self>) {
        let clearance = clearance.max(Pixels::ZERO);
        if self.bottom_clearance == clearance {
            return;
        }
        self.bottom_clearance = clearance;
        self.repack();
        cx.notify();
    }

    fn columns(&self) -> usize {
        match self.presentation {
            Presentation::List => 1,
            Presentation::Grid => self.columns,
        }
    }

    fn model(&mut self, index: usize) -> Rc<CardModel<S::Action>> {
        let language = self.language;
        self.models[index]
            .get_or_insert_with(|| {
                let mut model = self.cards[self.layout.source(index)].model(language);
                model
                    .actions
                    .retain(|item| (self.action_filter)(item.action, item.enabled));
                Rc::new(model)
            })
            .clone()
    }

    fn scroll_to(&self, index: usize) {
        let Some(&row) = self.layout.row_of.get(index) else {
            return;
        };
        self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
    }

    fn emit_action(&self, index: usize, action: S::Action, cx: &mut Context<Self>) {
        cx.emit(CardListEvent::Action {
            key: self.keys[index].clone(),
            action,
        });
    }

    fn emit_platform_toggle(
        &self,
        index: usize,
        platform_id: SharedString,
        cx: &mut Context<Self>,
    ) {
        cx.emit(CardListEvent::PlatformToggle {
            key: self.keys[index].clone(),
            platform_id,
        });
    }

    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.active = Some(index);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn toggle(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.selectable {
            self.selection.toggle(&self.keys[index]);
            cx.emit(CardListEvent::SelectionChanged);
        }
    }

    /// Shift: select from the anchor, or (with none yet) the active card.
    fn extend(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.selectable {
            self.selection.extend(&self.keys, self.active, index);
            cx.emit(CardListEvent::SelectionChanged);
        }
    }

    fn on_row_click(
        &mut self,
        index: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modifiers = event.modifiers();
        if modifiers.shift {
            self.extend(index, cx);
            self.activate(index, window, cx);
        } else if modifiers.secondary(cx) {
            self.toggle(index, cx);
            self.activate(index, window, cx);
        } else {
            self.activate(index, window, cx);
            if let Some(detail) = self.model(index).detail {
                self.emit_action(index, detail, cx);
            }
        }
    }

    fn on_box_click(
        &mut self,
        index: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.modifiers().shift {
            self.extend(index, cx);
        } else {
            self.toggle(index, cx);
        }
        self.activate(index, window, cx);
    }

    fn on_hover(&mut self, index: usize, hovered: bool, cx: &mut Context<Self>) {
        let next = if hovered {
            Some(index)
        } else if self.hovered == Some(index) {
            None
        } else {
            self.hovered
        };
        if next != self.hovered {
            self.hovered = next;
            cx.notify();
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Keys pressed on an action button inside the list are the button's.
        if !self.focus.is_focused(window) || self.keys.is_empty() {
            return;
        }
        let stroke = &event.keystroke;
        let modifiers = stroke.modifiers;
        let key = stroke.key.as_str();
        if let Some(nav) = Nav::from_key(key) {
            let Some(target) = self.layout.navigate(nav, self.active, self.columns()) else {
                return;
            };
            if modifiers.shift {
                self.extend(target, cx);
            }
            self.active = Some(target);
            self.scroll_to(target);
        } else {
            match (key, self.active) {
                ("space", Some(index)) if modifiers.shift => self.extend(index, cx),
                ("space", Some(index)) => self.toggle(index, cx),
                ("enter", Some(index)) => {
                    let model = self.model(index);
                    let primary = model.actions.first().filter(|a| a.enabled);
                    if let Some(action) = model.detail.or(primary.map(|a| a.action)) {
                        self.emit_action(index, action, cx);
                    }
                }
                ("a", _) if modifiers.secondary(cx) && self.selectable => {
                    self.selection.select_all(&self.keys);
                    cx.emit(CardListEvent::SelectionChanged);
                }
                ("escape", _) if self.selectable && !self.selection.is_empty() => {
                    self.selection.clear();
                    cx.emit(CardListEvent::SelectionChanged);
                }
                _ => return,
            }
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl<S: SelectableScenario> CardList<S> {
    /// Turn on multi-selection (checkboxes, Space, Shift ranges, the bar).
    pub fn selectable(mut self) -> Self {
        self.selectable = true;
        self
    }

    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    /// The selected keys in list order.
    pub fn selected_keys(&self) -> Vec<SharedString> {
        self.selection
            .ordered(&self.keys)
            .into_iter()
            .cloned()
            .collect()
    }

    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        if !self.selection.is_empty() {
            self.selection.clear();
            cx.emit(CardListEvent::SelectionChanged);
            cx.notify();
        }
    }

    /// After a partial mutation leave only affected failures selected.
    pub fn retain_selection(&mut self, keys: &[SharedString], cx: &mut Context<Self>) {
        let before = self.selection.len();
        self.selection.retain(keys);
        if self.selection.len() != before {
            cx.emit(CardListEvent::SelectionChanged);
            cx.notify();
        }
    }

    /// Leave exactly `keys` selected and bring the first one into view, out of
    /// a folded group if need be. Whether the list has all of them.
    pub fn select_only(&mut self, keys: &[SharedString], cx: &mut Context<Self>) -> bool {
        let wanted: HashSet<&SharedString> = keys.iter().collect();
        let folded = self.layout.collapsed.len();
        for section in &self.layout.sections {
            let mut cards = self.cards[section.source.clone()].iter();
            if cards.any(|card| wanted.contains(&card.core().key)) {
                self.layout.collapsed.remove(&section.key);
            }
        }
        if self.layout.collapsed.len() != folded {
            self.replace(cx);
        }
        let here = self.keys.iter().filter(|key| wanted.contains(key));
        let here: Vec<_> = here.cloned().collect();
        self.selection.clear();
        self.selection.select_all(&here);
        if let Some(first) = self.keys.iter().position(|key| wanted.contains(key)) {
            self.scroll_to(first);
        }
        cx.emit(CardListEvent::SelectionChanged);
        cx.notify();
        here.len() == wanted.len()
    }

    /// The page's Select results count includes collapsed rows. Reveal the
    /// matches so the entire resulting selection can be reviewed.
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        if self.selectable {
            let sections = &self.layout.sections;
            let shown = |key: &SharedString| sections.iter().any(|s| s.key == *key);
            let folded = self.layout.collapsed.len();
            self.layout.collapsed.retain(|key| !shown(key));
            if self.layout.collapsed.len() != folded {
                self.replace(cx);
            }
            self.selection.select_all(&self.keys);
            cx.emit(CardListEvent::SelectionChanged);
            cx.notify();
        }
    }
}
