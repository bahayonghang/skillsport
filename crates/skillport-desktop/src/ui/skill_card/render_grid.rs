//! Four-band grid card renderer (`DESIGN.md` "Skill List & Cards", UI-06):
//! Band 1 (checkbox + uncluttered readable title + actions),
//! Band 2 (3-line body description / AI summary),
//! Band 3 (single-line status chip, meta/tags + quick `+` add-tag button),
//! Band 4 (1 px top divider footer with repo color dot/source on the left, and circular
//! `PlatformIcon` toggles or a platform card's usage figures on the right).

use gpui::{
    div, AnyElement, App, Div, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window,
};

use super::super::platform_icon::{PlatformIcon, PlatformIconState};
use super::super::tooltip::flat_tooltip;
use super::columns;
use super::controls;
use super::layout::Presentation;
use super::model::{visible, CardModel, Chip, Summary, MAX_GRID_TAGS, MAX_PLATFORM_ICONS};
use super::render::{chip, name, platform_names, tag_chips, Parts};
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
        || model.read_only.is_some()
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
        .children(controls::checkbox(parts, tokens))
        .child(name(parts, TextRole::Title, tokens).flex_1())
        .child(controls::actions(parts, Presentation::Grid))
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
                .children(model.read_only.as_ref().map(|c| {
                    let key = status_key.clone();
                    chip("read-only", c, status_max_w, tokens)
                        .debug_selector(move || format!("skill-card-read-only-{key}"))
                        .into_any_element()
                }))
                .children(
                    model.chips.iter().enumerate().map(|(i, c)| {
                        chip(("chip", i), c, status_max_w, tokens).into_any_element()
                    }),
                )
                .children(tag_chips(model, MAX_GRID_TAGS, tag_max_w, tokens)),
        )
        .children(
            model
                .add_tag
                .map(|action| controls::add_tag(parts, action, tokens, window, cx)),
        )
}

/// Band 4: footer with 1 px divider, left repository dot/source, right platform toggles
/// or usage figures.
fn band_footer<A: Copy + 'static>(
    parts: &Parts<A>,
    model: &CardModel<A>,
    tokens: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let right = platform_strip(parts, tokens, window, cx);
    let figures = usage_figures(model, tokens);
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
                .min_w(if figures.is_some() {
                    geo::FOOTER_SOURCE_MIN_W
                } else {
                    Pixels::ZERO
                })
                .overflow_hidden()
                .children(
                    model
                        .source
                        .as_ref()
                        .map(|source| footer_source(&model.key, source, model.source_dot, tokens)),
                ),
        )
        .children(figures)
        .children(right)
}

/// Calls in the last 30 days, then the all-time rank. They give way to the
/// source, whose first characters always show.
fn usage_figures<A>(model: &CardModel<A>, tokens: &Tokens) -> Option<Div> {
    if model.recent.is_none() && model.rank.is_none() {
        return None;
    }
    Some(
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .gap(spacing::SM)
            .min_w_0()
            .children(columns::recent(model, tokens))
            .children(columns::rank(model, tokens)),
    )
}

fn footer_source(
    key: &SharedString,
    source: &Chip,
    dot_index: Option<usize>,
    tokens: &Tokens,
) -> AnyElement {
    let (selector_key, dot_key) = (key.clone(), key.clone());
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
                    .debug_selector(move || format!("skill-card-source-dot-{dot_key}"))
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

fn platform_strip<A: Copy + 'static>(
    parts: &Parts<A>,
    tokens: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> Option<Stateful<Div>> {
    let model = &parts.model;
    if model.platform_toggles.is_empty() && model.platforms.is_empty() {
        return None;
    }
    let strip = div()
        .id("platforms")
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(spacing::XS);
    let (strip, more) = if model.platform_toggles.is_empty() {
        let names = platform_names(model);
        let tip = t_with(keys::skillCard::installedOn, &[("platforms", &names)]);
        let (shown, more) = visible(&model.platforms, MAX_PLATFORM_ICONS);
        let strip = strip
            .aria_label(tip.clone())
            .tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx))
            .children(shown.iter().map(|platform| {
                PlatformIcon::new(platform.id.clone())
                    .size(size::PLATFORM_ICON_SM)
                    .circle(PlatformIconState::Installed)
            }));
        (strip, more)
    } else {
        let (shown, more) = visible(&model.platform_toggles, MAX_PLATFORM_ICONS);
        let buttons = shown
            .iter()
            .enumerate()
            .map(|(i, toggle)| controls::platform_toggle(parts, i, toggle, tokens, window, cx));
        (strip.children(buttons), more)
    };
    let badge = (more > 0).then(|| controls::platform_overflow(parts, more, tokens, window, cx));
    Some(strip.children(badge))
}
