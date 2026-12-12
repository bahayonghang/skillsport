//! Palette rendering: the search field, grouped results (group label + rows)
//! and the Central load status (1.x `SearchSourceStatus`).

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window,
};

use super::{CommandPalette, Run, SelectNext, SelectPrev, SkillsStatus};
use crate::i18n::{keys, t, t_with};
use crate::shell::app_shell::ToggleCommandPalette;
use crate::shell::search::{GroupResult, SearchGroup, SearchHit};
use crate::shell::shortcuts::{context, format_combo, ShortcutPlatform};
use crate::theme;
use crate::theme::tokens::{palette as geo, radius, size, spacing, Tint};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{search_input, Button, GroupLabel, Icon, IconName, Keycaps};

/// Index of the row for flat hit `hit` among the scroll container's
/// children (each group adds its label before its rows).
pub(super) fn child_index(results: &[GroupResult], hit: usize) -> usize {
    let mut seen = 0;
    let mut child = 0;
    for group in results {
        child += 1;
        if hit < seen + group.hits.len() {
            return child + (hit - seen);
        }
        seen += group.hits.len();
        child += group.hits.len();
    }
    0
}

pub(super) fn group_title(group: SearchGroup) -> SharedString {
    match group {
        SearchGroup::Actions => t(keys::globalSearch::actions),
        SearchGroup::Pages => t(keys::palette::groupPages),
        SearchGroup::Skills => t(keys::globalSearch::centralSkills),
        SearchGroup::Platforms => t(keys::globalSearch::platforms),
        SearchGroup::Projects => t(keys::sidebar::projects),
        SearchGroup::Collections => t(keys::sidebar::collections),
    }
}

impl CommandPalette {
    fn icon(&self, hit: &SearchHit) -> IconName {
        match hit.group {
            SearchGroup::Actions => self
                .actions
                .get(&hit.key)
                .map(|action| action.icon.clone())
                .unwrap_or(IconName::Search),
            SearchGroup::Pages => IconName::ArrowRight,
            SearchGroup::Skills => IconName::FileText,
            SearchGroup::Platforms => IconName::HardDrive,
            SearchGroup::Projects => IconName::Folder,
            SearchGroup::Collections => IconName::FolderOpen,
        }
    }

    fn shortcut(&self, hit: &SearchHit) -> Option<&'static str> {
        (hit.group == SearchGroup::Actions)
            .then(|| {
                self.actions
                    .get(&hit.key)
                    .and_then(|action| action.shortcut)
            })
            .flatten()
    }

    fn render_row(
        &self,
        index: usize,
        hit: &SearchHit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme::tokens(cx);
        let generation = (!self.is_searching()).then_some(self.generation);
        let highlighted = !self.is_searching() && index == self.highlight;
        let keyboard = window.last_input_was_keyboard();
        let mut row = gpui::div()
            .id(("palette-row", index))
            .debug_selector(move || format!("palette-row-{index}"))
            .role(Role::ListBoxOption)
            .aria_label(hit.label.clone())
            .aria_selected(highlighted)
            .h(geo::ROW_H)
            .flex_shrink_0()
            .px(spacing::ROW_X)
            .flex()
            .flex_row()
            .items_center()
            .gap(spacing::SM)
            .rounded(radius::CONTROL)
            .text_role(TextRole::Body)
            .text_color(tokens.ink)
            .bg(if highlighted {
                tokens.hover
            } else {
                Tint::TRANSPARENT
            })
            .hover(move |style| style.bg(tokens.hover))
            .child(
                gpui::div()
                    .flex_shrink_0()
                    .text_color(if highlighted {
                        tokens.accent_text
                    } else {
                        tokens.muted
                    })
                    .child(Icon::new(self.icon(hit)).size(size::ICON)),
            )
            .child(
                gpui::div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(hit.label.clone()),
            )
            .child(
                gpui::div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_role(TextRole::Meta)
                    .text_color(tokens.muted)
                    .children(hit.description.clone()),
            )
            .on_click(cx.listener(move |palette, _, window, cx| {
                if generation == Some(palette.generation) {
                    palette.run_index(index, window, cx);
                }
            }));
        if let Some(description) = hit.description.clone() {
            row = row.aria_description(description);
        }
        if let Some(combo) = self.shortcut(hit) {
            let label = format_combo(combo, ShortcutPlatform::current());
            row = row
                .aria_keyshortcuts(label.aria_label)
                .child(Keycaps::new(label.tokens));
        }
        if highlighted {
            row = row.aria_active_descendant();
            if keyboard {
                row = row.shadow(crate::ui::ring(tokens.accent));
            }
        }
        row.into_any_element()
    }

    fn render_status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tokens = theme::tokens(cx);
        match self.skills_status(cx) {
            SkillsStatus::Ready => None,
            SkillsStatus::Loading => Some(
                gpui::div()
                    .id("palette-skills-loading")
                    .debug_selector(|| "palette-skills-loading".into())
                    .role(Role::Status)
                    .px(spacing::ROW_X)
                    .text_role(TextRole::Meta)
                    .text_color(tokens.muted)
                    .child(t(keys::globalSearch::loading))
                    .into_any_element(),
            ),
            SkillsStatus::Failed(message) => Some(
                gpui::div()
                    .id("palette-skills-error")
                    .debug_selector(|| "palette-skills-error".into())
                    .role(Role::Alert)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(spacing::SM)
                    .px(spacing::ROW_X)
                    .child(
                        gpui::div()
                            .min_w_0()
                            .text_role(TextRole::Meta)
                            .text_color(tokens.danger)
                            .child(t_with(
                                keys::globalSearch::loadError,
                                &[("error", message.as_str())],
                            )),
                    )
                    .child(
                        gpui::div()
                            .flex_shrink_0()
                            .debug_selector(|| "palette-retry".into())
                            .child(
                                Button::new("palette-retry", t(keys::globalSearch::retry))
                                    .on_click(
                                        cx.listener(|palette, _, _, cx| palette.retry_central(cx)),
                                    ),
                            ),
                    )
                    .into_any_element(),
            ),
        }
    }
}

impl Render for CommandPalette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let mut children: Vec<AnyElement> = Vec::new();
        let mut index = 0;
        for group in &self.results {
            children.push(
                gpui::div()
                    .pt(spacing::SM)
                    .child(GroupLabel::new(group_title(group.group)))
                    .into_any_element(),
            );
            for hit in &group.hits {
                children.push(self.render_row(index, hit, window, cx));
                index += 1;
            }
        }
        let empty = self.results.is_empty() && self.skills_status(cx) == SkillsStatus::Ready;
        gpui::div()
            .id("command-palette")
            .key_context(context::PALETTE)
            .on_action(cx.listener(|palette, _: &SelectNext, _, cx| palette.select_next(cx)))
            .on_action(cx.listener(|palette, _: &SelectPrev, _, cx| palette.select_prev(cx)))
            .on_action(
                cx.listener(|palette, _: &Run, window, cx| palette.run_highlighted(window, cx)),
            )
            .on_action(cx.listener(|_, _: &ToggleCommandPalette, window, cx| {
                crate::ui::close_dialog(super::DIALOG_KEY, window, cx)
            }))
            .flex()
            .flex_col()
            .gap(spacing::SM)
            .child(search_input("palette-search", &self.input).label(t(keys::palette::placeholder)))
            .children(self.render_status(cx))
            .child(if empty {
                gpui::div()
                    .id("palette-empty")
                    .debug_selector(|| "palette-empty".into())
                    .role(Role::Status)
                    .py(spacing::LG)
                    .flex()
                    .justify_center()
                    .text_role(TextRole::Body)
                    .text_color(tokens.muted)
                    .child(t(keys::globalSearch::noResults))
                    .into_any_element()
            } else {
                gpui::div()
                    .id("palette-results")
                    .debug_selector(|| "palette-results".into())
                    .role(Role::ListBox)
                    .aria_label(t(keys::palette::results))
                    .flex()
                    .flex_col()
                    .max_h(geo::RESULTS_MAX_H)
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(children)
                    .into_any_element()
            })
    }
}
