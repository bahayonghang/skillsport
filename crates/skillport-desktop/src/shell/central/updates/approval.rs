use super::*;
use crate::views::central::updates::{decision_count, mirror_request};
impl Center {
    pub(super) fn force_controls(&self, r: &Review, d: &Draft, cx: &Context<Self>) -> Div {
        let mut actions = line();
        if self.tab == Tab::Updates && !r.data.updatable.is_empty() {
            let n = d.updates.len();
            actions = actions
                .child(self.toggle_selection(n, r.data.updatable.len(), cx))
                .child(tagged(
                    "force-update",
                    Button::new("force-update", count(u::forceUpdateSelected, n))
                        .disabled(n == 0)
                        .on_click(cx.listener(|m, _, _, cx| {
                            m.pane = Pane::Force;
                            cx.notify()
                        })),
                ));
        }
        if !r.repository && mirror_request(&self.scope).is_some() {
            actions = actions.child(tagged(
                "force-mirror",
                Button::new("force-mirror", t(u::forceMirrorRepositories)).on_click(cx.listener(
                    |m, _, _, cx| {
                        m.pane = Pane::Mirror;
                        cx.notify()
                    },
                )),
            ))
        }
        actions
    }
    pub(super) fn toggle_selection(&self, n: usize, len: usize, cx: &Context<Self>) -> Div {
        tagged(
            "toggle-selection",
            Button::new(
                "toggle-selection",
                t(if n == len {
                    u::deselectAll
                } else {
                    u::selectAll
                }),
            )
            .on_click(cx.listener(move |m, _, _, cx| {
                if let (Some(review), Some(d)) = (&m.review, &mut m.draft) {
                    if n == len {
                        d.updates.clear()
                    } else {
                        d.updates = review
                            .data
                            .updatable
                            .iter()
                            .map(|s| s.state.skill_id.clone())
                            .collect()
                    }
                }
                cx.notify()
            })),
        )
    }
    pub(super) fn approval(&self, r: &Review, d: &Draft, cx: &Context<Self>) -> Div {
        let mut body = stack();
        let clear = self.pane == Pane::Clear;
        let mut danger = true;
        let pane = self.pane;
        if clear {
            body = body.child(t(u::clearInventory))
        } else if pane == Pane::Cleanup {
            body = body.child(count(
                u::deletedPlatformCopies::cleanupAllConfirm,
                d.decisions(r, true).as_ref().map_or(0, decision_count),
            ));
        } else if pane == Pane::Force {
            body = body.child(count(u::forceUpdateConfirm, d.updates.len()));
        } else if pane == Pane::Mirror {
            let Some(request) = mirror_request(&self.scope) else {
                return body;
            };
            body = body
                .child(t_with(
                    u::forceMirrorConfirm,
                    &[
                        ("repositories", &request.repository_ids.len().to_string()),
                        ("updates", &r.data.updatable.len().to_string()),
                        ("additions", &r.data.remote_added.len().to_string()),
                        ("deletes", &r.data.remote_missing.len().to_string()),
                    ],
                ))
                .children(request.repository_ids);
        } else if let Ok(plan) = d.decisions(r, false) {
            let deletes = plan.delete_missing.len();
            danger = deletes > 0
                || !plan.remove_deleted_platform_copies.is_empty()
                || !plan.remove_platform_duplicates.is_empty();
            body = body
                .child(t_with(
                    c::repositorySyncSummaryActions,
                    &[
                        ("total", &decision_count(&plan).to_string()),
                        ("deleting", &deletes.to_string()),
                    ],
                ))
                .child(note(
                    t_with(
                        u::selectionSummary,
                        &[
                            ("updatable", &plan.updates.len().to_string()),
                            (
                                "added",
                                &(plan
                                    .import_additions
                                    .iter()
                                    .map(|g| g.selections.len())
                                    .sum::<usize>()
                                    + plan.skip_additions.len()
                                    + plan.unskip_additions.len())
                                .to_string(),
                            ),
                            ("missing", &r.data.remote_missing.len().to_string()),
                            (
                                "duplicates",
                                &plan
                                    .remove_platform_duplicates
                                    .iter()
                                    .map(|g| g.paths.len())
                                    .sum::<usize>()
                                    .to_string(),
                            ),
                            (
                                "deletedPlatformCopies",
                                &plan
                                    .remove_deleted_platform_copies
                                    .iter()
                                    .map(|g| g.paths.len())
                                    .sum::<usize>()
                                    .to_string(),
                            ),
                        ],
                    ),
                    cx,
                ));
            if !plan.keep_missing.is_empty() {
                body = body.child(t(u::keepAndDetach))
            }
            for request in plan.delete_missing.iter().take(8) {
                body = body.child(
                    div()
                        .text_color(theme::tokens(cx).danger)
                        .child(request.skill_id.clone()),
                );
            }
        }
        let submit = Button::new(
            "approve-decisions",
            t(if clear {
                u::clearInventory
            } else {
                u::actions::apply
            }),
        )
        .on_click(cx.listener(move |m, _, _, cx| match pane {
            Pane::Clear => m.run(Command::Clear, cx),
            Pane::Cleanup => m.apply(true, cx),
            Pane::Mirror => m.run(Command::Mirror, cx),
            Pane::Force => {
                if let (Some(review), Some(d)) = (&m.review, &m.draft) {
                    if let Some(req) = d.force(review) {
                        m.run(Command::Force(req), cx)
                    }
                }
            }
            _ => m.apply(false, cx),
        }));
        body.child(
            line()
                .justify_end()
                .child(tagged(
                    "cancel-decisions",
                    Button::new("cancel-decisions", t(keys::common::cancel)).on_click(cx.listener(
                        |m, _, _, cx| {
                            m.pane = Pane::List;
                            cx.notify()
                        },
                    )),
                ))
                .child(tagged(
                    "approve-decisions",
                    if danger {
                        submit.destructive()
                    } else {
                        submit.primary()
                    },
                )),
        )
    }
}
