//! Reset is target-wide, independent of inventory filters. Only successful
//! preview IDs and explicitly selected copy agents cross the confirmation.
use super::*;
use skillport_core::services::central_skills::BatchDeleteCentralSkillPreviewResult;

pub(super) struct Preview {
    data: Arc<BatchDeleteCentralSkillPreviewResult>,
    agents: Vec<String>,
    selected: HashSet<String>,
    rows: ui::FixedRows,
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
            rows: ui::FixedRows::new(list::preview_row_height()),
        }
    }
    pub(super) fn preview_count(&self) -> usize {
        self.data.previews.len()
    }
    pub(super) fn command(&self) -> Command {
        Command::Reset {
            skills: self
                .data
                .previews
                .iter()
                .map(|p| p.skill_id.clone())
                .collect(),
            agents: self.selected.iter().cloned().collect(),
        }
    }
}
impl Center {
    pub(super) fn reset_form(&mut self, cx: &mut Context<Self>) -> Div {
        let Some(form) = self.reset.as_mut() else {
            return stack();
        };
        let n = form.data.previews.len();
        let mut body = stack()
            .child(
                div()
                    .text_role(TextRole::Title)
                    .child(t(u::resetUnknownSource)),
            )
            .child(note(t(u::resetUnknownSourceDesc), cx))
            .child(
                note(t(u::resetUnknownSourceScopeNote), cx)
                    .debug_selector(|| "reset-target-scope-note".into()),
            );
        if n == 0 {
            body = body.child(t(u::resetUnknownSourceEmpty))
        } else {
            let height = list::preview_row_height();
            if form.rows.height() != height {
                form.rows = ui::FixedRows::new(height);
            }
            let list = ui::virtual_list(
                cx.entity(),
                "reset-list",
                form.rows.sizes(n),
                move |m, range, _, cx| {
                    let Some(form) = &m.reset else {
                        return Vec::new();
                    };
                    range
                        .map(|i| {
                            let item = &form.data.previews[i];
                            let id = item.skill_id.clone();
                            stack()
                                .debug_selector(move || format!("reset-{id}"))
                                .h(height)
                                .gap(spacing::XS)
                                .child(div().truncate().child(item.skill_name.clone()))
                                .child(note(item.central_path.clone(), cx).truncate())
                        })
                        .collect()
                },
            )
            .track_scroll(&self.review_scroll)
            .size_full();
            body = body
                .child(
                    div()
                        .text_color(theme::tokens(cx).danger)
                        .child(count(u::resetUnknownSourceDanger, n)),
                )
                .child(
                    div()
                        .debug_selector(|| "reset-preview-list".into())
                        .h(height * (n.min(5) as f32))
                        .child(list),
                );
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
            let agent_name = super::identity::agent_display_name(&self.platforms, &agent, cx);
            body = body.child(
                ui::Checkbox::new(("reset-agent", i), form.selected.contains(&agent))
                    .label(agent_name)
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
        body
    }
}
