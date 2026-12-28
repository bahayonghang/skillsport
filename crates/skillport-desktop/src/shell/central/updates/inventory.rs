use super::*;
use crate::views::central::updates::{chips_for_row, format_last_refreshed, match_failures};
use skillport_core::services::central_updates::inventory::{
    FailedRepository, SkillRefreshScopeKind as Kind, WriteReference,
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

/// 失败原因与下一步都要完整换行。按清单和排版缓存，滚动时不重新测量。
pub(super) struct FailureRows {
    measure: list::Measure,
    sizes: list::Sizes,
    min_height: Pixels,
}

impl FailureRows {
    fn layout<'a>(
        cached: &'a mut Option<Self>,
        failures: &[FailedRepository],
        window: &mut Window,
        cx: &mut Context<Center>,
    ) -> &'a Self {
        let layout = list::Measure::new(window);
        if cached
            .as_ref()
            .is_some_and(|rows| !rows.measure.same_as(&layout))
        {
            *cached = None;
        }
        cached.get_or_insert_with(|| {
            let mut measured = HashMap::new();
            let mut min_height = size::UPDATE_LIST_MIN_H;
            let mut measure = |message: &SharedString| {
                let height = layout.height(note(message.clone(), cx), window, cx);
                size::UPDATE_INVENTORY_ROW_H
                    .max(size::CONTROL_H + spacing::XS + height + spacing::SM)
            };
            let sizes = failures
                .iter()
                .map(|failure| {
                    let height = *measured
                        .entry(failure_message(failure))
                        .or_insert_with_key(&mut measure);
                    min_height = min_height.max(height + spacing::SM + size::HAIRLINE * 2.);
                    gpui::size(Pixels::ZERO, height)
                })
                .collect();
            Self {
                measure: layout,
                sizes: Rc::new(sizes),
                min_height,
            }
        })
    }
}

pub(super) struct InlineRows {
    review: std::sync::Weak<Review>,
    library: std::sync::Weak<Library>,
    request: u128,
    epoch: u64,
    matches: HashMap<usize, usize>,
    layout: FailureRows,
}

impl InlineRows {
    fn matches_report(&self, report: &Report, target: &str) -> bool {
        let first = report.failures.iter().find_map(|f| f.reference.as_ref());
        first.is_some_and(|r| r.request().as_u128() == self.request)
            && self.matches.values().all(|&index| {
                report
                    .failures
                    .get(index)
                    .and_then(|f| f.reference.as_ref())
                    .is_some_and(|r| r.is_current(target, self.epoch))
            })
    }
}

impl Center {
    fn inline_rows(
        &self,
        review: &Arc<Review>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<InlineRows> {
        let report = self.report.as_ref()?;
        let reference = report.failures.iter().find_map(|f| f.reference.as_ref())?;
        let model = self.central.read(cx);
        let epoch = model.target_epoch();
        let library = model.library()?.clone();
        if library.target != self.library.target {
            return None;
        }
        let matches = match_failures(
            report,
            &review.data.updatable,
            &library,
            epoch,
            self.retry.earlier,
        );
        let measure = list::Measure::new(window);
        let mut min_height = size::UPDATE_LIST_MIN_H;
        let mut sizes =
            vec![gpui::size(Pixels::ZERO, self.rows.height()); review.data.updatable.len()];
        for (&row, &index) in &matches {
            let failure = &report.failures[index];
            let body = self.failure_panel(row, index, failure.reference.as_ref()?, cx);
            let height = self.rows.height() + measure.height(body, window, cx) + spacing::SM;
            sizes[row].height = height;
            min_height = min_height.max(height + spacing::SM + size::HAIRLINE * 2.);
        }
        Some(InlineRows {
            review: Arc::downgrade(review),
            library: Arc::downgrade(&library),
            request: reference.request().as_u128(),
            epoch,
            matches,
            layout: FailureRows {
                measure,
                sizes: Rc::new(sizes),
                min_height,
            },
        })
    }

    fn failure_panel(
        &self,
        row: usize,
        index: usize,
        reference: &WriteReference,
        cx: &Context<Self>,
    ) -> Div {
        let message = crate::views::central::updates::failure_message(
            &self.report.as_ref().unwrap().failures[index],
        );
        let reason = div()
            .id(SharedString::from(format!("write-failure-{row}")))
            .debug_selector(move || format!("write-failure-{row}"))
            .role(Role::Label)
            .aria_value(message.clone())
            .text_role(TextRole::Body)
            .text_color(theme::tokens(cx).danger)
            .flex_1()
            .min_w_0()
            .child(message);
        let actions = self.failure_actions(index, reference, cx);
        if self.can_inspect_holders(reference) {
            stack()
                .gap(spacing::XS)
                .child(reason.flex_none().w_full())
                .child(actions)
                .children(self.holder_details(index, reference, cx))
        } else {
            line().w_full().flex_shrink_0().child(reason).child(actions)
        }
    }

    /// 传递报告中的不可变引用；结果下标只用于定位，不是操作凭据。
    fn failure_actions(&self, index: usize, reference: &WriteReference, cx: &Context<Self>) -> Div {
        let request = reference.request();
        let item = reference.index();
        line()
            .flex_wrap()
            .flex_shrink_0()
            .children(self.retry_action(index, reference, cx))
            .child(
                div()
                    .debug_selector(move || format!("view-write-result-{index}"))
                    .child(
                        Button::new(("view-write-result", index), t(u::progress::viewResults))
                            .ghost()
                            .on_click(cx.listener(move |m, _, w, cx| {
                                let original = m
                                    .report
                                    .as_ref()
                                    .and_then(|r| r.failures.get(index))
                                    .and_then(|f| f.reference.as_ref());
                                if original
                                    .is_some_and(|r| r.request() == request && r.index() == item)
                                {
                                    m.open_result(index, w, cx);
                                }
                            })),
                    ),
            )
            .when(self.can_inspect_holders(reference), |actions| {
                actions.child(self.holder_button(index, reference, cx))
            })
    }

    fn is_regular_inventory(&self, review: &Review) -> bool {
        footer::can_clear_inventory(&self.opener, &self.scope, review)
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
                let mut tools = line().flex_wrap().w_full().child(
                    note(count(c::remoteMissingDesc, r.data.remote_missing.len()), cx)
                        .flex_1()
                        .min_w(size::UPDATE_TOOLBAR_SELECT_MIN_W),
                );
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
                            .disabled(self.is_locked() || (delete && r.previews.is_empty()))
                            .on_click(cx.listener(move |m, _, _, cx| {
                                if m.is_locked() {
                                    return;
                                }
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
        let review = self
            .review
            .as_ref()
            .expect("inventory phase requires a review");
        let d = self
            .draft
            .as_ref()
            .expect("inventory phase requires a draft");
        let len = review.count(self.tab);
        if self.expanded && self.report.is_some() && self.pane == Pane::List {
            return BodyFrame {
                top: Vec::new(),
                middle: div().into_any_element(),
            };
        }
        let mut top: Vec<gpui::AnyElement> = Vec::new();
        if matches!(self.phase, Phase::Confirm(_)) {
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
            self.empty_bucket(review, cx).into_any_element()
        } else {
            let (sizes, min_height) = if self.tab == Tab::Failed {
                let rows = FailureRows::layout(
                    &mut self.failure_rows,
                    &review.data.failed_repositories,
                    window,
                    cx,
                );
                (rows.sizes.clone(), rows.min_height)
            } else if self.tab == Tab::Updates && self.report.is_some() {
                let cached =
                    self.inline_rows.as_ref().is_some_and(|rows| {
                        rows.review.as_ptr() == Arc::as_ptr(review)
                            && rows.epoch == self.central.read(cx).target_epoch()
                            && rows.layout.measure.same_as(&list::Measure::new(window))
                            && self.central.read(cx).library().is_some_and(|library| {
                                rows.library.as_ptr() == Arc::as_ptr(library)
                            })
                            && self.report.as_ref().is_some_and(|report| {
                                rows.matches_report(report, &self.library.target)
                            })
                    });
                if !cached {
                    self.inline_rows = self.inline_rows(review, window, cx);
                }
                if let Some(rows) = &self.inline_rows {
                    (rows.layout.sizes.clone(), rows.layout.min_height)
                } else {
                    (self.rows.sizes(len), size::UPDATE_LIST_MIN_H)
                }
            } else {
                (self.rows.sizes(len), size::UPDATE_LIST_MIN_H)
            };
            let list = ui::virtual_list(
                cx.entity(),
                ("inventory", self.tab as usize),
                sizes.clone(),
                move |m, range, _, cx| range.map(|i| m.row(i, sizes[i].height, cx)).collect(),
            )
            .track_scroll(&self.scroll)
            .size_full();
            list::list_region("update-inventory-list", list, cx)
                .min_h(min_height)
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
    fn row(&self, i: usize, height: Pixels, cx: &Context<Self>) -> Div {
        let mut row = stack()
            .debug_selector(move || format!("update-row-{i}"))
            .h(height)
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
                .map(|item| &item.repository)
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
                                        .disabled(self.is_locked())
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
                                    .disabled(self.is_locked() || !available)
                                    .on_click(cx.listener(move |m, _, w, cx| m.edit_row(i, w, cx))),
                                ),
                        )
                        .child(
                            div()
                                .debug_selector(move || format!("update-missing-toggle-{i}"))
                                .child(
                                    Button::new(("missing", i), label)
                                        .disabled(self.is_locked() || !available)
                                        .on_click(cx.listener(move |m, _, _, cx| {
                                            if m.is_locked() {
                                                return;
                                            }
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
                        .disabled(self.is_locked())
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
            row = row.child(actions).child(
                note(failure_message(failure), cx)
                    .debug_selector(move || format!("check-error-{i}"))
                    .w_full()
                    .flex_shrink_0(),
            );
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
                .disabled(self.is_locked())
                .label(id.clone())
                .on_change(move |on, _, cx| {
                    view.update(cx, |m, cx| {
                        if m.is_locked() {
                            return;
                        }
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
                    .truncate()
                    .debug_selector(move || selector.clone())
                    .child(check),
            );
            if !matches!(self.phase, Phase::Confirm(_)) {
                let source_label = t(u::sourceDetails);
                let text_tag = format!("update-source-{i}-text:{source_label}");
                header = header.child(
                    div()
                        .debug_selector(move || format!("update-source-{i}"))
                        .child(
                            div().debug_selector(move || text_tag.clone()).child(
                                Button::new(("update-source", i), source_label)
                                    .disabled(self.is_locked())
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
            if let (Some(rows), Some(report)) = (&self.inline_rows, &self.report) {
                if let Some(&index) = rows.matches.get(&i) {
                    if let Some(reference) = report.failures[index].reference.as_ref() {
                        row = row.child(self.failure_panel(i, index, reference, cx));
                    }
                }
            }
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
