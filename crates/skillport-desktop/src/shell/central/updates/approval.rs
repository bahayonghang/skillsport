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
                        .on_click(cx.listener(|m, _, w, cx| m.show_pane(Pane::Force, w, cx))),
                ));
        }
        if !r.repository && mirror_request(&self.scope).is_some() {
            actions = actions.child(tagged(
                "force-mirror",
                Button::new("force-mirror", t(u::forceMirrorRepositories))
                    .on_click(cx.listener(|m, _, w, cx| m.run(Command::PreviewMirror, w, cx))),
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
            let Ok(plan) = d.decisions(r, true) else {
                return body;
            };
            body = body
                .child(count(
                    u::deletedPlatformCopies::cleanupAllConfirm,
                    decision_count(&plan),
                ))
                .child(removals(plan, &self.review_scroll, cx));
        } else if pane == Pane::Force {
            body = body.child(count(u::forceUpdateConfirm, d.updates.len()));
        } else if pane == Pane::Mirror {
            let Some(plan) = &self.mirror else {
                return body;
            };
            body = body.child(mirror_review(plan, &self.review_scroll, cx));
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
            if danger {
                body = body.child(removals(plan, &self.review_scroll, cx));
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
        .on_click(cx.listener(move |m, _, w, cx| match pane {
            Pane::Clear => m.run(Command::Clear, w, cx),
            Pane::Cleanup => m.apply(true, w, cx),
            Pane::Mirror => {
                if let Some(plan) = m.mirror.take() {
                    m.run(Command::Mirror(plan), w, cx)
                }
            }
            Pane::Force => {
                if let (Some(review), Some(d)) = (&m.review, &m.draft) {
                    if let Some(req) = d.force(review) {
                        m.run(Command::Force(req), w, cx)
                    }
                }
            }
            _ => m.apply(false, w, cx),
        }));
        body.child(
            line()
                .justify_end()
                .child(tagged(
                    "cancel-decisions",
                    Button::new("cancel-decisions", t(keys::common::cancel))
                        .on_click(cx.listener(|m, _, w, cx| m.show_pane(Pane::List, w, cx))),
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

/// Every destructive selection stays reviewable, including off-screen paths.
fn removals(
    plan: skillport_core::services::central_updates::inventory::SkillUpdateDecisions,
    scroll: &ui::VirtualListScrollHandle,
    cx: &Context<Center>,
) -> Div {
    let mut rows = Vec::new();
    for request in plan.delete_missing {
        rows.push((
            format!("delete-review-{}", request.skill_id),
            request.skill_id,
            request.remove_agent_ids.join(", "),
        ));
    }
    for (agent, skill, paths) in plan
        .remove_platform_duplicates
        .into_iter()
        .map(|g| (g.agent_id, g.skill_id, g.paths))
        .chain(
            plan.remove_deleted_platform_copies
                .into_iter()
                .map(|g| (g.agent_id, g.skill_id, g.paths)),
        )
    {
        for path in paths {
            rows.push((
                format!("cleanup-review-{}", rows.len()),
                t_with(u::duplicateGroup, &[("agent", &agent), ("skill", &skill)]).to_string(),
                path,
            ));
        }
    }
    review_rows(rows, scroll, cx)
}

fn mirror_review(
    plan: &MirrorPlan,
    scroll: &ui::VirtualListScrollHandle,
    cx: &Context<Center>,
) -> Div {
    let mut rows = Vec::new();
    let mut copies = 0;
    let mut add = |action, id: &str, detail: String| {
        rows.push((
            format!("mirror-review-{}", rows.len()),
            format!("{} · {id}", t(action)),
            detail,
        ));
    };
    for item in plan.deletions() {
        add(
            u::actions::delete,
            &item.skill_id,
            item.central_path.clone(),
        );
        for copy in &item.copy_installations {
            copies += 1;
            add(
                u::mirrorDeleteCopy,
                &format!("{} · {}", item.skill_id, copy.agent_id),
                copy.path.clone(),
            );
        }
        for agent in &item.auto_removed_agent_ids {
            add(u::mirrorUnlink, &item.skill_id, agent.clone());
        }
    }
    for id in plan.updates() {
        add(u::actions::overwrite, id, String::new());
    }
    for (repo, path, id) in plan.additions() {
        add(keys::common::import, id, format!("{repo} · {path}"));
    }
    stack()
        .child(t_with(
            u::mirrorPlan,
            &[
                ("updates", &plan.updates().len().to_string()),
                ("additions", &plan.additions().len().to_string()),
                ("deletes", &plan.deletions().len().to_string()),
                ("copies", &copies.to_string()),
            ],
        ))
        .child(note(plan.repositories().collect::<Vec<_>>().join(", "), cx).truncate())
        .child(review_rows(rows, scroll, cx))
}

fn review_rows(
    rows: Vec<(String, String, String)>,
    scroll: &ui::VirtualListScrollHandle,
    cx: &Context<Center>,
) -> Div {
    let n = rows.len();
    let sizes = ui::FixedRows::new(size::PAGE_HEADER).sizes(n);
    let list = ui::virtual_list(
        cx.entity(),
        "removal-review",
        sizes,
        move |_, range, _, cx| {
            range
                .map(|i| {
                    let (selector, title, path) = &rows[i];
                    let selector = selector.clone();
                    stack()
                        .debug_selector(move || selector.clone())
                        .gap(spacing::XS)
                        .h(size::PAGE_HEADER)
                        .child(ui::with_tooltip(
                            ("review-title", i),
                            title.clone().into(),
                            div()
                                .truncate()
                                .text_color(theme::tokens(cx).danger)
                                .child(title.clone()),
                        ))
                        .child(ui::with_tooltip(
                            ("review-path", i),
                            path.clone().into(),
                            note(path.clone(), cx).truncate(),
                        ))
                })
                .collect()
        },
    )
    .track_scroll(scroll);
    div().h(size::PAGE_HEADER * (n.min(5) as f32)).child(list)
}
