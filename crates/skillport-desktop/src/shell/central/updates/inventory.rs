use super::*;
use crate::views::central::updates::{chips_for_row, format_last_refreshed};
use skillport_core::services::central_updates::inventory::{
    FailedRepository, SkillRefreshScopeKind as Kind,
};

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
    fn is_regular_inventory(&self, review: &Review) -> bool {
        self.opener.agents.is_empty() && !review.repository
    }
    fn tools(&self, review: &Review, cx: &Context<Self>) -> Div {
        if let Some(agent) = self.opener.agents.first() {
            return stack()
                .debug_selector(|| "update-toolbar".into())
                .gap(spacing::XS)
                .child(line().child(t(u::scopePlatform)).child(agent.clone()));
        }
        if review.repository {
            return stack()
                .debug_selector(|| "update-toolbar".into())
                .gap(spacing::XS)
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
        let locked = self.is_locked();
        let entity = cx.weak_entity();
        let scope = ui::Select::new("update-scope", t(u::scopeLabel))
            .options(options.iter().map(|(_, key)| t(*key)))
            .selected(options.iter().position(|(k, _)| *k == self.scope.kind))
            .disabled(locked)
            .on_change(move |index, w, cx| {
                entity
                    .update(cx, |m, cx| {
                        if m.is_locked() {
                            return;
                        }
                        m.scope = m.opener.request(
                            options[index].0,
                            m.scope.mode.unwrap_or(SkillRefreshMode::Regular),
                        );
                        m.review = None;
                        m.run(Command::Load, w, cx);
                    })
                    .ok();
            });
        let entity = cx.weak_entity();
        let mode = ui::Select::new("update-mode", t(u::modeLabel))
            .options([t(u::modeRegular), t(u::modeSync)])
            .selected(Some(usize::from(
                self.scope.mode == Some(SkillRefreshMode::Sync),
            )))
            .disabled(locked)
            .on_change(move |index, w, cx| {
                entity
                    .update(cx, |m, cx| {
                        if m.is_locked() {
                            return;
                        }
                        m.scope.mode = Some(if index == 0 {
                            SkillRefreshMode::Regular
                        } else {
                            SkillRefreshMode::Sync
                        });
                        m.review = None;
                        m.run(Command::Load, w, cx);
                    })
                    .ok();
            });
        let controls = line()
            .flex_shrink_0()
            .max_w_full()
            .flex_wrap()
            .child(tagged(
                "update-scope",
                scope.min_w(size::UPDATE_TOOLBAR_SELECT_MIN_W),
            ))
            .child(tagged(
                "update-mode",
                mode.min_w(size::UPDATE_TOOLBAR_SELECT_MIN_W),
            ))
            .child(tagged(
                "refresh-inventory",
                Button::new("refresh-inventory", t(u::refreshButton))
                    .disabled(locked)
                    .on_click(cx.listener(|m, _, w, cx| m.run(Command::Refresh, w, cx))),
            ));
        let mut toolbar = line()
            .debug_selector(|| "update-toolbar".into())
            .w_full()
            .flex_wrap()
            .justify_between()
            .gap_x(spacing::MD)
            .gap_y(spacing::XS)
            .child(controls);
        if !review.data.generated_at.is_empty() {
            let formatted = format_last_refreshed(&review.data.generated_at);
            toolbar = toolbar.child(
                note(t_with(u::lastRefreshedAt, &[("time", &formatted)]), cx)
                    .debug_selector(|| "update-last-refreshed".into())
                    .flex_shrink_0()
                    .whitespace_nowrap(),
            );
        }
        toolbar
    }
    fn tab_controls(&self, r: &Review, cx: &Context<Self>) -> Option<Div> {
        match self.tab {
            Tab::Duplicates | Tab::Leftovers => Some(self.cleanup_controls(r, cx)),
            Tab::Missing => {
                let mut tools = line().flex_wrap().child(note(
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
                Some(tools)
            }
            Tab::Failed => r.retry(None).map(|(ids, mode)| {
                line().flex_wrap().child(
                    Button::new("retry-all", count(u::failed::retryAll, ids.len()))
                        .disabled(self.is_locked())
                        .on_click(cx.listener(move |m, _, w, cx| {
                            m.run(Command::Retry(ids.clone(), mode), w, cx)
                        })),
                )
            }),
            Tab::Unsupported => self.is_regular_inventory(r).then(|| {
                line()
                    .flex_wrap()
                    .justify_between()
                    .w_full()
                    .child(note(t(u::unsupportedDescription), cx).min_w_0())
                    .child(tagged(
                        "preview-reset",
                        Button::new("preview-reset", t(u::resetUnknownSource))
                            .disabled(self.is_locked())
                            .on_click(
                                cx.listener(|m, _, w, cx| m.run(Command::PreviewReset, w, cx)),
                            ),
                    ))
            }),
            _ => None,
        }
    }
    pub(super) fn inventory_frame(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> BodyFrame {
        if (self.confirm || !self.opener.agents.is_empty())
            && self.report.is_some()
            && self.review.is_some()
        {
            return BodyFrame {
                top: Vec::new(),
                middle: div().flex_1().min_h_0().into_any_element(),
            };
        }
        let Some(review) = &self.review else {
            return BodyFrame::scrollable(tagged(
                "load",
                Button::new("load", t(keys::common::retry))
                    .disabled(self.is_locked())
                    .on_click(cx.listener(|m, _, w, cx| m.run(Command::Load, w, cx))),
            ));
        };
        let len = review.count(self.tab);
        let Some(d) = self.draft.as_ref() else {
            return BodyFrame::scrollable(stack());
        };
        let mut top: Vec<gpui::AnyElement> = Vec::new();
        if self.confirm {
            if len == 0 {
                return BodyFrame::scrollable(t(c::updateConfirmEmpty));
            }
            top.push(
                div()
                    .child(count(c::updateConfirmDesc, len))
                    .into_any_element(),
            );
        } else {
            if let Pane::Edit(i) = self.pane {
                return BodyFrame::scrollable(self.edit(i, review, d, cx));
            }
            if self.pane != Pane::List {
                return BodyFrame::scrollable(self.approval(review, d, cx));
            }
            top.push(self.tools(review, cx).into_any_element());
            top.push(self.tabs(review, window, cx).into_any_element());
            if let Some(e) = &review.preview_error {
                top.push(
                    div()
                        .text_role(TextRole::Meta)
                        .text_color(theme::tokens(cx).danger)
                        .child(i18n::format_backend_error(e))
                        .into_any_element(),
                );
            }
            let mut rendered_unsupported_desc = false;
            if len > 0 {
                if let Some(controls) = self.tab_controls(review, cx) {
                    rendered_unsupported_desc = self.tab == Tab::Unsupported;
                    top.push(controls.into_any_element());
                }
            }
            if self.tab == Tab::Unsupported && !rendered_unsupported_desc {
                top.push(
                    div()
                        .text_role(TextRole::Meta)
                        .text_color(theme::tokens(cx).muted)
                        .child(t(u::unsupportedDescription))
                        .into_any_element(),
                );
            }
        }

        let middle = if len == 0 {
            div()
                .debug_selector(|| "update-inventory-list".into())
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .w_full()
                .px(spacing::XL)
                .py(spacing::SM)
                .overflow_hidden()
                .child(note(
                    t(if self.tab == Tab::Orphans {
                        u::orphansComingSoon
                    } else {
                        u::tabEmpty
                    }),
                    cx,
                ))
                .into_any_element()
        } else {
            let sizes = self.rows.sizes(len);
            let list = ui::virtual_list(
                cx.entity(),
                ("inventory", self.tab as usize),
                sizes,
                |m, range, _, cx| range.map(|i| m.row(i, cx)).collect(),
            )
            .track_scroll(&self.scroll)
            .size_full();
            div()
                .debug_selector(|| "update-inventory-list".into())
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .w_full()
                .px(spacing::XL)
                .overflow_hidden()
                .child(list)
                .into_any_element()
        };

        BodyFrame { top, middle }
    }
    pub(super) fn apply(&mut self, cleanup_only: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.is_locked() {
            return;
        }
        if let (Some(review), Some(d)) = (&self.review, &self.draft) {
            match d.decisions(review, cleanup_only) {
                Ok(decisions) => self.run(
                    if review.repository {
                        Command::Sync(Box::new(decisions))
                    } else {
                        Command::Apply(Box::new(decisions))
                    },
                    w,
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
            .debug_selector(move || format!("update-row-{i}"))
            .h(size::UPDATE_INVENTORY_ROW_H)
            .justify_center()
            .gap(spacing::XS)
            .overflow_hidden()
            .border_b_1()
            .border_color(theme::tokens(cx).divider);
        let (Some(review), Some(d)) = (&self.review, &self.draft) else {
            return row;
        };
        let repo_lookup = |id: &str| {
            self.library
                .repositories
                .iter()
                .find(|item| item.repository.id == id)
                .map(|r| r.repository.name.as_str())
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
            let chips = chips_for_row(review, self.tab, i, repo_lookup);
            row = row
                .child(
                    line()
                        .justify_between()
                        .debug_selector(move || selector.clone())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(item.skill_name.clone()),
                        )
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
                .child(chips::meta_chip_strip(i, &chips, cx));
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
            let second_line = if available {
                let chips = chips_for_row(review, Tab::Missing, i, repo_lookup);
                chips::meta_chip_strip(i, &chips, cx)
            } else {
                note(t(c::repositorySyncDeletePreviewUnavailable), cx)
                    .truncate()
                    .debug_selector(move || format!("update-row-{i}-preview-unavailable"))
            };
            row = row
                .child(
                    line()
                        .justify_between()
                        .debug_selector(move || selector.clone())
                        .child(div().flex_1().min_w_0().truncate().child(id.clone()))
                        .child(
                            div()
                                .debug_selector(move || format!("update-missing-detail-{i}"))
                                .child(
                                    Button::new(
                                        ("missing-detail", i),
                                        t(c::remoteMissingCopyInstalls),
                                    )
                                    .ghost()
                                    .disabled(!available)
                                    .on_click(cx.listener(move |m, _, w, cx| m.edit_row(i, w, cx))),
                                ),
                        )
                        .child(
                            div()
                                .debug_selector(move || format!("update-missing-toggle-{i}"))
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
                        ),
                )
                .child(second_line);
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
                            .disabled(self.is_locked())
                            .on_click(cx.listener(
                                move |m, _, w, cx| m.run(Command::Retry(ids.clone(), mode), w, cx),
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
            let mut header = line().justify_between().child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .debug_selector(move || selector.clone())
                    .child(check),
            );
            if !self.confirm {
                let source_label = t(u::sourceDetails);
                let text_tag = format!("update-source-{i}-text:{source_label}");
                header = header.child(
                    div()
                        .debug_selector(move || format!("update-source-{i}"))
                        .child(
                            div().debug_selector(move || text_tag.clone()).child(
                                Button::new(("update-source", i), source_label)
                                    .ghost()
                                    .trailing_icon(IconName::ChevronRight)
                                    .on_click(cx.listener(move |m, _, w, cx| m.edit_row(i, w, cx))),
                            ),
                        ),
                );
            }
            let chips = chips_for_row(review, Tab::Updates, i, repo_lookup);
            row = row
                .child(header)
                .child(chips::meta_chip_strip(i, &chips, cx));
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
