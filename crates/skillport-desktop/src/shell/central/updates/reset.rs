//! Reset is target-wide, independent of inventory filters. Only successful
//! preview IDs and explicitly selected copy agents cross the confirmation.
use super::*;
use skillport_core::services::central_skills::BatchDeleteCentralSkillPreviewResult;

pub(super) struct Preview {
    data: Arc<BatchDeleteCentralSkillPreviewResult>,
    agents: Vec<String>,
    selected: HashSet<String>,
}
impl Preview {
    pub(super) fn new(data: Arc<BatchDeleteCentralSkillPreviewResult>) -> Self {
        let agents: std::collections::BTreeSet<_> = data
            .previews
            .iter()
            .flat_map(|p| p.copy_installations.iter().map(|i| i.agent_id.clone()))
            .collect();
        Self {
            data,
            agents: agents.into_iter().collect(),
            selected: HashSet::new(),
        }
    }
}
impl Center {
    pub(super) fn reset_form(&mut self, cx: &mut Context<Self>) -> Div {
        let Some(form) = self.reset.as_ref() else {
            return stack();
        };
        let n = form.data.previews.len();
        let mut body = stack()
            .child(
                div()
                    .text_role(TextRole::Title)
                    .child(t(u::resetUnknownSource)),
            )
            .child(note(t(u::resetUnknownSourceDesc), cx));
        if n == 0 {
            body = body.child(t(u::resetUnknownSourceEmpty))
        } else {
            let list = ui::virtual_list(
                cx.entity(),
                "reset-list",
                self.rows.sizes(n),
                |m, range, _, cx| {
                    let Some(form) = &m.reset else {
                        return Vec::new();
                    };
                    range
                        .map(|i| {
                            let item = &form.data.previews[i];
                            let id = item.skill_id.clone();
                            stack()
                                .debug_selector(move || format!("reset-{id}"))
                                .h(size::PAGE_HEADER)
                                .gap(spacing::XS)
                                .child(div().truncate().child(item.skill_name.clone()))
                                .child(note(item.central_path.clone(), cx).truncate())
                        })
                        .collect()
                },
            )
            .track_scroll(&self.review_scroll);
            body = body
                .child(
                    div()
                        .text_color(theme::tokens(cx).danger)
                        .child(count(u::resetUnknownSourceDanger, n)),
                )
                .child(div().h(size::PAGE_HEADER * (n.min(5) as f32)).child(list));
        }
        for failed in form.data.failed.iter().take(8) {
            body = body.child(
                line()
                    .child(failed.skill_id.clone())
                    .child(note(t(c::repositorySyncDeletePreviewUnavailable), cx)),
            )
        }
        if !form.agents.is_empty() {
            body = body.child(t(c::remoteMissingCopyInstalls))
        }
        for (i, agent) in form.agents.iter().cloned().enumerate() {
            let view = cx.weak_entity();
            body = body.child(
                ui::Checkbox::new(("reset-agent", i), form.selected.contains(&agent))
                    .label(agent.clone())
                    .on_change(move |_, _, cx| {
                        view.update(cx, |m, cx| {
                            if let Some(form) = &mut m.reset {
                                inventory::toggle(&mut form.selected, &agent);
                            }
                            cx.notify()
                        })
                        .ok();
                    }),
            );
        }
        body.child(
            line()
                .justify_end()
                .child(tagged(
                    "cancel-reset",
                    Button::new("cancel-reset", t(keys::common::cancel)).on_click(cx.listener(
                        |m, _, w, cx| {
                            m.reset = None;
                            m.error = None;
                            m.focus.focus(w, cx);
                            cx.notify()
                        },
                    )),
                ))
                .child(tagged(
                    "confirm-reset",
                    Button::new("confirm-reset", count(u::resetUnknownSourceConfirm, n))
                        .disabled(n == 0)
                        .destructive()
                        .on_click(cx.listener(|m, _, w, cx| {
                            if let Some(form) = &m.reset {
                                m.run(
                                    Command::Reset {
                                        skills: form
                                            .data
                                            .previews
                                            .iter()
                                            .map(|p| p.skill_id.clone())
                                            .collect(),
                                        agents: form.selected.iter().cloned().collect(),
                                    },
                                    w,
                                    cx,
                                );
                            }
                        })),
                )),
        )
    }
}
