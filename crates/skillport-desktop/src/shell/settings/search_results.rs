//! In-place live cross-section search results list with owning section breadcrumbs.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _,
};

use super::SettingsPage;
use crate::i18n::{keys, t, t_with};
use crate::theme;
use crate::theme::tokens::{settings as geo, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::views::settings::Entry;

pub(super) fn render(page: &SettingsPage, cx: &mut Context<SettingsPage>) -> Vec<AnyElement> {
    let tokens = theme::tokens(cx);
    if page.hits.is_empty() {
        return vec![gpui::div()
            .id("settings-search-empty")
            .debug_selector(|| "settings-search-empty".into())
            .role(Role::Status)
            .text_role(TextRole::Body)
            .text_color(tokens.muted)
            .child(t_with(
                keys::settingsPage::searchEmpty,
                &[("query", page.query.trim())],
            ))
            .into_any_element()];
    }
    let entity = cx.entity();
    page.hits
        .iter()
        .enumerate()
        .map(|(index, hit)| {
            let id = hit.entry.id;
            let entity = entity.clone();
            result_row(hit.entry, index == page.active_hit, &tokens)
                .on_click(move |_, window, cx| {
                    entity.update(cx, |page, cx| {
                        page.reveal(id, window, cx);
                    })
                })
                .into_any_element()
        })
        .collect()
}

pub(super) fn breadcrumb(entry: &Entry) -> SharedString {
    let mut ancestors = Vec::new();
    let mut current = entry.owning_section();
    while let Some(owner) = current {
        ancestors.push(t(owner.title));
        current = owner.owning_section();
    }
    ancestors.reverse();
    let mut parts = Vec::with_capacity(1 + ancestors.len());
    parts.push(t(entry.category.title()));
    parts.extend(ancestors);
    SharedString::from(
        parts
            .iter()
            .map(|part| part.as_ref())
            .collect::<Vec<_>>()
            .join(" › "),
    )
}

fn result_row(
    entry: &'static Entry,
    active: bool,
    tokens: &theme::tokens::Tokens,
) -> gpui::Stateful<gpui::Div> {
    let selector = format!("settings-result-{}", entry.id);
    let title = t(entry.title);
    let crumb = breadcrumb(entry);
    let mut row = gpui::div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .role(Role::ListItem)
        .aria_label(title.clone())
        .aria_description(crumb.clone())
        .aria_selected(active)
        .flex()
        .flex_col()
        .w_full()
        .min_h(geo::CHILD_MIN_H)
        .justify_center()
        .px(geo::CARD_PAD_X)
        .py(spacing::SM)
        .rounded(theme::tokens::radius::CARD)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.card_bg)
        .hover({
            let hover = tokens.hover;
            move |style| style.bg(hover)
        })
        .child(
            gpui::div()
                .text_role(TextRole::Body)
                .semibold()
                .text_color(tokens.ink)
                .child(title),
        )
        .child(
            gpui::div()
                .text_role(TextRole::Meta)
                .text_color(tokens.muted)
                .child(crumb),
        );
    if active {
        row = row.bg(tokens.selection);
    }
    row
}
