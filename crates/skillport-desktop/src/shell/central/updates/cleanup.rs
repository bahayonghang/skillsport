//! Writable copies are selected per scan group, even for shared roots.
use super::identity;
use super::*;
use crate::ui::KubaiIcon;
use crate::views::central::updates::{decision_count, CleanupGroup};
use u::deletedPlatformCopies as leftovers;

fn accessible_group_label(skill: &str, agent_display: &str) -> SharedString {
    t_with(
        u::duplicateGroup,
        &[("skill", skill), ("agent", agent_display)],
    )
}

fn copy_count_text(count: usize) -> SharedString {
    i18n::catalog().t_count(i18n::language(), leftovers::copyCount, count, &[])
}

fn path_summary_line(g: &CleanupGroup<'_>, row_index: usize, cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    let writable_count = g.paths.len();
    let plugin_count = g.plugins.len();
    let mut strip = line().gap(spacing::SM).w_full().overflow_hidden().child(
        div()
            .flex_shrink_0()
            .text_role(TextRole::Meta)
            .text_color(tokens.muted)
            .whitespace_nowrap()
            .child(copy_count_text(writable_count)),
    );
    if plugin_count > 0 {
        strip = strip.child(
            div()
                .flex_shrink_0()
                .text_role(TextRole::Meta)
                .text_color(tokens.info_text)
                .whitespace_nowrap()
                .child(t_with(
                    leftovers::readOnlyCount,
                    &[("count", &plugin_count.to_string())],
                )),
        );
    }
    if let Some(first_path) = g.paths.first() {
        let full_paths = g.paths.join("\n");
        strip = strip.child(
            ui::with_tooltip(
                ("cleanup-row-path", row_index),
                full_paths.into(),
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Code)
                    .text_color(tokens.muted)
                    .child(first_path.clone()),
            )
            .flex_1()
            .min_w_0()
            .overflow_hidden(),
        );
        if writable_count > 1 {
            strip = strip.child(
                div()
                    .flex_shrink_0()
                    .text_role(TextRole::Meta)
                    .text_color(tokens.muted)
                    .whitespace_nowrap()
                    .child(t_with(
                        leftovers::morePaths,
                        &[("count", &(writable_count - 1).to_string())],
                    )),
            );
        }
    }
    strip
}

impl Center {
    pub(super) fn cleanup_controls(&self, r: &Review, cx: &Context<Self>) -> Div {
        if !self.local && self.tab == Tab::Duplicates {
            return note(t(u::duplicatesLocalOnly), cx);
        }
        let mut body = line().flex_wrap();
        for (id, key, select) in [
            ("cleanup-select", u::selectAll, true),
            ("cleanup-none", u::deselectAll, false),
        ] {
            body = body.child(tagged(
                id,
                Button::new(id, t(key))
                    .ghost()
                    .disabled(self.is_locked())
                    .on_click(cx.listener(move |m, _, _, cx| {
                        if m.is_locked() {
                            return;
                        }
                        if let (Some(r), Some(d)) = (&m.review, &mut m.draft) {
                            d.select_cleanup(r, m.tab, select)
                        }
                        cx.notify()
                    })),
            ));
        }
        if self.tab == Tab::Leftovers {
            let n = self
                .draft
                .as_ref()
                .and_then(|d| d.decisions(r, true).ok())
                .as_ref()
                .map_or(0, decision_count);
            body = body.child(tagged(
                "cleanup-all",
                Button::new("cleanup-all", count(leftovers::cleanupAll, n))
                    .danger_soft()
                    .icon(KubaiIcon::BrushCleaning)
                    .disabled(self.is_locked() || n == 0)
                    .on_click(cx.listener(|m, _, w, cx| m.show_pane(Pane::Cleanup, w, cx))),
            ));
            return line()
                .flex_wrap()
                .w_full()
                .child(
                    note(t(leftovers::description), cx)
                        .flex_1()
                        .min_w(size::UPDATE_TOOLBAR_SELECT_MIN_W),
                )
                .child(body);
        }
        body
    }

    pub(super) fn cleanup_row(&self, r: &Review, d: &Draft, i: usize, cx: &Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let g = r.cleanup_group(self.tab, i);
        let agent_name = self.agent_label(g.agent, cx);
        let a11y_label = accessible_group_label(g.skill, &agent_name);
        let n = d.cleanup_selection(self.tab, i).map_or(0, HashSet::len);
        let skill_name: SharedString = g.skill.to_owned().into();
        let edit_btn = Button::new(("cleanup-edit", i), count(u::selected, n))
            .disabled(self.is_locked())
            .trailing_icon(IconName::ChevronRight)
            .on_click(cx.listener(move |m, _, w, cx| m.edit_row(i, w, cx)));
        let edit_btn = if n > 0 {
            edit_btn.danger_soft()
        } else {
            edit_btn.ghost()
        };
        let header = line()
            .justify_between()
            .w_full()
            .child(
                line()
                    .id(("cleanup-identity", i))
                    .role(Role::Label)
                    .aria_value(a11y_label)
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .gap(spacing::SM)
                    .child(
                        ui::with_tooltip(
                            ("cleanup-skill", i),
                            skill_name.clone(),
                            div()
                                .min_w_0()
                                .truncate()
                                .text_role(TextRole::Body)
                                .semibold()
                                .text_color(tokens.ink)
                                .child(skill_name),
                        )
                        .min_w_0()
                        .overflow_hidden(),
                    )
                    .child(identity::platform_pill(g.agent, agent_name, cx)),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .debug_selector(move || format!("edit-cleanup-{i}"))
                    .child(edit_btn),
            );
        stack()
            .gap(spacing::XS)
            .child(header)
            .child(path_summary_line(&g, i, cx))
    }

    pub(super) fn cleanup_paths(&self, r: &Review, d: &Draft, i: usize, cx: &Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let tab = self.tab;
        let group = r.cleanup_group(tab, i);
        let agent_name = self.agent_label(group.agent, cx);
        let mut body = stack().child(
            line()
                .flex_wrap()
                .gap(spacing::SM)
                .child(
                    div()
                        .text_role(TextRole::Title)
                        .text_color(tokens.ink)
                        .child(group.skill.to_owned()),
                )
                .child(identity::platform_pill(group.agent, agent_name, cx)),
        );
        if !group.plugins.is_empty() {
            body = body.child(note(
                t_with(
                    u::pluginCopiesReadOnly,
                    &[("paths", &group.plugins.join(", "))],
                ),
                cx,
            ))
        }
        let mut seen = HashSet::new();
        for (j, path) in group.paths.iter().enumerate() {
            if group.plugins.contains(path) || !seen.insert(path) {
                continue;
            }
            if !d.cleanup_enabled(tab, group.agent) {
                body = body.child(note(path.clone(), cx));
                continue;
            }
            let checked = d
                .cleanup_selection(tab, i)
                .is_some_and(|s| s.contains(path));
            let entity = cx.weak_entity();
            let path = path.clone();
            body = body.child(
                div()
                    .debug_selector(move || format!("cleanup-path-{j}"))
                    .child(
                        ui::Checkbox::new(("cleanup-select-path", j), checked)
                            .label(path.clone())
                            .on_change(move |_, _, cx| {
                                entity
                                    .update(cx, |m, cx| {
                                        if let (Some(r), Some(d)) = (&m.review, &mut m.draft) {
                                            d.toggle_cleanup(r, tab, i, &path);
                                        }
                                        cx.notify();
                                    })
                                    .ok();
                            }),
                    ),
            );
        }
        body
    }
}
