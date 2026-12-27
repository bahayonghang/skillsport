//! Drawing a [`CardModel`] as a 40 px list row or a 112 px grid card
//! (`DESIGN.md` "Skill List & Cards"). Scenario-agnostic: everything comes
//! from the model and the interaction flags in [`Parts`].

use std::rc::Rc;

use gpui::{
    div, AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window,
};

use super::super::button::ClickHandler;
use super::super::icon::Icon;
use super::super::state::{self, Preview};
use super::super::status::Tone;
use super::super::tooltip::flat_tooltip;
use super::columns::{column, RowColumns};
use super::controls;
use super::layout::Presentation;
use super::model::{visible, CardModel, Chip, Dots, Summary};
use super::selection::BarJoin;
use crate::i18n::{keys, t, t_with};
use crate::theme;
use crate::theme::tokens::{radius, size, skill_card as geo, spacing, Tint, Tokens};
use crate::theme::typography::{TextRole, TypographyExt as _};

/// How much faster the source chip shrinks than the name.
const SOURCE_SHRINK: f32 = 8.;

/// Runs one of the card's actions.
pub type ActionHandler<A> = Rc<dyn Fn(A, &mut Window, &mut App)>;
/// Toggles a skill on one platform from the grid footer.
pub type PlatformToggleHandler = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;
/// Pointer entered (`true`) or left the card.
pub type HoverHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// A card's model plus how it is being interacted with.
pub(super) struct Parts<A: 'static> {
    pub id: ElementId,
    pub model: Rc<CardModel<A>>,
    /// Available width in grid columns. List rows share the list's measurement.
    pub columns: usize,
    /// The optional columns of the List row.
    pub list_columns: RowColumns,
    /// Action slots to reserve in the List row (at least its own actions).
    pub action_slots: usize,
    /// `Some(checked)` when the card shows its checkbox.
    pub checked: Option<bool>,
    pub on_toggle: Option<ClickHandler>,
    pub on_action: Option<ActionHandler<A>>,
    pub on_platform_toggle: Option<PlatformToggleHandler>,
    pub on_click: Option<ClickHandler>,
    pub on_hover: Option<HoverHandler>,
    pub bar: BarJoin,
    pub hovered: bool,
    /// Keyboard focus is on this card or inside it: reveal the actions and
    /// put them in the Tab order.
    pub focus_within: bool,
    /// Draw the keyboard focus ring.
    pub ring: bool,
    pub preview: Preview,
}

impl<A: Copy + 'static> Parts<A> {
    pub(super) fn selected(&self) -> bool {
        self.checked == Some(true)
    }

    pub(super) fn hovered(&self) -> bool {
        self.hovered || self.preview == Preview::Hover
    }

    fn ring(&self) -> bool {
        self.ring || self.preview == Preview::FocusVisible
    }

    /// Secondary actions show on hover, keyboard focus within, or selection.
    pub(super) fn revealed(&self) -> bool {
        self.hovered() || self.focus_within || self.ring() || self.selected()
    }

    pub(super) fn root(&self, tokens: &Tokens) -> Stateful<Div> {
        let key = self.model.key.clone();
        let mut root = div()
            .id(self.id.clone())
            .debug_selector(move || format!("skill-card-{key}"))
            .role(Role::ListItem)
            .aria_label(self.model.name.clone())
            .relative()
            .flex_shrink_0();
        if self.model.detail.is_some() {
            root = root.cursor_pointer();
        }
        if let Some(on_click) = self.on_click.clone() {
            root = root.on_click(move |event, window, cx| on_click(event, window, cx));
        }
        if let Some(on_hover) = self.on_hover.clone() {
            root = root.on_hover(move |hovered: &bool, window, cx| on_hover(*hovered, window, cx));
        }
        if self.ring() {
            root = root.shadow(state::ring(tokens.accent));
        }
        root
    }
}

/// A list row: bar, checkbox, name + source + read-only mark + summary, the
/// scenario's columns, actions (`DESIGN.md` "List 行").
pub(super) fn list_row<A: Copy + 'static>(parts: Parts<A>, cx: &mut App) -> Stateful<Div> {
    let tokens = theme::tokens(cx);
    let model = parts.model.clone();
    let bg = if parts.selected() {
        tokens.selection
    } else if parts.hovered() {
        tokens.hover
    } else {
        Tint::TRANSPARENT
    };
    // Prioritize identity, selection and actions.
    let compact = parts.columns == 1;
    parts
        .root(&tokens)
        .flex()
        .flex_row()
        .items_center()
        .gap(spacing::SM)
        .w_full()
        .h(geo::ROW_H)
        .px(spacing::ROW_X)
        .border_b_1()
        .border_color(tokens.divider)
        .bg(bg)
        .children(bar(parts.bar, &model.key, &tokens))
        .children(controls::checkbox(&parts, &tokens))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(spacing::SM)
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .child(name(&parts, TextRole::Body, &tokens).max_w(geo::NAME_MAX_W))
                .children(
                    model
                        .source
                        .as_ref()
                        .filter(|_| !compact || !model.selectable)
                        .map(|c| {
                            let key = model.key.clone();
                            chip("source", c, geo::STATUS_W, &tokens)
                                .debug_selector(move || format!("skill-card-source-{key}"))
                                .min_w_0()
                                .flex_shrink(SOURCE_SHRINK)
                        }),
                )
                .children(model.read_only.as_ref().map(|c| {
                    let key = model.key.clone();
                    chip("read-only", c, geo::STATUS_W, &tokens)
                        .debug_selector(move || format!("skill-card-read-only-{key}"))
                        .min_w_0()
                        .flex_shrink(SOURCE_SHRINK)
                }))
                .children(model.summary.as_ref().map(|s| {
                    let key = model.key.clone();
                    summary(s, model.full_text_tooltips, &tokens)
                        .debug_selector(move || format!("skill-card-summary-{key}"))
                        .flex_1()
                        .truncate()
                })),
        )
        .children(
            parts
                .list_columns
                .iter()
                .map(|(kind, width)| column(*kind, *width, &model, &tokens)),
        )
        .child(controls::actions(&parts, Presentation::List))
}

/// The 3 px selection bar; contiguous rows join (`desktop-shell-settings.md`).
fn bar(join: BarJoin, key: &SharedString, tokens: &Tokens) -> Option<Div> {
    let base = || {
        let key = key.clone();
        div()
            .debug_selector(move || format!("skill-card-bar-{key}"))
            .absolute()
            .left_0()
            .w(geo::BAR_W)
            .bg(tokens.accent)
    };
    Some(match join {
        BarJoin::None => return None,
        BarJoin::Single => base()
            .top(geo::BAR_INSET)
            .bottom(geo::BAR_INSET)
            .rounded(radius::PILL),
        BarJoin::First => base()
            .top(geo::BAR_INSET)
            .bottom(-geo::DIVIDER)
            .rounded_t(radius::PILL),
        BarJoin::Middle => base().top_0().bottom(-geo::DIVIDER),
        BarJoin::Last => base()
            .top_0()
            .bottom(geo::BAR_INSET)
            .rounded_b(radius::PILL),
    })
}

/// The name; a link to the detail view when the scenario has one.
pub(super) fn name<A: Copy + 'static>(
    parts: &Parts<A>,
    role: TextRole,
    tokens: &Tokens,
) -> Stateful<Div> {
    let model = &parts.model;
    let key = model.key.clone();
    let mut name = div()
        .id("name")
        .debug_selector(move || format!("skill-card-name-{key}"))
        .min_w_0()
        .truncate()
        .text_role(role)
        .semibold()
        .text_color(tokens.ink)
        .child(model.name.clone());
    if model.full_text_tooltips {
        let full = model.name.clone();
        name = name.tooltip(move |window, cx| flat_tooltip(full.clone(), window, cx));
    }
    if let Some(detail) = model.detail {
        let accent = tokens.accent_text;
        let has_root_click = parts.on_click.is_some();
        let on_action = parts.on_action.clone();
        name = name
            .role(Role::Link)
            .aria_label(t_with(
                keys::central::viewDetailsLabel,
                &[("name", &model.name)],
            ))
            .cursor_pointer()
            .hover(move |style| style.text_color(accent))
            .on_click(move |event, window, cx| {
                let modifiers = event.modifiers();
                if modifiers.shift || modifiers.secondary(cx) {
                    return;
                }
                if !event.is_keyboard() && has_root_click {
                    return;
                }
                cx.stop_propagation();
                if let Some(handler) = &on_action {
                    handler(detail, window, cx);
                }
            });
    }
    name
}

fn summary(summary: &Summary, full: bool, tokens: &Tokens) -> Stateful<Div> {
    let text = div()
        .id("summary")
        .min_w_0()
        .text_role(if summary.mono {
            TextRole::Code
        } else {
            TextRole::Meta
        })
        .text_color(tokens.muted)
        .child(summary.text.clone());
    explain_summary(text, summary, full)
}

/// What hovering the summary says: that it is an AI summary, and with `full`
/// the text its lines cut off.
pub(super) fn explain_summary(
    mut text: Stateful<Div>,
    summary: &Summary,
    full: bool,
) -> Stateful<Div> {
    let label = summary.ai.then(|| t(keys::common::aiSummaryLabel));
    if let Some(label) = &label {
        text = text.aria_label(label.clone());
    }
    let tip: SharedString = match (label, full) {
        (Some(label), true) => format!("{label} · {}", summary.text).into(),
        (Some(label), false) => label,
        (None, true) => summary.text.clone(),
        (None, false) => return text,
    };
    text.tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx))
}

/// A wash chip with an optional glyph; truncates, the tooltip has the rest.
pub(super) fn chip(
    id: impl Into<ElementId>,
    chip: &Chip,
    max_w: Pixels,
    tokens: &Tokens,
) -> Stateful<Div> {
    let (wash, ink) = chip.tone.colors(tokens);
    let tip = chip.tooltip.clone().unwrap_or_else(|| chip.label.clone());
    div()
        .id(id.into())
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(spacing::XS)
        .min_h(size::BADGE_H)
        .max_w(max_w)
        .px(spacing::SM)
        .rounded(radius::CHECK)
        .bg(wash)
        .text_color(ink)
        .text_role(if chip.mono {
            TextRole::Code
        } else {
            TextRole::Meta
        })
        .whitespace_nowrap()
        .tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx))
        .children(
            chip.icon
                .map(|glyph| Icon::new(glyph.icon()).size(size::CHECK_GLYPH)),
        )
        .child(div().min_w_0().truncate().child(chip.label.clone()))
}

/// Up to two tags, then "+N" naming the rest in its tooltip.
pub(super) fn tag_chips<A>(
    model: &CardModel<A>,
    limit: usize,
    max_w: Pixels,
    tokens: &Tokens,
) -> Vec<AnyElement> {
    let (shown, more) = visible(&model.tags, limit);
    let (wash, ink) = Tone::Neutral.colors(tokens);
    let tag = |id: ElementId, label: SharedString, tip: SharedString| {
        div()
            .id(id)
            .flex()
            .flex_shrink_0()
            .items_center()
            .min_h(size::BADGE_H)
            .max_w(max_w)
            .px(spacing::SM)
            .rounded(radius::CHECK)
            .bg(wash)
            .text_color(ink)
            .text_role(TextRole::Meta)
            .tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx))
            .child(div().min_w_0().truncate().child(label))
    };
    let mut chips = Vec::with_capacity(shown.len() + usize::from(more > 0));
    for (i, label) in shown.iter().enumerate() {
        let key = model.key.clone();
        chips.push(
            tag(("tag", i).into(), label.clone(), label.clone())
                .debug_selector(move || format!("skill-card-tag-{key}-{i}"))
                .into_any_element(),
        );
    }
    if more > 0 {
        let count = more.to_string();
        let rest = model.tags[shown.len()..].join(", ");
        chips.push(
            tag(
                "tags-more".into(),
                t_with(keys::skillCard::moreTags, &[("count", &count)]),
                t_with(keys::skillCard::moreTagsLabel, &[("tags", &rest)]),
            )
            .into_any_element(),
        );
    }
    chips
}

pub(super) fn platform_names<A>(model: &CardModel<A>) -> String {
    model
        .platforms
        .iter()
        .map(|p| p.name.as_ref())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Install dots (6 px each, at most six) or the count, with the platform
/// names in the tooltip.
pub(super) fn dots<A>(model: &CardModel<A>, tokens: &Tokens) -> Option<AnyElement> {
    let group = || {
        let names = platform_names(model);
        let tip = t_with(keys::skillCard::installedOn, &[("platforms", &names)]);
        let key = model.key.clone();
        div()
            .id("dots")
            .debug_selector(move || format!("skill-card-dots-{key}"))
            .flex()
            .flex_row()
            .items_center()
            .gap(geo::DOT_GAP)
            .flex_grow_1()
            .h(size::BADGE_H)
            .aria_label(tip.clone())
            .tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx))
    };
    let group = match model.dots() {
        Dots::None => return None,
        Dots::Dots(n) => group()
            .children((0..n).map(|_| div().size(geo::DOT).rounded(radius::PILL).bg(tokens.accent))),
        Dots::Count(n) => {
            let count = n.to_string();
            group()
                .text_role(TextRole::Meta)
                .text_color(tokens.muted)
                .child(t_with(keys::skillCard::platformCount, &[("count", &count)]))
        }
    };
    Some(group.into_any_element())
}
