//! Drawing a [`CardModel`] as a 40 px list row or a 112 px grid card
//! (`DESIGN.md` "Skill List & Cards"). Scenario-agnostic: everything comes
//! from the model and the interaction flags in [`Parts`].

use std::rc::Rc;

use gpui::{
    accesskit::Toggled, div, AnyElement, App, ClickEvent, Div, ElementId, InteractiveElement as _,
    IntoElement, ParentElement as _, Role, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window,
};

use super::super::button::{ClickHandler, IconButton};
use super::super::icon::{Icon, IconName};
use super::super::menu::{Menu, MenuItem};
use super::super::state::{self, Preview};
use super::super::status::Tone;
use super::super::toggle::checkbox_box;
use super::super::tooltip::flat_tooltip;
use super::model::{
    install_dots, visible, ActionSpec, CardModel, Chip, Dots, Summary, MAX_PLATFORM_ICONS, MAX_TAGS,
};
use super::selection::BarJoin;
use crate::i18n::{keys, t, t_with};
use crate::theme;
use crate::theme::tokens::{radius, size, skill_card as geo, spacing, Tint, Tokens};
use crate::theme::typography::{TextRole, TypographyExt as _};

/// How much faster the source chip shrinks than the name.
const SOURCE_SHRINK: f32 = 8.;

/// Runs one of the card's actions.
pub type ActionHandler<A> = Rc<dyn Fn(A, &mut Window, &mut App)>;
/// Pointer entered (`true`) or left the card.
pub type HoverHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// A card's model plus how it is being interacted with.
pub(super) struct Parts<A: 'static> {
    pub id: ElementId,
    pub model: Rc<CardModel<A>>,
    /// Available width in grid columns. List rows share the list's measurement.
    pub columns: usize,
    /// `Some(checked)` when the card shows its checkbox.
    pub checked: Option<bool>,
    pub on_toggle: Option<ClickHandler>,
    pub on_action: Option<ActionHandler<A>>,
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
    fn selected(&self) -> bool {
        self.checked == Some(true)
    }

    fn hovered(&self) -> bool {
        self.hovered || self.preview == Preview::Hover
    }

    fn ring(&self) -> bool {
        self.ring || self.preview == Preview::FocusVisible
    }

    /// Secondary actions show on hover, keyboard focus within, or selection.
    fn revealed(&self) -> bool {
        self.hovered() || self.focus_within || self.ring() || self.selected()
    }

    fn run(&self, action: A) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let handler = self.on_action.clone();
        move |_, window, cx| {
            cx.stop_propagation();
            if let Some(handler) = &handler {
                handler(action, window, cx);
            }
        }
    }

    fn root(&self, tokens: &Tokens) -> Stateful<Div> {
        let key = self.model.key.clone();
        let mut root = div()
            .id(self.id.clone())
            .debug_selector(move || format!("skill-card-{key}"))
            .role(Role::ListItem)
            .aria_label(self.model.name.clone())
            .relative()
            .flex_shrink_0();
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

/// A list row: bar, checkbox, name + source + summary, tags, install dots,
/// status, actions (`DESIGN.md` "列表行").
pub(super) fn list_row<A: Copy + 'static>(parts: Parts<A>, cx: &mut App) -> AnyElement {
    let tokens = theme::tokens(cx);
    let model = parts.model.clone();
    let bg = if parts.selected() {
        tokens.selection
    } else if parts.hovered() {
        tokens.hover
    } else {
        Tint::TRANSPARENT
    };
    let (tags, more) = visible(&model.tags, MAX_TAGS);
    // Prioritize identity, selection and actions. At one grid column even
    // empty metadata slots otherwise consume all the space for the name.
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
        .children(checkbox(&parts, &tokens))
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
                            chip("source", c, &tokens)
                                .debug_selector(move || format!("skill-card-source-{key}"))
                                .min_w_0()
                                .flex_shrink(SOURCE_SHRINK)
                        }),
                )
                .children(
                    model
                        .summary
                        .as_ref()
                        .map(|s| summary(s, &tokens).flex_1().truncate().into_any_element()),
                ),
        )
        .children((parts.columns >= 3).then(|| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(spacing::XS)
                .w(geo::TAGS_W)
                .flex_shrink_0()
                .overflow_hidden()
                .children(tag_chips(tags, more, &model.tags, &tokens))
        }))
        .children((!compact || model.status.is_none()).then(|| {
            div()
                .w(geo::DOTS_W)
                .flex_shrink_0()
                .children(dots(&model, &tokens))
        }))
        .children((!compact || model.status.is_some()).then(|| {
            div()
                .w(geo::STATUS_W)
                .flex_shrink_0()
                .overflow_hidden()
                .children(model.status.as_ref().map(|c| chip("status", c, &tokens)))
        }))
        .child(list_actions(&parts))
        .into_any_element()
}

/// A grid card: header (checkbox, title, source, actions + More), two-line
/// summary, footer (platform icons, meta chips, tags, status).
pub(super) fn grid_card<A: Copy + 'static>(parts: Parts<A>, cx: &mut App) -> AnyElement {
    let tokens = theme::tokens(cx);
    let model = parts.model.clone();
    // `selection` is for window / content backgrounds only; a selected card
    // keeps the hover wash and shows its checked box and accent edge.
    let bg = if parts.selected() || parts.hovered() {
        tokens.hover.over(tokens.card_bg)
    } else {
        tokens.card_bg
    };
    let edge = if parts.selected() {
        tokens.accent
    } else {
        tokens.border
    };
    let (tags, more) = visible(&model.tags, MAX_TAGS);
    parts
        .root(&tokens)
        .flex()
        .flex_col()
        .gap(spacing::XS)
        .flex_1()
        .min_w(geo::GRID_MIN_W)
        .h(geo::GRID_H)
        .p(geo::GRID_PAD)
        .rounded(radius::CARD)
        .border_1()
        .border_color(edge)
        .bg(bg)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(spacing::SM)
                .h(spacing::XL)
                .children(checkbox(&parts, &tokens))
                .child(name(&parts, TextRole::Title, &tokens))
                // The name keeps priority: the source chip gives way first
                // (a much larger shrink weight than the name's 1).
                .children(model.source.as_ref().map(|c| {
                    chip("source", c, &tokens)
                        .min_w_0()
                        .flex_shrink(SOURCE_SHRINK)
                }))
                .child(div().flex_1())
                .child(grid_actions(&parts)),
        )
        .child(
            div().flex_1().min_h_0().overflow_hidden().children(
                model
                    .summary
                    .as_ref()
                    .map(|s| summary(s, &tokens).line_clamp(2)),
            ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(spacing::SM)
                .h(size::BADGE_H)
                .children(platform_icons(&model, &tokens))
                // Meta chips and tags give way; the status stays whole.
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(spacing::SM)
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .children(
                            model
                                .chips
                                .iter()
                                .enumerate()
                                .map(|(i, c)| chip(("chip", i), c, &tokens).into_any_element()),
                        )
                        .children(tag_chips(tags, more, &model.tags, &tokens)),
                )
                .children(model.status.as_ref().map(|c| chip("status", c, &tokens))),
        )
        .into_any_element()
}

/// The 3 px selection bar; contiguous rows join (`desktop-shell-settings.md`).
fn bar(join: BarJoin, key: &SharedString, tokens: &Tokens) -> Option<Div> {
    let key = key.clone();
    let base = div()
        .debug_selector(move || format!("skill-card-bar-{key}"))
        .absolute()
        .left_0()
        .w(geo::BAR_W)
        .bg(tokens.accent);
    Some(match join {
        BarJoin::None => return None,
        BarJoin::Single => base
            .top(geo::BAR_INSET)
            .bottom(geo::BAR_INSET)
            .rounded(radius::PILL),
        BarJoin::First => base
            .top(geo::BAR_INSET)
            .bottom(-geo::DIVIDER)
            .rounded_t(radius::PILL),
        BarJoin::Middle => base.top_0().bottom(-geo::DIVIDER),
        BarJoin::Last => base.top_0().bottom(geo::BAR_INSET).rounded_b(radius::PILL),
    })
}

/// The row checkbox: a pointer target only. The list owns keyboard selection
/// (Space), so the box is not a Tab stop of its own.
fn checkbox<A: Copy + 'static>(parts: &Parts<A>, tokens: &Tokens) -> Option<AnyElement> {
    let checked = parts.checked?;
    let key = parts.model.key.clone();
    let mut target = div()
        .id("select")
        .debug_selector(move || format!("skill-card-select-{key}"))
        .role(Role::CheckBox)
        .aria_label(t_with(
            keys::skillCard::selectLabel,
            &[("name", &parts.model.name)],
        ))
        .aria_toggled(if checked {
            Toggled::True
        } else {
            Toggled::False
        })
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .size(spacing::XL)
        .child(checkbox_box(checked, false, parts.hovered(), tokens));
    if let Some(on_toggle) = parts.on_toggle.clone() {
        target = target.on_click(move |event, window, cx| {
            cx.stop_propagation();
            on_toggle(event, window, cx);
        });
    }
    Some(target.into_any_element())
}

/// The name; a link to the detail view when the scenario has one.
fn name<A: Copy + 'static>(parts: &Parts<A>, role: TextRole, tokens: &Tokens) -> Stateful<Div> {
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
    if let Some(detail) = model.detail {
        let accent = tokens.accent_text;
        name = name
            .role(Role::Link)
            .aria_label(t_with(
                keys::central::viewDetailsLabel,
                &[("name", &model.name)],
            ))
            .cursor_pointer()
            .hover(move |style| style.text_color(accent))
            .on_click(parts.run(detail));
    }
    name
}

fn summary(summary: &Summary, tokens: &Tokens) -> Stateful<Div> {
    let mut text = div()
        .id("summary")
        .min_w_0()
        .text_role(if summary.mono {
            TextRole::Code
        } else {
            TextRole::Meta
        })
        .text_color(tokens.muted)
        .child(summary.text.clone());
    if summary.ai {
        let label: SharedString = t(keys::common::aiSummaryLabel);
        text = text
            .aria_label(label.clone())
            .tooltip(move |window, cx| flat_tooltip(label.clone(), window, cx));
    }
    text
}

/// A wash chip with an optional glyph; truncates, the tooltip has the rest.
fn chip(id: impl Into<ElementId>, chip: &Chip, tokens: &Tokens) -> Stateful<Div> {
    let (wash, ink) = chip.tone.colors(tokens);
    let tip = chip.tooltip.clone().unwrap_or_else(|| chip.label.clone());
    div()
        .id(id.into())
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(spacing::XS)
        .h(size::BADGE_H)
        .max_w(geo::STATUS_W)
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
fn tag_chips(
    shown: &[SharedString],
    more: usize,
    all: &[SharedString],
    tokens: &Tokens,
) -> Vec<AnyElement> {
    let (wash, ink) = Tone::Neutral.colors(tokens);
    let tag = |id: ElementId, label: SharedString, tip: SharedString| {
        div()
            .id(id)
            .flex()
            .flex_shrink_0()
            .items_center()
            .h(size::BADGE_H)
            .max_w(geo::TAG_MAX_W)
            .px(spacing::SM)
            .rounded(radius::CHECK)
            .bg(wash)
            .text_color(ink)
            .text_role(TextRole::Meta)
            .tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx))
            .child(div().min_w_0().truncate().child(label))
            .into_any_element()
    };
    let mut chips: Vec<AnyElement> = shown
        .iter()
        .enumerate()
        .map(|(i, label)| tag(("tag", i).into(), label.clone(), label.clone()))
        .collect();
    if more > 0 {
        let count = more.to_string();
        let rest = all[shown.len()..].join(", ");
        chips.push(tag(
            "tags-more".into(),
            t_with(keys::skillCard::moreTags, &[("count", &count)]),
            t_with(keys::skillCard::moreTagsLabel, &[("tags", &rest)]),
        ));
    }
    chips
}

fn platform_names<A>(model: &CardModel<A>) -> String {
    model
        .platforms
        .iter()
        .map(|p| p.name.as_ref())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Install dots (6 px each, at most six) or the count, with the platform
/// names in the tooltip.
fn dots<A>(model: &CardModel<A>, tokens: &Tokens) -> Option<AnyElement> {
    let names = platform_names(model);
    let tip = t_with(keys::skillCard::installedOn, &[("platforms", &names)]);
    let group = div()
        .id("dots")
        .flex()
        .flex_row()
        .items_center()
        .gap(geo::DOT_GAP)
        .h(size::BADGE_H)
        .aria_label(tip.clone())
        .tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx));
    let group = match install_dots(model.platforms.len()) {
        Dots::None => return None,
        Dots::Dots(n) => group
            .children((0..n).map(|_| div().size(geo::DOT).rounded(radius::PILL).bg(tokens.accent))),
        Dots::Count(n) => {
            let count = n.to_string();
            group
                .text_role(TextRole::Meta)
                .text_color(tokens.muted)
                .child(t_with(keys::skillCard::platformCount, &[("count", &count)]))
        }
    };
    Some(group.into_any_element())
}

/// Grid footer: one 16 px tile per platform (its initial), at most six, then
/// "+N"; every name in the tooltip.
fn platform_icons<A>(model: &CardModel<A>, tokens: &Tokens) -> Option<AnyElement> {
    if model.platforms.is_empty() {
        return None;
    }
    let names = platform_names(model);
    let tip = t_with(keys::skillCard::installedOn, &[("platforms", &names)]);
    let (shown, more) = visible(&model.platforms, MAX_PLATFORM_ICONS);
    let count = more.to_string();
    Some(
        div()
            .id("platforms")
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(spacing::XS)
            .aria_label(tip.clone())
            .tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx))
            .children(shown.iter().map(|platform| {
                let initial: String = platform.name.chars().take(1).collect();
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(geo::PLATFORM_ICON)
                    .rounded(radius::CHECK)
                    .bg(tokens.tile_bg)
                    .border_1()
                    .border_color(tokens.border)
                    .text_role(TextRole::Meta)
                    .text_color(tokens.muted)
                    .child(initial)
            }))
            .children((more > 0).then(|| {
                div()
                    .text_role(TextRole::Meta)
                    .text_color(tokens.muted)
                    .child(t_with(keys::skillCard::moreTags, &[("count", &count)]))
            }))
            .into_any_element(),
    )
}

fn action_button<A: Copy + 'static>(
    parts: &Parts<A>,
    index: usize,
    spec: &ActionSpec<A>,
) -> IconButton {
    let label: SharedString = match &spec.tooltip {
        Some(why) => format!("{} — {why}", spec.label).into(),
        None => spec.label.clone(),
    };
    IconButton::new(("action", index), spec.icon.icon(), label)
        .disabled(!spec.enabled && !spec.busy)
        .loading(spec.busy)
        .tab_stop(parts.focus_within)
        .on_click(parts.run(spec.action))
}

/// Width of `slots` action slots.
fn slots_width(slots: usize) -> gpui::Pixels {
    let gaps = slots.saturating_sub(1) as f32;
    geo::ACTION_SLOT * slots as f32 + geo::ACTION_GAP * gaps
}

/// List actions: the primary one always, the rest only when revealed. The
/// area keeps its full width either way, so nothing shifts on hover.
fn list_actions<A: Copy + 'static>(parts: &Parts<A>) -> Stateful<Div> {
    let key = parts.model.key.clone();
    let revealed = parts.revealed();
    let actions = &parts.model.actions;
    div()
        .id("actions")
        .debug_selector(move || format!("skill-card-actions-{key}"))
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .justify_end()
        .gap(geo::ACTION_GAP)
        .w(slots_width(actions.len()))
        .children(actions.iter().enumerate().map(|(i, spec)| {
            let shown = (i == 0 || revealed).then(|| action_button(parts, i, spec));
            slot(&parts.model.key, i, shown)
        }))
}

/// One action slot: the control, or an empty box of the same size that keeps
/// the area's width while the actions are hidden.
fn slot(key: &SharedString, index: usize, control: Option<impl IntoElement>) -> Div {
    let key = key.clone();
    match control {
        Some(control) => div()
            .debug_selector(move || format!("skill-card-action-{key}-{index}"))
            .flex_shrink_0()
            .child(control),
        None => div()
            .debug_selector(move || format!("skill-card-hidden-{key}-{index}"))
            .size(geo::ACTION_SLOT)
            .flex_shrink_0(),
    }
}

/// Grid actions: the primary one and, when revealed, "More" with the rest.
fn grid_actions<A: Copy + 'static>(parts: &Parts<A>) -> Stateful<Div> {
    let key = parts.model.key.clone();
    let actions = &parts.model.actions;
    let more = actions.len() > 1;
    let mut area = div()
        .id("actions")
        .debug_selector(move || format!("skill-card-actions-{key}"))
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .justify_end()
        .gap(geo::ACTION_GAP)
        .w(slots_width(actions.len().min(1) + usize::from(more)))
        .children(
            actions
                .first()
                .map(|spec| slot(&parts.model.key, 0, Some(action_button(parts, 0, spec)))),
        );
    if more {
        let menu = parts.revealed().then(|| more_menu(parts));
        area = area.child(slot(&parts.model.key, 1, menu));
    }
    area
}

fn more_menu<A: Copy + 'static>(parts: &Parts<A>) -> impl IntoElement {
    let name = &parts.model.name;
    let label = t_with(keys::skillCard::moreActionsLabel, &[("name", name)]);
    let items = parts.model.actions[1..]
        .iter()
        .enumerate()
        .map(|(i, spec)| {
            let handler = parts.on_action.clone();
            let action = spec.action;
            MenuItem::new(("more-item", i), spec.label.clone(), move |window, cx| {
                if let Some(handler) = &handler {
                    handler(action, window, cx);
                }
            })
            .icon(spec.icon.icon())
            .danger(spec.danger)
            .disabled(!spec.enabled)
        })
        .collect();
    Menu::new(
        "more",
        IconButton::new("more-trigger", IconName::Ellipsis, label.clone())
            .tab_stop(parts.focus_within),
        items,
    )
    .label(label)
}
