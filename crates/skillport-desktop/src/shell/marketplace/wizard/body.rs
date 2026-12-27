use super::*;
use crate::models::marketplace::Wizard as State;
use gpui::StatefulInteractiveElement as _;

fn expiry(value: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|v| {
            v.with_timezone(&chrono::Local)
                .format(match i18n::language() {
                    i18n::Language::Zh => "%Y年%m月%d日 %H:%M",
                    i18n::Language::En => "%b %d, %Y %H:%M",
                })
                .to_string()
        })
        .unwrap_or_default()
}

impl Wizard {
    fn tree(&mut self, p: &Preview, i: usize, cx: &Context<Self>) -> Div {
        let Some(tree) = p.review.choices.get(i).and_then(|c| c.manifest.as_ref()) else {
            return div();
        };
        let count = t_with(
            k::githubImportFileCountMany,
            &[("count", &tree.count.to_string())],
        );
        let mut body = column()
            .flex_1()
            .child(note(format!("{count} · {} B", tree.bytes), cx));
        let sizes = self.file_rows.sizes(tree.visible().len());
        body = body.child(
            div().flex_1().min_h_0().child(
                ui::virtual_list(
                    cx.entity(),
                    ("preview-files", i),
                    sizes,
                    move |p, range, _, cx| {
                        let state = &p.shared.model.read(cx).wizard;
                        let Some(tree) = state
                            .preview
                            .as_ref()
                            .and_then(|p| p.review.choices.get(i)?.manifest.as_ref())
                        else {
                            return vec![];
                        };
                        let files = tree.visible();
                        range
                            .filter_map(|j| {
                                let item = *files.get(j)?;
                                let path = item.path.clone();
                                let tip = SharedString::from(path.clone());
                                let name = path.rsplit('/').next().unwrap_or_default().to_owned();
                                let line = row()
                                    .h(size::LIST_ROW)
                                    .overflow_hidden()
                                    .pl(spacing::MD * item.depth.min(8) as f32);
                                let label = format!("{name} · {} B", item.bytes);
                                if item.folder {
                                    let expanded = tree.expanded(&path);
                                    let label = format!(
                                        "{label} · {}",
                                        t_with(
                                            k::githubImportDirectoryFileCountMany,
                                            &[("count", &item.count.to_string())]
                                        )
                                    );
                                    let button = Button::new(("folder", j), label)
                                        .icon(if expanded {
                                            ui::IconName::ChevronDown
                                        } else {
                                            ui::IconName::ChevronRight
                                        })
                                        .full_width()
                                        .ghost()
                                        .expanded(expanded)
                                        .on_click(cx.listener(move |p, _, _, cx| {
                                            p.shared.model.update(cx, |m, cx| {
                                                if let Some(tree) =
                                                    m.wizard.preview.as_mut().and_then(|p| {
                                                        p.review
                                                            .choices
                                                            .get_mut(i)?
                                                            .manifest
                                                            .as_mut()
                                                    })
                                                {
                                                    tree.toggle(&path);
                                                    cx.notify();
                                                }
                                            });
                                        }));
                                    Some(
                                        line.debug_selector(move || format!("github-dir-{j}"))
                                            .child(
                                                ui::with_tooltip(("folder-path", j), tip, button)
                                                    .flex_1()
                                                    .min_w_0(),
                                            ),
                                    )
                                } else {
                                    Some(
                                        line.debug_selector(move || format!("github-file-{j}"))
                                            .child(
                                                ui::with_tooltip(("file-path", j), tip, label)
                                                    .truncate(),
                                            ),
                                    )
                                }
                            })
                            .collect()
                    },
                )
                .size_full(),
            ),
        );
        body
    }
    fn workspace(&mut self, p: &Preview, state: &State, cx: &Context<Self>) -> Div {
        let data = p.data();
        let review = &p.review;
        let mut header = row()
            .flex_wrap()
            .child(note(
                t_with(
                    k::githubImportSnapshotCommit,
                    &[("sha", data.commit_label())],
                ),
                cx,
            ))
            .child(note(
                t_with(
                    k::githubImportSnapshotExpires,
                    &[("time", &expiry(&data.expires_at))],
                ),
                cx,
            ))
            .child(tagged(
                "github-repreview",
                Button::new("re-preview", t(k::githubImportRepreview))
                    .ghost()
                    .disabled(state.pending)
                    .on_click(cx.listener(|p, _, _, cx| p.preview(cx))),
            ));
        if self.shared.target.read(cx).state().active().kind == TargetKind::Ssh {
            header = header.child(note(t(k::githubImportRemoteWorkspaceHint), cx));
        }
        let list = div().min_h_0().flex_1().child(
            ui::virtual_list(
                cx.entity(),
                "github-skills",
                self.rows.sizes(data.skills.len()),
                |p, range, _, cx| range.map(|i| p.skill(i, cx)).collect(),
            )
            .size_full(),
        );
        let mut body = column().flex_1().child(header);
        let count = review.selected().count().to_string();
        if state.confirming {
            let missing = self.missing(cx);
            body = body
                .child(t_with(k::confirmImportDesc, &[("count", &count)]))
                .child(list);
            if let Some(value) = state.progress {
                body = body
                    .child(ui::ProgressBar::new(
                        "import-progress",
                        value as f32 / 100.,
                        t(k::githubImportProgressTitle),
                    ))
                    .child(t_with(
                        k::githubImportProgressPercent,
                        &[("percent", &value.to_string())],
                    ));
            }
            return body.child(
                row()
                    .child(
                        Button::new("back", t(k::githubImportBackToPreview))
                            .disabled(state.pending)
                            .on_click(cx.listener(|p, _, _, cx| {
                                p.shared.model.update(cx, |m, cx| {
                                    m.wizard.confirming = false;
                                    cx.notify()
                                })
                            })),
                    )
                    .child(tagged(
                        "github-confirm",
                        Button::new("confirm-import", t(keys::common::import))
                            .primary()
                            .disabled(state.pending || !review.can_confirm(missing))
                            .on_click(cx.listener(|p, _, _, cx| {
                                let missing = p.missing(cx);
                                p.shared.model.update(cx, |m, cx| m.confirm(missing, cx));
                            })),
                    )),
            );
        }
        let edit = tagged(
            "github-edit",
            Button::new("edit-source", t(k::catalog::reset))
                .ghost()
                .on_click(cx.listener(|p, _, _, cx| {
                    p.shared.model.update(cx, |m, cx| m.reset(cx));
                    p.shared.intents.update(cx, |i, cx| i.set_busy(false, cx));
                })),
        );
        let left = column()
            .w(size::DETAIL_ASIDE)
            .h_full()
            .child(
                row()
                    .child(t_with(k::githubImportToolbarSelected, &[("count", &count)]))
                    .child(
                        Button::new(
                            "select-all",
                            t(if review.all() {
                                k::githubImportDeselectAllSkills
                            } else {
                                k::githubImportSelectAllSkills
                            }),
                        )
                        .ghost()
                        .on_click(cx.listener(|p, _, _, cx| {
                            p.shared.model.update(cx, |m, cx| {
                                if let Some(p) = &mut m.wizard.preview {
                                    p.review.toggle_all();
                                    cx.notify();
                                }
                            })
                        })),
                    ),
            )
            .child(list);
        let mut detail = column().h_full().flex_1().child(self.options(p, cx));
        let mut tabs = row();
        for (id, key, files) in [
            (
                "github-overview",
                k::githubImportDetailTabs::overview,
                false,
            ),
            ("github-files", k::githubImportDetailTabs::files, true),
        ] {
            let b = Button::new(id, t(key)).on_click(cx.listener(move |p, _, _, cx| {
                p.files = files;
                cx.notify();
            }));
            tabs = tabs.child(tagged(
                id,
                if self.files == files {
                    b.primary()
                } else {
                    b.ghost()
                },
            ));
        }
        detail = detail.child(tabs);
        if let Some(skill) = data
            .skills
            .get(state.selected)
            .filter(|_| matches!(state.markdown, Some(Ok(_))))
        {
            detail = detail.child(self.shared.explain(
                format!("{}/{}:{}", data.repo.owner, data.repo.repo, skill.skill_id),
                cx,
            ));
        }
        detail = detail.child(if self.files {
            self.tree(p, state.selected, cx).into_any_element()
        } else {
            match &state.markdown {
                Some(Ok(doc)) => div()
                    .id("preview-document")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(ui::explanation_markdown(&doc.markdown, false))
                    .into_any_element(),
                Some(Err(e)) => {
                    self.error(e, cx)
                        .child(Button::new("retry-doc", t(keys::common::retry)).on_click(
                            cx.listener(|p, _, _, cx| {
                                p.shared
                                    .model
                                    .update(cx, |m, cx| m.select(m.wizard.selected, cx))
                            }),
                        ))
                        .into_any_element()
                }
                None => note(t(k::githubImportMarkdownLoading), cx).into_any_element(),
            }
        });
        body.child(row().flex_1().min_h_0().child(left).child(detail))
            .child(
                row().child(edit).child(tagged(
                    "github-review",
                    Button::new("review", t(k::reviewImportSelection))
                        .primary()
                        .disabled(!review.can_review())
                        .on_click(cx.listener(|p, _, _, cx| {
                            p.shared.model.update(cx, |m, cx| {
                                if m.wizard
                                    .preview
                                    .as_ref()
                                    .is_some_and(|p| p.review.can_review())
                                {
                                    m.wizard.confirming = true;
                                    cx.notify();
                                }
                            })
                        })),
                )),
            )
    }
    fn result(
        &mut self,
        r: &skillport_core::operations::github_import::GitHubRepoImportResult,
        cx: &Context<Self>,
    ) -> Div {
        let rows = r.imported_skills.len() + r.skipped().len();
        column()
            .debug_selector(|| "github-result".into())
            .flex_1()
            .child(t_with(
                k::githubImportSuccessDesc,
                &[("count", &r.imported_skills.len().to_string())],
            ))
            .child(note(
                t_with(
                    k::githubImportSkipped,
                    &[("count", &r.skipped().len().to_string())],
                ),
                cx,
            ))
            .child(
                div().flex_1().min_h_0().child(
                    ui::virtual_list(
                        cx.entity(),
                        "github-result-rows",
                        self.rows.sizes(rows),
                        |p, range, _, cx| {
                            let Some(r) = &p.shared.model.read(cx).wizard.result else {
                                return vec![];
                            };
                            range
                                .map(|i| {
                                    if let Some(item) = r.imported_skills.get(i) {
                                        row().h(size::LIST_ROW).child(
                                            div().truncate().child(item.imported_skill_id.clone()),
                                        )
                                    } else {
                                        row()
                                            .h(size::LIST_ROW)
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .child(t(k::duplicateResolution::skip)),
                                            )
                                            .child(div().truncate().child(
                                                r.skipped()[i - r.imported_skills.len()].clone(),
                                            ))
                                    }
                                })
                                .collect()
                        },
                    )
                    .size_full(),
                ),
            )
            .child(
                row()
                    .child(
                        self.shared.setup(
                            r.imported_skills
                                .iter()
                                .map(|s| s.imported_skill_id.clone())
                                .collect(),
                            cx,
                        ),
                    )
                    .child(
                        Button::new("central", t(k::githubImportResultActionCentral)).on_click(
                            cx.listener(|p, _, w, cx| {
                                ui::close_dialog(KEY, w, cx);
                                let _ = p
                                    .shared
                                    .shell
                                    .update(cx, |m, cx| m.navigate(Route::Central, cx));
                            }),
                        ),
                    )
                    .child(
                        Button::new("restart", t(k::githubImportResultActionRestart)).on_click(
                            cx.listener(|p, _, w, cx| {
                                p.shared.model.update(cx, |m, cx| m.reset(cx));
                                p.shared.intents.update(cx, |m, cx| m.set_busy(false, cx));
                                p.variant = 0;
                                for f in [&p.url, &p.custom] {
                                    f.update(cx, |i, cx| i.set_value(String::new(), w, cx));
                                }
                                p.edit(cx);
                            }),
                        ),
                    ),
            )
    }
}

impl Render for Wizard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.shared.model.clone();
        let state = &model.read(cx).wizard;
        let step = if state.result.is_some() {
            k::githubImportStep::result
        } else if state.confirming {
            k::githubImportStep::confirm
        } else if state.preview.is_some() {
            k::githubImportStep::preview
        } else {
            k::githubImportStep::input
        };
        let mut body = column()
            .track_focus(&self.focus)
            .debug_selector(|| "import-notice".into())
            .child(div().semibold().child(t(step)));
        let pending = self.shared.intents.read(cx).session().pending().len();
        if pending > 0 {
            body = body.child(note(
                t_with(
                    keys::importIntent::pendingTitle,
                    &[("count", &pending.to_string())],
                ),
                cx,
            ));
        }
        if let Some(e) = &state.error {
            body = body.child(self.error(e, cx));
        }
        if state.result.is_none()
            && (self.missing(cx)
                || state
                    .error
                    .as_ref()
                    .is_some_and(|e| Recovery::from_code(&e.code) == Recovery::Password))
        {
            body = body.child(
                row()
                    .child(
                        div().flex_1().child(
                            TextInput::new("ssh-password", &self.password)
                                .label(t(k::githubImportSshPasswordTitle)),
                        ),
                    )
                    .child(
                        Button::new("save-password", t(k::githubImportSshPasswordSave))
                            .disabled(state.pending)
                            .on_click(cx.listener(|p, _, w, cx| {
                                let value = p.password.read(cx).value().to_string();
                                p.password
                                    .update(cx, |f, cx| f.set_value(String::new(), w, cx));
                                p.shared.model.update(cx, |m, cx| m.password(value, cx));
                            })),
                    ),
            );
        }
        let workspace = if let Some(result) = &state.result {
            self.result(result, cx)
        } else if let Some(p) = &state.preview {
            self.workspace(p, state, cx)
        } else {
            return body
                .flex_shrink_0()
                .child(self.input(cx))
                .into_any_element();
        };
        body.id("github-workspace")
            .size_full()
            .p(spacing::LG)
            .overflow_y_scroll()
            .child(workspace.min_h(size::IMPORT_WORKSPACE_MIN_H))
            .into_any_element()
    }
}
