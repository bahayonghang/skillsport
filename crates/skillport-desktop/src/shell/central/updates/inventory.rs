use super::*;
use crate::views::central::updates::decision_count;
use skillport_core::services::central_updates::inventory::{
    FailedRepository, SkillRefreshScopeKind as Kind,
};

fn tab_label(t: Tab) -> (&'static str, i18n::Key) {
    use Tab::*;
    match t {
        Updates => ("update-tab-updates", u::tabs::updatable),
        Added => ("update-tab-added", u::tabs::added),
        Skipped => ("update-tab-skipped", c::repositorySyncSkippedChip),
        Missing => ("update-tab-missing", u::tabs::missing),
        Failed => ("update-tab-failed", u::tabs::failed),
        Duplicates => ("update-tab-duplicates", u::tabs::duplicates),
        Leftovers => ("update-tab-leftovers", u::tabs::deletedPlatformCopies),
        Unsupported => ("update-tab-unsupported", u::tabs::unsupported),
        Orphans => ("update-tab-orphans", u::tabs::orphans),
    }
}
pub(super) fn toggle(set: &mut HashSet<String>, id: &str) {
    if !set.remove(id) {
        set.insert(id.into());
    }
}
fn failure_message(f: &FailedRepository) -> SharedString {
    use u::failed::diagnosticReasons as d;
    match (f.error_code.as_deref(), f.diagnostic_category.as_deref()) {
        (Some("github_import.transport_failed"), Some("github_import.archive_timeout")) => {
            t(d::archiveTimeout)
        }
        (Some("github_import.transport_failed"), Some("github_import.archive_response_body")) => {
            t(d::archiveResponseBody)
        }
        (Some(code), _) => i18n::format_backend_error(&skillport_core::ipc_error::IpcError::from(
            format!("{code}:"),
        )),
        _ => t(keys::shell::operationFailed),
    }
}
impl Center {
    fn tools(&self, review: &Review, cx: &Context<Self>) -> Div {
        if let Some(agent) = self.opener.agents.first() {
            return stack().child(line().child(t(u::scopePlatform)).child(agent.clone()));
        }
        if review.repository {
            return stack()
                .child(
                    div()
                        .text_role(TextRole::Title)
                        .child(t(c::repositorySyncTitle)),
                )
                .child(note(t(c::repositorySyncLargeDialogDesc), cx));
        }
        let options = [
            (Kind::All, u::scopeAll),
            (Kind::Repositories, u::scopeRepository),
            (Kind::Skills, u::scopeCurrent),
            (Kind::Platform, u::scopePlatform),
        ]
        .into_iter()
        .filter(|(k, _)| self.opener.available(*k))
        .collect::<Vec<_>>();
        let entity = cx.weak_entity();
        let scope = ui::Select::new("update-scope", t(u::scopeLabel))
            .options(options.iter().map(|(_, key)| t(*key)))
            .selected(options.iter().position(|(k, _)| *k == self.scope.kind))
            .on_change(move |index, _, cx| {
                entity
                    .update(cx, |m, cx| {
                        m.scope = m.opener.request(
                            options[index].0,
                            m.scope.mode.unwrap_or(SkillRefreshMode::Regular),
                        );
                        m.review = None;
                        m.run(Command::Load, cx);
                    })
                    .ok();
            });
        let entity = cx.weak_entity();
        let mode = ui::Select::new("update-mode", t(u::modeLabel))
            .options([t(u::modeRegular), t(u::modeSync)])
            .selected(Some(usize::from(
                self.scope.mode == Some(SkillRefreshMode::Sync),
            )))
            .on_change(move |index, _, cx| {
                entity
                    .update(cx, |m, cx| {
                        m.scope.mode = Some(if index == 0 {
                            SkillRefreshMode::Regular
                        } else {
                            SkillRefreshMode::Sync
                        });
                        m.review = None;
                        m.run(Command::Load, cx);
                    })
                    .ok();
            });
        let mut tools = stack().child(
            line()
                .child(div().flex_1().min_w_0().child(scope))
                .child(div().flex_1().min_w_0().child(mode))
                .child(
                    Button::new("refresh-inventory", t(u::refreshButton))
                        .on_click(cx.listener(|m, _, _, cx| m.run(Command::Refresh, cx))),
                )
                .child(
                    Button::new("clear-inventory", t(u::clearInventory))
                        .ghost()
                        .on_click(cx.listener(|m, _, _, cx| {
                            m.pane = Pane::Clear;
                            cx.notify()
                        })),
                ),
        );
        if !review.data.generated_at.is_empty() {
            tools = tools.child(note(
                t_with(u::lastRefreshedAt, &[("time", &review.data.generated_at)]),
                cx,
            ))
        }
        tools.child(
            line().child(tagged(
                "preview-reset",
                Button::new("preview-reset", t(u::resetUnknownSource))
                    .ghost()
                    .on_click(cx.listener(|m, _, _, cx| m.run(Command::PreviewReset, cx))),
            )),
        )
    }
    fn tabs(&self, r: &Review, cx: &Context<Self>) -> Div {
        line().flex_wrap().children(r.tabs().iter().map(|&tab| {
            let (id, key) = tab_label(tab);
            let button = Button::new(id, count(key, r.count(tab))).on_click(cx.listener(
                move |m, _, _, cx| {
                    if m.tab != tab {
                        m.scroll = ui::VirtualListScrollHandle::new();
                    }
                    m.tab = tab;
                    cx.notify()
                },
            ));
            tagged(
                id,
                if self.tab == tab {
                    button.icon(IconName::Check)
                } else {
                    button.ghost()
                },
            )
        }))
    }
    fn tab_controls(&self, r: &Review, cx: &Context<Self>) -> Div {
        let mut tools = line().flex_wrap();
        match self.tab {
            Tab::Duplicates | Tab::Leftovers => return self.cleanup_controls(r, cx),
            Tab::Missing => {
                tools = tools.child(note(
                    count(c::remoteMissingDesc, r.data.remote_missing.len()),
                    cx,
                ));
                for (id, label, delete) in [
                    ("update-keep-all", c::repositorySyncKeepAll, false),
                    (
                        "update-delete-all",
                        c::repositorySyncDeleteAllRemovable,
                        true,
                    ),
                ] {
                    tools = tools.child(tagged(
                        id,
                        Button::new(id, t(label))
                            .disabled(delete && r.previews.is_empty())
                            .on_click(cx.listener(move |m, _, _, cx| {
                                if let (Some(r), Some(d)) = (&m.review, &mut m.draft) {
                                    d.select_missing(r, delete);
                                }
                                cx.notify();
                            })),
                    ));
                }
            }
            Tab::Failed => {
                if let Some((ids, mode)) = r.retry(None) {
                    tools = tools.child(
                        Button::new("retry-all", count(u::failed::retryAll, ids.len())).on_click(
                            cx.listener(move |m, _, _, cx| {
                                m.run(Command::Retry(ids.clone(), mode), cx)
                            }),
                        ),
                    );
                }
            }
            _ => {}
        }
        tools
    }
    pub(super) fn inventory(&mut self, cx: &mut Context<Self>) -> Div {
        if (self.confirm || !self.opener.agents.is_empty())
            && self.report.is_some()
            && self.review.is_some()
        {
            return stack();
        }
        let Some(review) = &self.review else {
            return stack().child(
                Button::new("load", t(keys::common::retry))
                    .on_click(cx.listener(|m, _, _, cx| m.run(Command::Load, cx))),
            );
        };
        let len = review.count(self.tab);
        let mut body = stack();
        let Some(d) = self.draft.as_ref() else {
            return body;
        };
        if self.confirm {
            if len == 0 {
                return body.child(t(c::updateConfirmEmpty));
            }
            body = body.child(count(c::updateConfirmDesc, len));
        } else {
            if let Pane::Edit(i) = self.pane {
                return self.edit(i, review, d, cx);
            }
            if self.pane != Pane::List {
                return self.approval(review, d, cx);
            }
            body = body
                .child(self.tools(review, cx))
                .child(self.tabs(review, cx));
            if let Some(e) = &review.preview_error {
                body = body.child(i18n::format_backend_error(e))
            }
            if len == 0 {
                body = body.child(note(
                    t(if self.tab == Tab::Orphans {
                        u::orphansComingSoon
                    } else {
                        u::tabEmpty
                    }),
                    cx,
                ))
            } else {
                body = body.child(self.tab_controls(review, cx))
            }
        }
        if self.tab == Tab::Unsupported {
            body = body.child(t(u::unsupportedDescription))
        }
        let sizes = self.rows.sizes(len);
        let list = ui::virtual_list(
            cx.entity(),
            ("inventory", self.tab as usize),
            sizes,
            |m, range, _, cx| range.map(|i| m.row(i, cx)).collect(),
        )
        .track_scroll(&self.scroll);
        body = body.child(div().h(size::PAGE_HEADER * (len.min(6) as f32)).child(list));
        if self.confirm {
            if self.queued.is_some() {
                body = body.child(
                    Button::new("defer-updates", t(u::actions::skip))
                        .on_click(cx.listener(|m, _, _, cx| m.proceed(cx))),
                );
            }
            let n = self.draft.as_ref().map_or(0, |d| d.updates.len());
            body = body.child(
                line()
                    .justify_between()
                    .child(self.toggle_selection(n, len, cx))
                    .child(
                        div().debug_selector(|| "confirm-update".into()).child(
                            Button::new("confirm-update", count(c::updateConfirmApply, n))
                                .primary()
                                .disabled(n == 0)
                                .on_click(cx.listener(|m, _, _, cx| m.apply(false, cx))),
                        ),
                    ),
            );
        }
        if !self.confirm {
            body = body.child(self.force_controls(review, d, cx));
            let decisions = d.decisions(review, false);
            let n = decisions.as_ref().map_or(0, decision_count);
            if let Err(e) = decisions {
                body = body.child(div().text_color(theme::tokens(cx).danger).child(t(e)))
            }
            body = body.child(
                line()
                    .justify_between()
                    .child(note(count(u::selected, n), cx))
                    .child(tagged(
                        "apply-decisions",
                        Button::new("apply-decisions", count(u::applySelected, n))
                            .primary()
                            .disabled(n == 0)
                            .on_click(cx.listener(|m, _, _, cx| {
                                m.pane = Pane::Apply;
                                cx.notify()
                            })),
                    )),
            );
        }
        body
    }
    pub(super) fn apply(&mut self, cleanup_only: bool, cx: &mut Context<Self>) {
        if let (Some(review), Some(d)) = (&self.review, &self.draft) {
            match d.decisions(review, cleanup_only) {
                Ok(decisions) => self.run(
                    if review.repository {
                        Command::Sync(Box::new(decisions))
                    } else {
                        Command::Apply(Box::new(decisions))
                    },
                    cx,
                ),
                Err(e) => {
                    self.error = Some(t(e));
                    cx.notify()
                }
            }
        }
    }
    fn row(&self, i: usize, cx: &Context<Self>) -> Div {
        let mut row = stack()
            .h(size::PAGE_HEADER)
            .justify_center()
            .gap(spacing::XS)
            .border_b_1()
            .border_color(theme::tokens(cx).divider);
        let (Some(review), Some(d)) = (&self.review, &self.draft) else {
            return row;
        };
        if matches!(self.tab, Tab::Duplicates | Tab::Leftovers) {
            return row.child(self.cleanup_row(review, d, i, cx));
        }
        if matches!(self.tab, Tab::Added | Tab::Skipped) {
            let (item, choice) = if self.tab == Tab::Added {
                (&review.data.remote_added[i], &d.added[i])
            } else {
                (&review.skipped[i], &d.skipped[i])
            };
            let selector = format!("addition-{}", item.skill_id);
            let label = super::edit::choice_label(choice, self.tab == Tab::Skipped);
            row = row
                .child(
                    line()
                        .justify_between()
                        .debug_selector(move || selector.clone())
                        .child(div().flex_1().truncate().child(item.skill_name.clone()))
                        .child(
                            div()
                                .debug_selector(move || format!("edit-addition-{i}"))
                                .child(
                                    Button::new(("edit-add", i), t(label))
                                        .trailing_icon(IconName::ChevronRight)
                                        .on_click(
                                            cx.listener(move |m, _, w, cx| m.edit_row(i, w, cx)),
                                        ),
                                ),
                        ),
                )
                .child(
                    note(
                        format!(
                            "{}  {}",
                            self.repo_label(Some(&item.repository_id)),
                            item.source_path
                        ),
                        cx,
                    )
                    .truncate(),
                );
        }
        if self.tab == Tab::Missing {
            let current = &review.data.remote_missing[i];
            let id = current.state.skill_id.clone();
            let selected = d.delete.contains(&id);
            let selector = format!("update-missing-{id}");
            let available = review.previews.contains_key(&id);
            let label = t(if selected {
                c::remoteMissingDelete
            } else {
                c::remoteMissingKeep
            });
            let path = current.state.source_path.as_deref().unwrap_or_default();
            let repo = self.repo_label(current.repository_id.as_deref());
            row = row
                .child(
                    line()
                        .justify_between()
                        .debug_selector(move || selector.clone())
                        .child(div().truncate().child(id.clone()))
                        .child(
                            Button::new(("missing-detail", i), t(c::remoteMissingCopyInstalls))
                                .ghost()
                                .disabled(!available)
                                .on_click(cx.listener(move |m, _, w, cx| m.edit_row(i, w, cx))),
                        )
                        .child(
                            Button::new(("missing", i), label)
                                .disabled(!available)
                                .on_click(cx.listener(move |m, _, _, cx| {
                                    if let Some(d) = &mut m.draft {
                                        toggle(&mut d.delete, &id);
                                    }
                                    cx.notify()
                                })),
                        ),
                )
                .child(
                    note(
                        if available {
                            format!("{repo}  {path}").into()
                        } else {
                            t(c::repositorySyncDeletePreviewUnavailable)
                        },
                        cx,
                    )
                    .truncate(),
                );
        }
        if self.tab == Tab::Failed {
            let failure = &review.data.failed_repositories[i];
            let mut actions = line().child(
                div()
                    .flex_1()
                    .truncate()
                    .child(failure.repository_id.clone()),
            );
            if failure.error_code.as_deref() == Some("github_import.configured_token_failed") {
                actions = actions.child(
                    Button::new(("token", i), t(u::failed::openGitHubTokenSettings))
                        .on_click(cx.listener(|m, _, w, cx| m.settings("github-pat", w, cx))),
                );
            }
            if let Some((ids, mode)) = review.retry(Some(i)) {
                actions = actions.child(
                    div()
                        .debug_selector(move || format!("retry-repository-{i}"))
                        .child(
                            Button::new(
                                ("retry", i),
                                t(if mode.is_some() {
                                    u::failed::recheckWithSync
                                } else {
                                    u::failed::retry
                                }),
                            )
                            .on_click(cx.listener(
                                move |m, _, _, cx| m.run(Command::Retry(ids.clone(), mode), cx),
                            )),
                        ),
                );
            }
            row = row
                .child(actions)
                .child(note(failure_message(failure), cx).truncate());
        }
        if self.tab == Tab::Orphans {
            let item = &review.data.orphans[i];
            row = row
                .child(item.skill_id.clone())
                .child(note(item.broken_path.clone(), cx).truncate());
        }
        if self.tab == Tab::Updates {
            let item = &review.data.updatable[i].state;
            let id = item.skill_id.clone();
            let selector = format!("update-select-{id}");
            let view = cx.weak_entity();
            let check = ui::Checkbox::new(("update-skill", i), d.updates.contains(&id))
                .label(id.clone())
                .on_change(move |on, _, cx| {
                    view.update(cx, |m, cx| {
                        if let Some(d) = &mut m.draft {
                            if on {
                                d.updates.insert(id.clone());
                            } else {
                                d.updates.remove(&id);
                            }
                        }
                        cx.notify();
                    })
                    .ok();
                });
            row = row
                .child(
                    line()
                        .justify_between()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .debug_selector(move || selector.clone())
                                .child(check),
                        )
                        .child(
                            div()
                                .debug_selector(move || format!("update-source-{i}"))
                                .child(
                                    Button::new(("update-source", i), t(u::sourceRepositoryLabel))
                                        .ghost()
                                        .trailing_icon(IconName::ChevronRight)
                                        .on_click(
                                            cx.listener(move |m, _, w, cx| m.edit_row(i, w, cx)),
                                        ),
                                ),
                        ),
                )
                .child(note(
                    item.source_path
                        .clone()
                        .map(SharedString::from)
                        .unwrap_or_else(|| t(c::updateConfirmSourceUnknown)),
                    cx,
                ));
        }
        if self.tab == Tab::Unsupported {
            let skill = &review.data.unsupported[i];
            use u::unsupportedReasons as reason;
            use UnsupportedSkillReasonCode::*;
            let key = match skill.reason_code {
                UnknownSource => reason::unknown_source,
                UnsupportedSourceType => reason::unsupported_source_type,
                MissingSourcePath => reason::missing_source_path,
                UnsupportedSource => reason::unsupported_source,
            };
            let id = skill.skill_id.clone();
            row = row
                .child(
                    div()
                        .debug_selector(move || format!("update-unsupported-{id}"))
                        .child(skill.skill_id.clone()),
                )
                .child(note(t(key), cx));
        }
        row
    }
}
