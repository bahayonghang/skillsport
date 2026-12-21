//! Compact count-pill bucket tab strip for Update Center inventory review.
//!
//! Covers all 9 `Review::tabs()` buckets (regular 8-bucket inventory vs
//! 4-bucket repository-sync preview) with ARIA `TabList` / `Tab` roles,
//! roving `Left` / `Right` / `Home` / `End` keyboard navigation, live focus
//! tracking, and scroll-position reset on bucket change.

use super::*;
use crate::theme::tokens::{radius, Tint};
use gpui::KeyDownEvent;

pub(super) fn tab_meta(tab: Tab) -> (&'static str, i18n::Key, i18n::Key) {
    use Tab::*;
    match tab {
        Updates => (
            "update-tab-updates",
            u::tabLabels::updatable,
            u::tabs::updatable,
        ),
        Added => ("update-tab-added", u::tabLabels::added, u::tabs::added),
        Skipped => (
            "update-tab-skipped",
            u::tabLabels::skipped,
            c::repositorySyncSkippedChip,
        ),
        Missing => (
            "update-tab-missing",
            u::tabLabels::missing,
            u::tabs::missing,
        ),
        Failed => ("update-tab-failed", u::tabLabels::failed, u::tabs::failed),
        Duplicates => (
            "update-tab-duplicates",
            u::tabLabels::duplicates,
            u::tabs::duplicates,
        ),
        Leftovers => (
            "update-tab-leftovers",
            u::tabLabels::deletedPlatformCopies,
            u::tabs::deletedPlatformCopies,
        ),
        Orphans => (
            "update-tab-orphans",
            u::tabLabels::orphans,
            u::tabs::orphans,
        ),
        Unsupported => (
            "update-tab-unsupported",
            u::tabLabels::unsupported,
            u::tabs::unsupported,
        ),
    }
}

impl Center {
    pub(super) fn tabs(
        &self,
        review: &Review,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let visible = review.tabs();
        let selected_idx = visible.iter().position(|&t| t == self.tab).unwrap_or(0);

        let container = div()
            .id("update-bucket-tabs")
            .debug_selector(|| "update-bucket-tabs".into())
            .role(Role::TabList)
            .aria_label(t(u::tabLabels::listAria))
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(spacing::XS)
            .w_full()
            .min_w_0()
            .pb(spacing::SM)
            .border_b_1()
            .border_color(tokens.divider)
            .on_key_down(cx.listener(move |m, event: &KeyDownEvent, w, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                if let Some(next_idx) =
                    ui::key_target(&event.keystroke.key, selected_idx, visible.len())
                {
                    cx.stop_propagation();
                    m.select_tab(visible[next_idx], true, w, cx);
                }
            }));

        container.children(visible.iter().enumerate().map(|(index, &tab)| {
            let (id, label_key, accessible_key) = tab_meta(tab);
            let n = review.count(tab);
            let is_selected = index == selected_idx;
            let handle = self
                .tab_focus
                .get(&tab)
                .cloned()
                .expect("every Tab variant has a focus handle");
            let is_focused = handle.is_focused(window);
            let ring = ui::focus_visible(&handle, window);

            let (tab_bg, tab_border, label_fg) = if is_selected {
                (
                    tokens.accent_wash,
                    tokens.facet_active_border(),
                    tokens.accent_text,
                )
            } else {
                (
                    Tint::TRANSPARENT,
                    Tint::TRANSPARENT,
                    if n > 0 { tokens.ink } else { tokens.muted },
                )
            };

            let (pill_bg, pill_fg, pill_bold) = if is_selected {
                (tokens.accent, tokens.on_accent, true)
            } else if tab == Tab::Failed && n > 0 {
                (tokens.danger_wash, tokens.danger, true)
            } else if n > 0 {
                (tokens.tile_bg, tokens.ink, true)
            } else {
                (tokens.hover, tokens.muted, false)
            };

            let mut pill = div()
                .debug_selector(move || format!("{id}-count"))
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .min_h(size::BADGE_H)
                .min_w(size::BADGE_H)
                .px(spacing::XS)
                .rounded(radius::PILL)
                .bg(pill_bg)
                .text_role(TextRole::Meta)
                .text_color(pill_fg)
                .child(n.to_string());
            if pill_bold {
                pill = pill.semibold();
            }

            let mut label_el = div().child(t(label_key));
            if is_selected {
                label_el = label_el.debug_selector(move || format!("{id}-active"));
            }

            let mut item = div()
                .id(id)
                .debug_selector(move || id.into())
                .role(Role::Tab)
                .aria_selected(is_selected)
                .aria_label(count(accessible_key, n))
                .track_focus(&handle.tab_stop(is_selected))
                .flex()
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .gap(spacing::XS)
                .h(size::CONTROL_H)
                .px(spacing::SM)
                .rounded(radius::PILL)
                .border_1()
                .border_color(tab_border)
                .bg(tab_bg)
                .text_role(TextRole::Meta)
                .text_color(label_fg)
                .whitespace_nowrap()
                .child(label_el)
                .child(pill)
                .on_click(cx.listener(move |m, _, w, cx| m.select_tab(tab, true, w, cx)));

            if is_selected {
                item = item.semibold();
            } else {
                let hover = tokens.hover;
                let ink = tokens.ink;
                item = item.hover(move |style| style.bg(hover).text_color(ink));
            }
            if is_focused {
                item = item.child(div().debug_selector(move || format!("{id}-focused")));
            }
            if ring {
                item = item.shadow(ui::ring(tokens.accent));
            }
            item
        }))
    }
}
