//! Decision editor for one virtual row. A single retained input belongs to
//! the dialog, never to a recycled list cell.
use super::inventory::toggle;
use super::*;
use crate::views::central::updates::{source_url, Choice};

pub(super) fn choice_label(choice: &Choice, skipped: bool) -> i18n::Key {
    match choice {
        Choice::Pending => u::defer,
        Choice::Import => c::repositorySyncResolution::overwrite,
        Choice::Rename(_) => u::actions::rename,
        Choice::Skip if skipped => c::repositorySyncSkippedAction::keep,
        Choice::Skip => u::actions::skip,
        Choice::DeleteConflict => c::repositorySyncDeleteOldSkill,
        Choice::Reshow => c::repositorySyncSkippedAction::unskip,
    }
}
impl Center {
    pub(super) fn repo_label(&self, id: Option<&str>) -> SharedString {
        id.map(|id| {
            self.library
                .repositories
                .iter()
                .find(|item| item.repository.id == id)
                .map(|r| r.repository.name.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(id)
                .to_owned()
                .into()
        })
        .unwrap_or_else(|| t(u::sourceRepositoryUnknown))
    }
    fn source_info(
        &self,
        id: Option<&str>,
        source: Option<&str>,
        path: Option<&str>,
        cx: &App,
    ) -> Div {
        let repo = id
            .and_then(|id| {
                self.library
                    .repositories
                    .iter()
                    .find(|r| r.repository.id == id)
            })
            .map(|item| &item.repository);
        let recorded = source.or_else(|| repo.and_then(|r| r.url.as_deref()));
        let url = crate::views::detail::github_url(
            recorded,
            repo.and_then(|r| r.owner.as_deref()),
            repo.and_then(|r| r.repo.as_deref()),
        )
        .or_else(|| recorded.map(str::to_owned));
        let mut body = stack()
            .debug_selector(|| "source-details".into())
            .child(note(
                t_with(u::repositorySource, &[("repository", &self.repo_label(id))]),
                cx,
            ));
        if let Some(path) = path {
            body = body.child(note(t_with(u::sourcePath, &[("path", path)]), cx))
        }
        if let Some(url) = url {
            let selector = format!("source-details-url:{url}");
            body = body.child(note(url, cx).debug_selector(move || selector.clone()))
        }
        body
    }
    pub(super) fn edit_row(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.is_locked() {
            return;
        }
        self.expanded = false;
        self.pane = Pane::Edit(i);
        self.focus.focus(w, cx);
        if let (Some(r), Some(d)) = (&self.review, &self.draft) {
            let pair = match self.tab {
                Tab::Added => Some((&r.data.remote_added[i], &d.added[i])),
                Tab::Skipped => Some((&r.skipped[i], &d.skipped[i])),
                _ => None,
            };
            if let Some((item, choice)) = pair {
                let id = match choice {
                    Choice::Rename(value) => value,
                    _ => &item.skill_id,
                };
                self.rename
                    .update(cx, |input, cx| input.set_value(id.clone(), w, cx));
            }
        }
        cx.notify();
    }
    fn choice_mut(&mut self, i: usize) -> Option<&mut Choice> {
        let draft = self.draft.as_mut()?;
        match self.tab {
            Tab::Added => draft.added.get_mut(i),
            Tab::Skipped => draft.skipped.get_mut(i),
            _ => None,
        }
    }
    pub(super) fn name_changed(&mut self, text: String, cx: &mut Context<Self>) {
        if let Pane::Edit(i) = self.pane {
            if let Some(Choice::Rename(name)) = self.choice_mut(i) {
                *name = text;
                cx.notify()
            }
        }
    }
    pub(super) fn edit(&self, i: usize, r: &Review, d: &Draft, cx: &Context<Self>) -> Div {
        let mut body = stack();
        if self.tab == Tab::Updates {
            let entry = &r.data.updatable[i];
            let state = &entry.state;
            body = body.child(state.skill_id.clone()).child(self.source_info(
                entry.repository_id.as_deref(),
                source_url(state, entry.diagnostics.as_ref()),
                state.source_path.as_deref(),
                cx,
            ));
        } else if matches!(self.tab, Tab::Duplicates | Tab::Leftovers) {
            body = self.cleanup_paths(r, d, i, cx)
        } else if self.tab == Tab::Missing {
            let id = &r.data.remote_missing[i].state.skill_id;
            let skill = id.clone();
            let entry = &r.data.remote_missing[i];
            body = body
                .child(id.clone())
                .child(self.source_info(
                    entry.repository_id.as_deref(),
                    source_url(&entry.state, entry.diagnostics.as_ref()),
                    entry.state.source_path.as_deref(),
                    cx,
                ))
                .child(
                    Button::new(
                        "remove-skill",
                        t(if d.delete.contains(id) {
                            c::remoteMissingDelete
                        } else {
                            c::remoteMissingKeep
                        }),
                    )
                    .on_click(cx.listener(move |m, _, _, cx| {
                        if let Some(d) = &mut m.draft {
                            toggle(&mut d.delete, &skill);
                        }
                        cx.notify();
                    })),
                );
            if d.delete.contains(id) {
                body = body.child(self.copies(id, r, d, cx))
            }
        } else {
            let skipped = self.tab == Tab::Skipped;
            let (item, choice) = if skipped {
                (&r.skipped[i], &d.skipped[i])
            } else {
                (&r.data.remote_added[i], &d.added[i])
            };
            let mut options = vec![
                ("choose-skip", Choice::Skip),
                ("choose-import", Choice::Import),
                (
                    "choose-rename",
                    Choice::Rename(self.rename.read(cx).value().to_string()),
                ),
            ];
            options.push(if skipped {
                ("choose-reshow", Choice::Reshow)
            } else {
                ("choose-pending", Choice::Pending)
            });
            body = body
                .child(
                    div()
                        .text_role(TextRole::Title)
                        .child(item.skill_name.clone()),
                )
                .child(self.source_info(
                    Some(&item.repository_id),
                    None,
                    Some(&item.source_path),
                    cx,
                ));
            if let Some(old) = &item.conflict_existing_skill_id {
                let existing = self
                    .library
                    .rows
                    .iter()
                    .find(|r| r.skill.id == *old)
                    .and_then(|r| r.skill.source_path.as_deref())
                    .map(SharedString::from)
                    .unwrap_or_else(|| t(c::updateConfirmSourceUnknown));
                body = body.child(t_with(
                    c::repositorySyncConflict,
                    &[
                        ("remoteSource", &item.source_path),
                        ("skill", old),
                        ("existingSource", &existing),
                    ],
                ));
                if r.previews.contains_key(old) {
                    options.push(("choose-delete-existing", Choice::DeleteConflict))
                } else {
                    body = body.child(note(t(c::repositorySyncDeletePreviewUnavailable), cx))
                }
            }
            body = body.child(line().flex_wrap().children(options.into_iter().map(
                |(id, value)| {
                    let current = std::mem::discriminant(&value) == std::mem::discriminant(choice);
                    let button = Button::new(id, t(choice_label(&value, skipped))).on_click(
                        cx.listener(move |m, _, _, cx| {
                            if let Some(choice) = m.choice_mut(i) {
                                *choice = value.clone();
                            }
                            cx.notify();
                        }),
                    );
                    tagged(
                        id,
                        if current {
                            button.icon(IconName::Check)
                        } else {
                            button
                        },
                    )
                },
            )));
            if matches!(choice, Choice::Rename(_)) {
                body = body.child(tagged(
                    "rename-field",
                    ui::TextInput::new("rename", &self.rename)
                        .label(t(c::repositorySyncRenameLabel)),
                ));
                if let Err(key) = d.decisions(r, false) {
                    body = body.child(div().text_color(theme::tokens(cx).danger).child(t(key)))
                }
            }
            if let (Choice::DeleteConflict, Some(id)) = (choice, &item.conflict_existing_skill_id) {
                body = body
                    .child(t(c::repositorySyncDeleteOldSkillDesc))
                    .child(self.copies(id, r, d, cx));
            }
        }
        body
    }
    fn copies(&self, id: &str, r: &Review, d: &Draft, cx: &Context<Self>) -> Div {
        let Some(preview) = r.previews.get(id) else {
            return stack().child(t(c::repositorySyncDeletePreviewUnavailable));
        };
        let mut body = stack().child(note(
            t_with(
                c::repositorySyncCentralPath,
                &[("path", &preview.central_path)],
            ),
            cx,
        ));
        if !preview.auto_removed_agent_ids.is_empty() {
            let names: Vec<String> = preview
                .auto_removed_agent_ids
                .iter()
                .map(|agent_id| self.agent_label(agent_id, cx).to_string())
                .collect();
            body = body.child(note(
                t_with(
                    c::repositorySyncAutoRemovedLinks,
                    &[("platforms", &names.join(", "))],
                ),
                cx,
            ))
        }
        for (i, copy) in preview.copy_installations.iter().enumerate() {
            let agent = copy.agent_id.clone();
            let agent_name = self.agent_label(&agent, cx);
            let on = d.copies.get(id).is_some_and(|s| s.copies.contains(&agent));
            let key = id.to_string();
            let this = cx.weak_entity();
            body = body.child(
                ui::Checkbox::new(("remove-copy", i), on)
                    .label(t_with(
                        c::remoteMissingCopyLabel,
                        &[("skill", id), ("platform", &agent_name)],
                    ))
                    .on_change(move |_, _, cx| {
                        this.update(cx, |m, cx| {
                            if let Some(d) = &mut m.draft {
                                toggle(&mut d.copies.entry(key.clone()).or_default().copies, &agent)
                            }
                            cx.notify();
                        })
                        .ok();
                    }),
            );
        }
        body
    }
}
