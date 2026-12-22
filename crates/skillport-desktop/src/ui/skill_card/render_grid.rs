//! Four-band grid card renderer (`DESIGN.md` "Skill List & Cards", UI-06):
//! Band 1 (checkbox + uncluttered readable title + actions),
//! Band 2 (3-line body description / AI summary),
//! Band 3 (single-line status chip, meta/tags + quick `+` add-tag button),
//! Band 4 (1 px top divider footer with repo color dot/source + circular `PlatformIcon` toggles).

use gpui::{
    accesskit::Toggled, div, AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Role, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window,
};
use gpui_base::A11yDisabledExt as _;

use super::super::icon::{Icon, IconName};
use super::super::platform_icon::{PlatformIcon, PlatformIconState};
use super::super::state;
use super::super::tooltip::flat_tooltip;
use super::model::{visible, CardModel, Chip, Summary, MAX_GRID_TAGS, MAX_PLATFORM_ICONS};
use super::render::{checkbox, chip, grid_actions, name, platform_names, tag_chips, Parts};
use super::scenario::PlatformToggle;
use crate::i18n::{keys, t, t_with};
use crate::theme;
use crate::theme::tokens::{radius, size, skill_card as geo, spacing, Tokens};
use crate::theme::typography::{self, TextRole, TypographyExt as _};

/// A 4-band grid card scaled cleanly with [`typography::FontScale`].
pub(super) fn grid_card<A: Copy + 'static>(
    parts: Parts<A>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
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
    let scale = typography::fonts().scale;
    let show_tag_band = model.status.is_some()
        || !model.tags.is_empty()
        || !model.chips.is_empty()
        || model.add_tag.is_some();

    parts
        .root(&tokens)
        .flex()
        .flex_col()
        .gap(spacing::SM)
        .flex_1()
        .min_w(geo::GRID_MIN_W)
        .h(geo::grid_height(scale))
        .p(geo::GRID_PAD)
        .rounded(radius::CARD)
        .border_1()
        .border_color(edge)
        .bg(bg)
        .child(band_header(&parts, &tokens))
        .child(band_body(&model, &tokens))
        .children(show_tag_band.then(|| band_tags(&parts, &model, &tokens, window, cx)))
        .child(band_footer(&parts, &model, &tokens, window, cx))
        .into_any_element()
}

/// Band 1: checkbox + full readable title (no source/status chip competing) + actions.
fn band_header<A: Copy + 'static>(parts: &Parts<A>, tokens: &Tokens) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(spacing::SM)
        .min_h(geo::ACTION_SLOT)
        .children(checkbox(parts, tokens))
        .child(name(parts, TextRole::Title, tokens).flex_1())
        .child(grid_actions(parts))
}

/// Band 2: 3-line readable description or AI summary.
fn band_body<A>(model: &CardModel<A>, tokens: &Tokens) -> Div {
    let key = model.key.clone();
    div()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .children(model.summary.as_ref().map(|s| {
            grid_summary(s, &key, tokens)
                .line_clamp(3)
                .into_any_element()
        }))
}

fn grid_summary(summary: &Summary, key: &SharedString, tokens: &Tokens) -> Stateful<Div> {
    let key = key.clone();
    let mut text = div()
        .id("summary")
        .debug_selector(move || format!("skill-card-summary-{key}"))
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .text_role(if summary.mono {
            TextRole::Code
        } else {
            TextRole::Body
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

/// Band 3: single-line status/tag/meta chips + quick `+` add-tag button.
fn band_tags<A: Copy + 'static>(
    parts: &Parts<A>,
    model: &CardModel<A>,
    tokens: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let (tags, more) = visible(&model.tags, MAX_GRID_TAGS);
    let status_key = model.key.clone();
    let scale = typography::fonts().scale;
    let status_max_w = geo::status_max_w(scale);
    let tag_max_w = geo::tag_max_w(scale);
    div()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(spacing::XS)
        .min_h(size::BADGE_H)
        .w_full()
        .min_w_0()
        .child(
            div()
                .flex()
                .flex_row()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(spacing::XS)
                .overflow_hidden()
                .children(model.status.as_ref().map(|c| {
                    let key = status_key.clone();
                    chip("status", c, status_max_w, tokens)
                        .debug_selector(move || format!("skill-card-status-{key}"))
                        .into_any_element()
                }))
                .children(
                    model.chips.iter().enumerate().map(|(i, c)| {
                        chip(("chip", i), c, status_max_w, tokens).into_any_element()
                    }),
                )
                .children(tag_chips(tags, more, &model.tags, tag_max_w, tokens)),
        )
        .children(
            model
                .add_tag
                .map(|action| add_tag_button(parts, action, tokens, window, cx)),
        )
}

fn add_tag_button<A: Copy + 'static>(
    parts: &Parts<A>,
    action: A,
    tokens: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let key = parts.model.key.clone();
    let focus_id = ElementId::Name(SharedString::from(format!("skill-card-add-tag-{key}")));
    let focus = state::keyed_focus(&focus_id, None, window, cx);
    let label = t(keys::central::cardTagAdd);
    let tip = label.clone();
    let hover_bg = tokens.hover.over(tokens.tile_bg);
    let mut button = div()
        .id("add-tag")
        .debug_selector(move || format!("skill-card-add-tag-{key}"))
        .role(Role::Button)
        .aria_label(label)
        .track_focus(&focus.clone().tab_stop(true))
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .min_h(size::BADGE_H)
        .px(spacing::SM)
        .rounded(radius::CHECK)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.tile_surface(tokens.tile_bg))
        .text_color(tokens.muted)
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx))
        .on_click(parts.run(action))
        .child(Icon::new(IconName::Plus).size(size::CHECK_GLYPH));
    if state::focus_visible(&focus, window) {
        button = button.shadow(state::ring(tokens.accent));
    }
    button
}

/// Band 4: footer with 1 px divider, left repository dot/source, right platform toggles.
fn band_footer<A: Copy + 'static>(
    parts: &Parts<A>,
    model: &CardModel<A>,
    tokens: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let right = if !model.platform_toggles.is_empty() {
        Some(platform_toggle_strip(parts, model, tokens, window, cx))
    } else {
        static_platform_strip(model, tokens)
    };
    div()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .gap(spacing::SM)
        .pt(spacing::SM)
        .min_h(geo::GRID_FOOTER_MIN_H)
        .border_t_1()
        .border_color(tokens.divider)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .children(
                    model
                        .source
                        .as_ref()
                        .map(|source| footer_source(&model.key, source, model.source_dot, tokens)),
                ),
        )
        .children(right)
}

fn footer_source(
    key: &SharedString,
    source: &Chip,
    dot_index: Option<usize>,
    tokens: &Tokens,
) -> AnyElement {
    let selector_key = key.clone();
    if let Some(index) = dot_index {
        let tip = source
            .tooltip
            .clone()
            .unwrap_or_else(|| source.label.clone());
        return div()
            .id("source")
            .debug_selector(move || format!("skill-card-source-{selector_key}"))
            .flex()
            .flex_row()
            .items_center()
            .gap(spacing::XS)
            .min_w_0()
            .overflow_hidden()
            .tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx))
            .child(
                div()
                    .flex_shrink_0()
                    .size(geo::REPO_DOT)
                    .rounded(radius::PILL)
                    .bg(tokens.repo_dot_color(index)),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Meta)
                    .text_color(tokens.muted)
                    .child(source.label.clone()),
            )
            .into_any_element();
    }
    let scale = typography::fonts().scale;
    chip("source", source, geo::status_max_w(scale), tokens)
        .debug_selector(move || format!("skill-card-source-{selector_key}"))
        .min_w_0()
        .into_any_element()
}

fn toggle_tooltip(toggle: &PlatformToggle, skill_name: &str) -> SharedString {
    if let Some(tip) = &toggle.tooltip {
        return tip.clone();
    }
    let state_label = match toggle.state {
        PlatformIconState::Installed => t(keys::central::linked),
        PlatformIconState::Uninstalled => t(keys::central::notLinked),
        PlatformIconState::Locked => t(keys::platformTargets::alwaysIncluded),
        PlatformIconState::Busy => t(keys::common::loading),
        PlatformIconState::Neutral => {
            return t_with(
                keys::central::toggleInstallLabel,
                &[("platform", &toggle.platform.name), ("skill", skill_name)],
            )
        }
    };
    SharedString::from(format!("{} · {state_label}", toggle.platform.name))
}

fn platform_toggle_strip<A: Copy + 'static>(
    parts: &Parts<A>,
    model: &CardModel<A>,
    tokens: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let (shown, more) = visible(&model.platform_toggles, MAX_PLATFORM_ICONS);
    let buttons: Vec<_> = shown
        .iter()
        .enumerate()
        .map(|(i, toggle)| platform_toggle_button(parts, i, toggle, tokens, window, cx))
        .collect();
    let more_el = (more > 0).then(|| {
        let selector_key = model.key.clone();
        let count = more.to_string();
        let rest = model.platform_toggles[shown.len()..]
            .iter()
            .map(|p| p.platform.name.as_ref())
            .collect::<Vec<_>>()
            .join(", ");
        let tip_rest = rest.clone();
        let mut badge = div()
            .id("platforms-more")
            .debug_selector(move || format!("skill-card-platforms-more-{selector_key}"))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .h(size::PLATFORM_CIRCLE_SM)
            .px(spacing::XS)
            .rounded(radius::PILL)
            .bg(tokens.tile_surface(tokens.tile_bg))
            .border_1()
            .border_color(tokens.border)
            .text_role(TextRole::Meta)
            .text_color(tokens.muted)
            .tooltip(move |window, cx| flat_tooltip(tip_rest.clone().into(), window, cx))
            .child(t_with(keys::skillCard::moreTags, &[("count", &count)]));
        if let Some(primary) = model.actions.first().filter(|a| a.enabled) {
            let focus_id = ElementId::Name(SharedString::from(format!(
                "skill-card-platforms-more-{}",
                model.key
            )));
            let focus = state::keyed_focus(&focus_id, None, window, cx);
            let more_label = t_with(keys::skillCard::installedOn, &[("platforms", &rest)]);
            badge = badge
                .role(Role::Button)
                .aria_label(more_label)
                .track_focus(&focus.clone().tab_stop(true))
                .cursor_pointer()
                .on_click(parts.run(primary.action));
            if state::focus_visible(&focus, window) {
                badge = badge.shadow(state::ring(tokens.accent));
            }
        } else {
            badge = badge
                .cursor_default()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        }
        badge
    });

    div()
        .id("platforms")
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(spacing::XS)
        .children(buttons)
        .children(more_el)
        .into_any_element()
}

fn platform_toggle_button<A: Copy + 'static>(
    parts: &Parts<A>,
    index: usize,
    toggle: &PlatformToggle,
    tokens: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let card_key = &parts.model.key;
    let skill_name = parts.model.name.as_ref();
    let selector_key = card_key.clone();
    let selector_platform = toggle.platform.id.clone();
    let tip = toggle_tooltip(toggle, skill_name);
    let icon_id = toggle
        .icon_id
        .clone()
        .unwrap_or_else(|| toggle.platform.id.clone());
    let interactive = matches!(
        toggle.state,
        PlatformIconState::Installed | PlatformIconState::Uninstalled
    );
    let mut button = div()
        .id(("platform-toggle", index))
        .debug_selector(move || format!("skill-card-platform-{selector_key}-{selector_platform}"))
        .role(Role::Button)
        .aria_label(tip.clone())
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(radius::PILL)
        .tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx))
        .child(
            PlatformIcon::new(icon_id)
                .size(size::PLATFORM_ICON_SM)
                .circle(toggle.state),
        );
    if interactive {
        let focus_id = ElementId::Name(SharedString::from(format!(
            "skill-card-platform-{card_key}-{}",
            toggle.platform.id
        )));
        let focus = state::keyed_focus(&focus_id, None, window, cx);
        let handler = parts.on_platform_toggle.clone();
        let platform_id = toggle.platform.id.clone();
        button = button
            .track_focus(&focus.clone().tab_stop(true))
            .cursor_pointer()
            .aria_toggled(if toggle.state == PlatformIconState::Installed {
                Toggled::True
            } else {
                Toggled::False
            })
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                if let Some(handler) = &handler {
                    handler(platform_id.clone(), window, cx);
                }
            });
        if state::focus_visible(&focus, window) {
            button = button.shadow(state::ring(tokens.accent));
        }
        button.into_any_element()
    } else {
        button
            .cursor_default()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .a11y_disabled(true)
            .into_any_element()
    }
}

/// Static platform brand strip for non-Central scenarios (Project, Skills CLI,
/// or Central cards constructed without `platform_toggles`).
fn static_platform_strip<A>(model: &CardModel<A>, tokens: &Tokens) -> Option<AnyElement> {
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
                PlatformIcon::new(platform.id.clone())
                    .size(size::PLATFORM_ICON_SM)
                    .circle(PlatformIconState::Installed)
            }))
            .children((more > 0).then(|| {
                let selector_key = model.key.clone();
                div()
                    .id("platforms-more")
                    .debug_selector(move || format!("skill-card-platforms-more-{selector_key}"))
                    .cursor_default()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .text_role(TextRole::Meta)
                    .text_color(tokens.muted)
                    .child(t_with(keys::skillCard::moreTags, &[("count", &count)]))
            }))
            .into_any_element(),
    )
}
