//! What the two skill detail modals look like: the merged header, the reader
//! beside its inspector, and the cards in there.
use super::*;
use crate::views::skill_document::SkillDocument;
use gpui::Stateful;

pub(super) fn border(cx: &App) -> Tint {
    let tokens = theme::tokens(cx);
    tokens.surface_hairline(tokens.dialog_ground())
}

/// Whether the inspector has a column of its own, else it is a tab.
pub(super) fn split(window: &Window) -> bool {
    clamp_dialog_size(
        window.viewport_size(),
        size::DETAIL_DIALOG_W,
        Some(size::DETAIL_DIALOG_H),
    )
    .width
        >= size::DETAIL_SPLIT
}

pub(super) fn section(title: SharedString, border: Tint, cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    div()
        .flex()
        .flex_col()
        .gap(spacing::SM)
        .p(spacing::LG)
        .bg(tokens.modal_card_surface())
        .border_1()
        .border_color(border)
        .rounded(radius::CARD)
        .flex_shrink_0()
        .child(div().text_role(TextRole::Title).child(title))
}

pub(super) fn aside() -> Stateful<Div> {
    div()
        .id("detail-inspector")
        .debug_selector(|| "detail-inspector".into())
        .flex()
        .flex_col()
        .gap(spacing::LG)
        .size_full()
        .min_h_0()
        .overflow_y_scroll()
}

pub(super) fn columns(
    tabs: Segmented,
    reader: Div,
    aside: Option<AnyElement>,
    border: Tint,
    cx: &App,
) -> Div {
    let left = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .h_full()
        .min_h_0()
        .gap(spacing::SM)
        .child(
            div()
                .flex_shrink_0()
                .debug_selector(|| "skill-tabs".into())
                .child(tabs),
        )
        .child(
            reader
                .flex_1()
                .min_h_0()
                .w_full()
                .bg(theme::tokens(cx).modal_card_surface())
                .border_1()
                .border_color(border)
                .rounded(radius::CARD)
                .p(spacing::LG)
                .overflow_hidden(),
        );
    div()
        .flex()
        .flex_row()
        .gap(spacing::LG)
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_hidden()
        .child(left)
        .children(aside.map(|aside| {
            div()
                .w(size::DETAIL_ASIDE)
                .flex_shrink_0()
                .h_full()
                .min_h_0()
                .overflow_hidden()
                .child(aside)
        }))
}

/// The parsed header of SKILL.md, or its text when it cannot be parsed.
pub(super) fn frontmatter(document: &SkillDocument, border: Tint, cx: &App) -> Option<Div> {
    if document.yaml.is_empty() {
        return None;
    }
    let mut card =
        section(t(strings::frontmatter), border, cx).debug_selector(|| "skill-frontmatter".into());
    if document.malformed {
        return Some(
            card.child(t(strings::frontmatterRawFallback))
                .child(div().text_role(TextRole::Code).child(document.yaml.clone())),
        );
    }
    for (name, value) in &document.fields {
        let value = value
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| serde_norway::to_string(value).unwrap_or_default());
        card = card
            .child(
                div()
                    .text_role(TextRole::Meta)
                    .text_color(theme::tokens(cx).muted)
                    .child(name.clone()),
            )
            .child(div().text_role(TextRole::Body).child(value));
    }
    Some(card)
}

pub(super) fn modal(
    title: SharedString,
    subtitle: Option<SharedString>,
    actions: Vec<AnyElement>,
    body: impl IntoElement,
    window: &Window,
    cx: &App,
) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .min_h_0()
        .overflow_hidden()
        .child(header(title, subtitle, actions, window, cx))
        .child(
            div()
                .debug_selector(|| "detail-modal-content".into())
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_hidden()
                .px(spacing::XL)
                .py(spacing::LG)
                .child(body),
        )
}

/// The merged header: title, one line of text, actions and the close button.
fn header(
    title: SharedString,
    subtitle: Option<SharedString>,
    actions: Vec<AnyElement>,
    window: &Window,
    cx: &App,
) -> Div {
    let tokens = theme::tokens(cx);
    let title_el = with_tooltip(
        "detail-modal-title",
        title.clone(),
        div()
            .debug_selector(|| "detail-modal-title".into())
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_role(TextRole::Title)
            .text_color(tokens.ink)
            .child(title.clone()),
    )
    .w_full()
    .min_w_0()
    .overflow_hidden();

    let subtitle_el = subtitle.filter(|s| !s.trim().is_empty()).map(|subtitle| {
        with_tooltip(
            "detail-modal-subtitle",
            subtitle.clone(),
            div()
                .debug_selector(|| "detail-modal-subtitle".into())
                .w_full()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_role(TextRole::Meta)
                .text_color(tokens.muted)
                .child(subtitle.clone()),
        )
        .w_full()
        .min_w_0()
        .overflow_hidden()
    });

    let heading = div()
        .id("detail-modal-heading")
        .role(Role::Heading)
        .aria_label(title)
        .flex()
        .flex_col()
        .justify_center()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .child(title_el)
        .children(subtitle_el);

    let right = div()
        .debug_selector(|| "detail-modal-actions".into())
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(spacing::SM)
        .children(actions)
        .child(dialog_close_button(DRAWER, window, cx));

    div()
        .debug_selector(|| "detail-modal-header".into())
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(spacing::MD)
        .min_h(size::DIALOG_HEADER_H)
        .flex_shrink_0()
        .pl(spacing::XL)
        .pr(spacing::MD)
        .py(spacing::XS)
        .border_b_1()
        .border_color(tokens.divider)
        .child(heading)
        .child(right)
}
