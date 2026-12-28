//! Writable copies are selected per scan group, even for shared roots.
use super::*;
use crate::views::central::updates::{decision_count, CleanupGroup};
use u::deletedPlatformCopies as leftovers;

fn label(g: &CleanupGroup<'_>) -> SharedString {
    t_with(u::duplicateGroup, &[("skill", g.skill), ("agent", g.agent)])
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
        let g = r.cleanup_group(self.tab, i);
        let n = d.cleanup_selection(self.tab, i).map_or(0, HashSet::len);
        line()
            .justify_between()
            .child(div().flex_1().truncate().child(label(&g)))
            .child(
                div()
                    .debug_selector(move || format!("edit-cleanup-{i}"))
                    .child(
                        Button::new(("cleanup-edit", i), count(u::selected, n))
                            .disabled(self.is_locked())
                            .trailing_icon(IconName::ChevronRight)
                            .on_click(cx.listener(move |m, _, w, cx| m.edit_row(i, w, cx))),
                    ),
            )
    }
    pub(super) fn cleanup_paths(&self, r: &Review, d: &Draft, i: usize, cx: &Context<Self>) -> Div {
        let tab = self.tab;
        let group = r.cleanup_group(tab, i);
        let mut body = stack().child(label(&group));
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
