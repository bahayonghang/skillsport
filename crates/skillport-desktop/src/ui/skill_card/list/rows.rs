//! Drawing the rows a [`CardList`] has in view: cards with their handlers,
//! group headings, skeletons and the measured grid columns.

use std::ops::Range;

use gpui::{
    div, AnyElement, App, Context, ElementId, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, Styled as _, Window,
};
use gpui_base::ElementExt as _;

use super::super::card::SkillCard;
use super::super::columns;
use super::super::groups::Line;
use super::super::layout::{grid_columns, Presentation};
use super::super::scenario::Scenario;
use super::super::selection::bar_join;
use super::{CardList, SKELETON_COUNT};
use crate::i18n::{self, keys, t};
use crate::perf;
use crate::theme::tokens::{radius, skill_card as geo, spacing};
use crate::theme::typography;
use crate::ui::{
    skeleton_rows, virtual_list, Button, IconName, ListRow, MenuItem, PageHeader, Segmented,
    Skeleton,
};

fn fitted_columns(width: Pixels) -> usize {
    grid_columns((width - geo::GRID_PAD * 2.).max(Pixels::ZERO))
}

impl<S: Scenario> CardList<S> {
    pub(crate) fn prime_width(&mut self, width: Pixels) {
        let fit = fitted_columns(width);
        if self.columns != fit {
            self.columns = fit;
            if self.presentation == Presentation::Grid {
                self.repack();
            }
        }
    }

    fn card(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> SkillCard<S> {
        let model = self.model(index);
        let key = self.keys[index].clone();
        let focused = self.focus.contains_focused(window, cx) && self.active == Some(index);
        let ring = focused && self.focus.is_focused(window) && window.last_input_was_keyboard();
        let view = cx.entity().downgrade();
        let (on_action, on_platform, on_click, on_hover, on_box) =
            (view.clone(), view.clone(), view.clone(), view.clone(), view);
        let (list_columns, action_slots) = if S::FIXED_COLUMNS {
            (columns::central(self.columns, model.status.is_some()), 0)
        } else {
            (self.list_columns.clone(), self.action_slots)
        };
        let mut card = SkillCard::<S>::from_model(("card", index), model.clone())
            .measured(self.columns, list_columns, action_slots)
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
    ) -> Vec<ListRow> {
        rows.map(|row| match self.layout.lines[row].clone() {
            Line::Heading(index) => {
                let group = &self.layout.sections[index];
                let (key, tag) = (group.key.clone(), group.key.clone());
                let collapsed = self.layout.collapsed.contains(&key);
                let icon = if collapsed {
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
                let title = if controls.is_some() || !group.counted {
                    group.label.clone()
                } else {
                    format!("{}  {}", group.label, group.source.len()).into()
                };
                div()
                    .debug_selector(move || format!("skill-group-{tag}"))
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
                                .expanded(!collapsed)
                                .on_click(move |_, _, cx| {
                                    view.update(cx, |this, cx| {
                                        let folded = this.is_collapsed(&key);
                                        this.set_collapsed(&key, !folded, cx);
                                    })
                                    .ok();
                                }),
                        ),
                    )
                    .children(controls)
                    .into()
            }
            Line::Note(index) => {
                let note = self.layout.sections[index].note.clone();
                div()
                    .w_full()
                    .h(geo::ROW_H)
                    .px(geo::GRID_PAD)
                    .children(note.map(|draw| draw(window, cx)))
                    .into()
            }
            Line::Cards(items) if self.presentation == Presentation::List => {
                self.card(items.start, window, cx).into_row(cx).into()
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
                    // The box of a card, so that a short row keeps the columns.
                    .children((0..filler).map(|_| {
                        div()
                            .flex_1()
                            .min_w(geo::GRID_MIN_W)
                            .p(geo::GRID_PAD)
                            .border_1()
                    }))
                    .into()
            }
            Line::Spacer => div().w_full().h(self.bottom_clearance).into(),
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
        // GPUI reports hover only when it changes and forgets a row once a
        // frame is drawn without it. Do the same: new cards do not end the
        // hover of a mouse that rests.
        let drawn = if self.loading { 0 } else { self.keys.len() };
        self.hovered = self.hovered.filter(|index| *index < drawn);
        if self.loading {
            return root.child(self.render_skeleton());
        }
        let count = self.cards.len();
        if count == 0 && self.layout.sections.iter().all(|s| s.note.is_none()) {
            return root;
        }
        let sizes = self.layout.sizes.clone();
        let step = self.presentation.row_height_at(self.font_scale);
        if self.perf_hooks && count > 0 {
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
        // The grid packs as many >= 320 px columns as the width allows, and a
        // list row the declared columns that fit; the width is known after
        // layout, so a change re-renders once the frame is done (`defer`: a
        // notify while drawing is dropped).
        let view = cx.entity().downgrade();
        let columns = self.columns;
        let list_columns = self.list_columns.clone();
        let action_slots = self.action_slots;
        root.child(list).on_prepaint(move |bounds, _, cx| {
            let fit = fitted_columns(bounds.size.width);
            let row = if S::FIXED_COLUMNS {
                // These rows use columns::central(fit, status) in card().
                Vec::new()
            } else {
                columns::fit(S::LIST_COLUMNS, bounds.size.width, action_slots, font_scale)
            };
            if fit != columns || row != list_columns {
                cx.defer(move |cx| {
                    view.update(cx, |this, cx| {
                        this.columns = fit;
                        this.list_columns = row;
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

/// The width of [`presentation_toggle`], for a header that folds.
pub fn presentation_toggle_width(window: &Window, cx: &App) -> Pixels {
    let text = |key| PageHeader::measure_text_width(&t(key), window, cx);
    spacing::XS * 4.0
        + spacing::MD * 4.0
        + text(keys::skillCard::list)
        + text(keys::skillCard::grid)
}

/// Stands in for [`presentation_toggle`] in the menu of a folded header.
pub fn presentation_item<S: Scenario>(
    current: Presentation,
    list: Entity<CardList<S>>,
) -> MenuItem {
    use keys::central::actions as a;
    let (next, label) = match current {
        Presentation::List => (Presentation::Grid, a::switchToGrid),
        Presentation::Grid => (Presentation::List, a::switchToList),
    };
    MenuItem::new("overflow-presentation", t(label), move |_, cx| {
        list.update(cx, |list, cx| list.set_presentation(next, cx))
    })
}
