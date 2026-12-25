//! [`SkillCard`]: one card of any scenario, as a list row or a grid card.

use std::marker::PhantomData;
use std::rc::Rc;

use gpui::{
    App, ClickEvent, Div, ElementId, IntoElement, RenderOnce, SharedString, Stateful, Window,
};

use super::columns::{self, RowColumns};
use super::layout::Presentation;
use super::model::CardModel;
use super::render::{self, Parts};
use super::render_grid;
use super::scenario::{Scenario, SelectableScenario};
use super::selection::BarJoin;
use crate::i18n;
use crate::theme::typography;
use crate::ui::Preview;

/// One skill card. The scenario type decides the fields and actions it can
/// have (see [`Scenario`]); [`CardList`](super::CardList) renders many of
/// them with selection and keyboard navigation.
#[derive(IntoElement)]
pub struct SkillCard<S: Scenario> {
    parts: Parts<S::Action>,
    presentation: Presentation,
    _scenario: PhantomData<fn() -> S>,
}

impl<S: Scenario> SkillCard<S> {
    /// A card for `card`, localized in the current UI language.
    pub fn new(card: S) -> Self {
        let key = card.core().key.clone();
        Self::from_model(key, Rc::new(card.model(i18n::language())))
    }

    /// A card for an already built model (the list caches models).
    pub(super) fn from_model(id: impl Into<ElementId>, model: Rc<CardModel<S::Action>>) -> Self {
        Self {
            parts: Parts {
                id: id.into(),
                model,
                columns: 3,
                list_columns: columns::all::<S>(typography::fonts().scale),
                action_slots: 0,
                checked: None,
                on_toggle: None,
                on_action: None,
                on_platform_toggle: None,
                on_click: None,
                on_hover: None,
                bar: BarJoin::None,
                hovered: false,
                focus_within: false,
                ring: false,
                preview: Preview::Live,
            },
            presentation: Presentation::List,
            _scenario: PhantomData,
        }
    }

    pub fn key(&self) -> &SharedString {
        &self.parts.model.key
    }

    pub fn presentation(mut self, presentation: Presentation) -> Self {
        self.presentation = presentation;
        self
    }

    /// What the list measured: how many grid cards fit side by side, the
    /// List columns of this row, and the action slots all rows reserve.
    pub(super) fn measured(
        mut self,
        columns: usize,
        list_columns: RowColumns,
        action_slots: usize,
    ) -> Self {
        self.parts.columns = columns;
        self.parts.list_columns = list_columns;
        self.parts.action_slots = action_slots;
        self
    }

    /// Runs the scenario's actions (the buttons, the More menu, the name).
    pub fn on_action(
        mut self,
        handler: impl Fn(S::Action, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.parts.on_action = Some(Rc::new(handler));
        self
    }

    /// Toggles a skill on one platform from the grid footer.
    pub fn on_platform_toggle(
        mut self,
        handler: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.parts.on_platform_toggle = Some(Rc::new(handler));
        self
    }

    /// A click anywhere on the card that no control took.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.parts.on_click = Some(Rc::new(handler));
        self
    }

    pub fn on_hover(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.parts.on_hover = Some(Rc::new(handler));
        self
    }

    /// How the list row's selection bar meets its neighbours.
    pub fn bar(mut self, bar: BarJoin) -> Self {
        self.parts.bar = bar;
        self
    }

    /// The pointer is over the card (the list tracks it).
    pub fn hovered(mut self, hovered: bool) -> Self {
        self.parts.hovered = hovered;
        self
    }

    /// Keyboard focus is on the card or inside it: actions show and join the
    /// Tab order. `ring` also draws the focus ring.
    pub fn focus_within(mut self, focus_within: bool, ring: bool) -> Self {
        self.parts.focus_within = focus_within;
        self.parts.ring = ring;
        self
    }

    /// Every action unavailable (a job on this skill is running).
    pub fn busy(mut self, busy: bool) -> Self {
        if busy {
            let mut model = (*self.parts.model).clone();
            model.set_busy();
            self.parts.model = Rc::new(model);
        }
        self
    }

    /// Gallery only: pin the hover or focus look.
    pub fn preview(mut self, preview: Preview) -> Self {
        self.parts.preview = preview;
        self
    }

    /// The List row itself, for a list that sets its width.
    pub(super) fn into_row(self, cx: &mut App) -> Stateful<Div> {
        render::list_row(self.parts, cx)
    }

    /// The checkbox, without the scenario check (the list checks it once).
    pub(super) fn checkbox(
        mut self,
        checked: bool,
        on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.parts.checked = Some(checked);
        self.parts.on_toggle = Some(Rc::new(on_toggle));
        self
    }
}

impl<S: SelectableScenario> SkillCard<S> {
    /// Show the selection checkbox, `checked` or not. Only scenarios that can
    /// be multi-selected have this method.
    pub fn selection(
        self,
        checked: bool,
        on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.checkbox(checked, on_toggle)
    }
}

impl<S: Scenario> RenderOnce for SkillCard<S> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        match self.presentation {
            Presentation::List => self.into_row(cx).into_any_element(),
            Presentation::Grid => render_grid::grid_card(self.parts, window, cx),
        }
    }
}
