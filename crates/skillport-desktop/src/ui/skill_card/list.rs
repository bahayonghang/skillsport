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
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    div, AnyElement, App, ClickEvent, Context, ElementId, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render,
    ScrollStrategy, SharedString, Styled as _, Window,
};
use gpui_base::ElementExt as _;

use super::card::SkillCard;
use super::groups::{CardGroup, Layout, Line, Section};
use super::layout::{grid_columns, Presentation};
use super::model::CardModel;
use super::scenario::{Scenario, SelectableScenario};
use super::selection::{bar_join, Nav, Selection};
use crate::i18n::{self, keys, t, Language};
use crate::perf;
use crate::theme::tokens::{radius, skill_card as geo, spacing};
use crate::theme::typography::{self, FontScale};
use crate::ui::{
    skeleton_rows, virtual_list, Button, IconName, Segmented, Skeleton, VirtualListScrollHandle,
};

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
        if self.layout.sections[index].collapsed {
            self.layout.sections[index].collapsed = false;
            self.replace(cx);
        }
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
        let previous = std::mem::take(&mut self.layout.sections);
        let collapsed: HashSet<_> = previous
            .into_iter()
            .filter(|s| s.collapsed)
            .map(|s| s.key)
            .collect();
        self.cards.clear();
        for group in groups {
            let start = self.cards.len();
            self.cards.extend(group.cards);
            self.layout.sections.push(Section {
                collapsed: collapsed.contains(&group.key),
                key: group.key,
                label: group.label,
                source: start..self.cards.len(),
            });
        }
        self.replace(cx);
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
        self.hovered = None;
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
        if self.presentation == presentation {
            return;
        }
        let anchor = self.active.unwrap_or(0);
        self.presentation = presentation;
        self.repack();
        self.scroll_to(anchor);
        cx.emit(CardListEvent::PresentationChanged(presentation));
        cx.notify();
    }

    pub fn active(&self) -> Option<usize> {
        self.active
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

    fn card(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> SkillCard<S> {
        let model = self.model(index);
        let key = self.keys[index].clone();
        let focused = self.focus.contains_focused(window, cx) && self.active == Some(index);
        let ring = focused && self.focus.is_focused(window) && window.last_input_was_keyboard();
        let view = cx.entity().downgrade();
        let (on_action, on_platform, on_click, on_hover, on_box) =
            (view.clone(), view.clone(), view.clone(), view.clone(), view);
        let mut card = SkillCard::<S>::from_model(("card", index), model.clone())
            .available_columns(self.columns)
            .presentation(self.presentation)
            .hovered(self.hovered == Some(index))
            .focus_within(focused, ring)
            .busy(self.busy.contains(&key))
            .on_action(move |action, _, cx| {
                on_action
                    .update(cx, |this, cx| this.emit_action(index, action, cx))
                    .ok();
            })
            .on_platform_toggle(move |platform_id, _, cx| {
                on_platform
                    .update(cx, |this, cx| {
                        this.emit_platform_toggle(index, platform_id, cx)
                    })
                    .ok();
            })
            .on_click(move |event, window, cx| {
                on_click
                    .update(cx, |this, cx| this.on_row_click(index, event, window, cx))
                    .ok();
            })
            .on_hover(move |hovered, _, cx| {
                on_hover
                    .update(cx, |this, cx| this.on_hover(index, hovered, cx))
                    .ok();
            });
        if self.selectable && model.selectable {
            let checked = self.selection.is_selected(&key);
            card = card.checkbox(checked, move |event, window, cx| {
                on_box
                    .update(cx, |this, cx| this.on_box_click(index, event, window, cx))
                    .ok();
            });
            if self.presentation == Presentation::List {
                let selection = &self.selection;
                let keys = &self.keys;
                card = card.bar(bar_join(
                    |i| self.layout.adjacent(index, i) && selection.is_selected(&keys[i]),
                    index,
                    keys.len(),
                ));
            }
        }
        card
    }

    fn render_rows(
        &mut self,
        rows: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        rows.map(|row| match self.layout.lines[row].clone() {
            Line::Heading(index) => {
                let group = &self.layout.sections[index];
                let key = group.key.clone();
                let icon = if group.collapsed {
                    IconName::ChevronRight
                } else {
                    IconName::ChevronDown
                };
                let view = cx.entity().downgrade();
                let controls = self.group_actions.as_ref().map(|render| {
                    let selected = self.cards[group.source.clone()]
                        .iter()
                        .all(|c| self.selection.is_selected(&c.core().key));
                    render(index, selected, cx)
                });
                let title = if controls.is_some() {
                    group.label.clone()
                } else {
                    format!("{}  {}", group.label, group.source.len()).into()
                };
                div()
                    .debug_selector(move || format!("skill-group-{key}"))
                    .w_full()
                    .h(geo::ROW_H)
                    .flex()
                    .items_center()
                    .px(geo::GRID_PAD)
                    .child(
                        div().flex_1().min_w_0().child(
                            Button::new(("skill-group", index), title)
                                .ghost()
                                .full_width()
                                .icon(icon)
                                .expanded(!group.collapsed)
                                .on_click(move |_, _, cx| {
                                    view.update(cx, |this, cx| {
                                        let group = &mut this.layout.sections[index];
                                        group.collapsed = !group.collapsed;
                                        this.replace(cx);
                                    })
                                    .ok();
                                }),
                        ),
                    )
                    .children(controls)
                    .into_any_element()
            }
            Line::Cards(items) if self.presentation == Presentation::List => {
                self.card(items.start, window, cx).into_any_element()
            }
            Line::Cards(items) => {
                let columns = self.columns;
                let filler = columns - items.len();
                div()
                    .flex()
                    .flex_row()
                    .gap(geo::GRID_GAP)
                    .w_full()
                    .h(Presentation::Grid.row_height_at(self.font_scale))
                    .px(geo::GRID_PAD)
                    .pb(geo::GRID_GAP)
                    .children(items.map(|index| self.card(index, window, cx)))
                    .children((0..filler).map(|_| div().flex_1().min_w(geo::GRID_MIN_W)))
                    .into_any_element()
            }
            Line::Spacer => div().w_full().h(self.bottom_clearance).into_any_element(),
        })
        .collect()
    }

    fn render_skeleton(&self) -> AnyElement {
        match self.presentation {
            Presentation::List => skeleton_rows(
                ElementId::Name(format!("{}-loading", self.id).into()),
                SKELETON_COUNT,
                geo::ROW_H,
            )
            .into_any_element(),
            Presentation::Grid => div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(geo::GRID_GAP)
                .p(geo::GRID_PAD)
                .children((0..SKELETON_COUNT).map(|_| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(spacing::SM)
                        .flex_1()
                        .min_w(geo::GRID_MIN_W)
                        .h(geo::grid_height(self.font_scale))
                        .p(geo::GRID_PAD)
                        .rounded(radius::CARD)
                        .child(Skeleton::new(geo::DOT * 3.).w(gpui::relative(0.5)))
                        .child(Skeleton::new(geo::DOT * 2.))
                        .child(Skeleton::new(geo::DOT * 2.).w(gpui::relative(0.7)))
                }))
                .into_any_element(),
        }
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

    /// The page's Select results count includes collapsed rows. Reveal the
    /// matches so the entire resulting selection can be reviewed.
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        if self.selectable {
            if self.layout.sections.iter().any(|section| section.collapsed) {
                for section in &mut self.layout.sections {
                    section.collapsed = false;
                }
                self.replace(cx);
            }
            self.selection.select_all(&self.keys);
            cx.emit(CardListEvent::SelectionChanged);
            cx.notify();
        }
    }
}

impl<S: Scenario> Render for CardList<S> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let language = i18n::language();
        if language != self.language {
            self.language = language;
            self.models.iter_mut().for_each(|model| *model = None);
        }
        let font_scale = typography::fonts().scale;
        if font_scale != self.font_scale {
            self.font_scale = font_scale;
            if self.presentation == Presentation::Grid {
                self.repack();
            }
        }
        let mut root = div()
            .id(self.id.clone())
            .key_context("SkillCardList")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .relative()
            .size_full();
        if let Some(listener) = perf::wheel_listener().filter(|_| self.perf_hooks) {
            root = root.on_scroll(listener);
        }
        if self.loading {
            return root.child(self.render_skeleton());
        }
        if self.cards.is_empty() {
            return root;
        }
        let count = self.cards.len();
        let sizes = self.layout.sizes.clone();
        let step = self.presentation.row_height_at(self.font_scale);
        if self.perf_hooks {
            perf::list_rendered(count, window, cx);
            perf::drive_autoscroll(&self.scroll, step * 3.0, window);
        }
        let list = virtual_list(
            cx.entity(),
            ElementId::Name(format!("{}-rows", self.id).into()),
            sizes,
            |this, rows, window, cx| this.render_rows(rows, window, cx),
        )
        .track_scroll(&self.scroll)
        .size_full();
        // The grid packs as many >= 260 px columns as the width allows; the
        // width is known after layout, so a change re-renders once the frame
        // is done (`defer`: a notify while drawing is dropped).
        let view = cx.entity().downgrade();
        let columns = self.columns;
        root.child(list).on_prepaint(move |bounds, _, cx| {
            let fit = grid_columns((bounds.size.width - geo::GRID_PAD * 2.).max(Pixels::ZERO));
            if fit != columns {
                cx.defer(move |cx| {
                    view.update(cx, |this, cx| {
                        this.columns = fit;
                        if this.presentation == Presentation::Grid {
                            this.repack();
                        }
                        cx.notify();
                    })
                    .ok();
                });
            }
        })
    }
}

/// The presentation switch for a page header ("List" / "Grid").
pub fn presentation_toggle(
    id: impl Into<gpui::ElementId>,
    current: Presentation,
    on_change: impl Fn(Presentation, &mut Window, &mut App) + 'static,
) -> Segmented {
    Segmented::new(id, t(keys::skillCard::presentation))
        .items([t(keys::skillCard::list), t(keys::skillCard::grid)])
        .selected(current.index())
        .on_change(move |index, window, cx| on_change(Presentation::ALL[index.min(1)], window, cx))
}
