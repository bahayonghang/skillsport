use super::*;
use crate::{
    models::central::{
        progress::{Family, Status},
        transfer::{Job, Preview, Receipt},
    },
    views::central::portability::*,
};
use c::bundle::{self as b, export as e, import as i, result as r};
use skillport_core::services::portable_bundle::{
    PortableBundleExportResult, PortableBundleExportSummary, PortableBundleImportResult,
};

pub(in crate::shell::central) enum Bundle {
    Export(Option<PortableBundleExportSummary>),
    Saved(PortableBundleExportResult),
    Pick,
    Review {
        preview: Box<Preview>,
        plan: Plan,
        filter: usize,
        rename: Option<(usize, Entity<InputState>)>,
        result: Option<Box<PortableBundleImportResult>>,
    },
}
impl CentralPage {
    pub(in crate::shell::central) fn portability(&self, w: &mut Window, cx: &mut Context<Self>) {
        self.transfer(
            Flow::Bundle(Box::new(Bundle::Export(None))),
            c::portabilityTitle,
            w,
            cx,
        )
    }
}
impl Panel {
    fn state(&mut self) -> &mut Bundle {
        let Flow::Bundle(b) = &mut self.flow else {
            unreachable!()
        };
        b
    }
    pub(super) fn summary(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.locked.get() || !self.current(cx) {
            return;
        }
        *self.state() = Bundle::Export(None);
        let work = self.central.update(cx, |m, cx| m.summary(&self.visit, cx));
        self.wait(work, w, cx, |p, data, _, _| {
            *p.state() = Bundle::Export(Some(data))
        });
    }
    fn save(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.locked.get() || !self.current(cx) {
            return;
        }
        let file = file_name(
            &self.target.read(cx).state().active().label,
            &chrono::Local::now().date_naive().to_string(),
        );
        let pick = cx.prompt_for_new_path(std::path::Path::new("."), Some(&file));
        self.locked.set(true);
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let result = pick.await;
            this.update_in(cx, |p, w, cx| {
                p.locked.set(false);
                cx.notify();
                if !p.current(cx) {
                    return;
                }
                match result {
                    Ok(Ok(None)) => (),
                    Ok(Ok(Some(path))) if path.to_str().is_some() => {
                        p.job(Job::Save(path.to_string_lossy().into_owned()), w, cx)
                    }
                    _ => p.error = Some(t(keys::shell::operationFailed)),
                }
            })
            .ok();
        })
        .detach();
    }
    pub(super) fn job(&mut self, job: Job, w: &mut Window, cx: &mut Context<Self>) {
        if self.locked.get() || !self.current(cx) {
            return;
        }
        let work = self
            .central
            .update(cx, |m, cx| m.bundle(&self.visit, job, cx));
        self.wait(work, w, cx, |p, r, _, cx| match r {
            Receipt::Saved(s) => *p.state() = Bundle::Saved(s),
            Receipt::Review(preview) => {
                let ids = p
                    .central
                    .read(cx)
                    .library()
                    .into_iter()
                    .flat_map(|l| l.rows.iter().map(|r| r.skill.id.as_str()));
                let plan = Plan::new(&preview.0.skills, ids);
                *p.state() = Bundle::Review {
                    preview,
                    plan,
                    filter: 0,
                    rename: None,
                    result: None,
                };
            }
            Receipt::Imported(r) => {
                if !r.imported.is_empty() || !r.overwritten.is_empty() || !r.renamed.is_empty() {
                    p.platforms.update(cx, |m, cx| m.reload(cx));
                }
                if let Bundle::Review { result, .. } = p.state() {
                    *result = Some(Box::new(r));
                }
            }
        });
    }
    fn apply(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Bundle::Review {
            preview,
            plan,
            result,
            ..
        } = self.state()
        else {
            return;
        };
        let only = result.as_ref().map(|r| plan.retry(&r.failed, &r.skipped));
        let Some(decisions) = plan.decisions(only.as_ref()) else {
            return;
        };
        let token = preview.0.preview_token.clone();
        self.job(Job::Apply(token, decisions), w, cx);
    }
    pub(super) fn bundle(&self, bundle: &Bundle, cx: &Context<Self>) -> Div {
        let busy = self.locked.get();
        let active = self.target.read(cx).state().active();
        let label = match active.kind {
            TargetKind::Local => t(keys::targets::local),
            kind => t_with(
                c::portabilityTargetBadge,
                &[
                    ("label", &active.label),
                    (
                        "kind",
                        &t(if kind == TargetKind::Ssh {
                            b::targetKind::ssh
                        } else {
                            b::targetKind::wsl
                        }),
                    ),
                ],
            ),
        };
        let export = matches!(bundle, Bundle::Export(_) | Bundle::Saved(_));
        let mut body = stack().child(
            line()
                .flex_wrap()
                .child(
                    Button::new("export-tab", t(c::portabilityExportTab))
                        .disabled(busy)
                        .on_click(cx.listener(|p, _, w, cx| p.summary(w, cx))),
                )
                .child(tagged(
                    "bundle-import",
                    Button::new("import-tab", t(c::portabilityImportTab))
                        .disabled(busy)
                        .on_click(cx.listener(|p, _, _, cx| {
                            *p.state() = Bundle::Pick;
                            p.error = None;
                            cx.notify();
                        })),
                ))
                .child(note(
                    format!(
                        "{}  {label}",
                        t(if export {
                            c::portabilityExportTarget
                        } else {
                            c::portabilityImportTarget
                        })
                    ),
                    cx,
                )),
        );
        let job = self.central.read(cx).tasks().job(Family::Bundle);
        if busy && job.status.active() {
            return body.child(
                line()
                    .child(t_with(
                        c::portabilityProgressCompleted,
                        &[
                            ("completed", &job.completed.to_string()),
                            ("total", &job.total.to_string()),
                        ],
                    ))
                    .child(
                        Button::new(
                            "cancel-bundle",
                            t(if job.status == Status::Running {
                                c::portabilityCancel
                            } else {
                                c::portabilityCancelling
                            }),
                        )
                        .disabled(job.status != Status::Running)
                        .on_click(cx.listener(|p, _, _, cx| {
                            p.central
                                .update(cx, |m, cx| m.cancel_job(Family::Bundle, cx))
                        })),
                    ),
            );
        }
        let pick = |key| {
            tagged(
                "bundle-pick",
                Button::new("import-file", t(key))
                    .disabled(busy)
                    .on_click(cx.listener(|p, _, w, cx| p.pick(w, cx))),
            )
        };
        match bundle {
            Bundle::Export(None) => body.child(t(b::desc)),
            Bundle::Export(Some(s)) => body
                .child(t(b::desc))
                .child(format!(
                    "{}  {}   ·   {}   ·   {}  {}",
                    t(e::skills),
                    s.skills,
                    count(e::githubHint, s.skills_with_github_source),
                    t(e::registries),
                    s.registries
                ))
                .child(t_with(
                    e::organizationHint,
                    &[
                        ("tags", &s.tags.to_string()),
                        ("groups", &s.tag_groups.to_string()),
                        ("views", &s.saved_views.to_string()),
                    ],
                ))
                .child(note(t(c::v2::exportPrivacy), cx))
                .child(tagged(
                    "bundle-save",
                    Button::new("save-bundle", t(e::action))
                        .primary()
                        .disabled(busy)
                        .on_click(cx.listener(|p, _, w, cx| p.save(w, cx))),
                )),
            Bundle::Saved(s) => body
                .child(tagged(
                    "bundle-saved",
                    div().child(t_with(
                        e::done,
                        &[
                            ("count", &s.skills_exported.to_string()),
                            ("size", &bytes(s.bundle_bytes)),
                        ],
                    )),
                ))
                .children(
                    (!s.skipped_skills.is_empty())
                        .then(|| count(e::skipped, s.skipped_skills.len())),
                )
                .children(s.skipped_skills.iter().map(|item| {
                    note(
                        format!(
                            "{}  {}",
                            item.id,
                            t(match item.reason.as_str() {
                                "invalid_id" => b::skipReason::invalid_id,
                                "manifest_missing" => b::skipReason::manifest_missing,
                                "budget_exceeded" => b::skipReason::budget_exceeded,
                                _ => b::skipReason::read_failed,
                            })
                        ),
                        cx,
                    )
                })),
            Bundle::Pick => body.child(t(b::desc)).child(pick(i::browse)),
            Bundle::Review {
                result: Some(s),
                plan,
                ..
            } => {
                let n = plan.retry(&s.failed, &s.skipped).len();
                body = body
                    .child(tagged(
                        "bundle-receipt",
                        div().child(count(
                            if s.cancelled { r::cancelled } else { r::done },
                            s.imported.len() + s.overwritten.len() + s.renamed.len(),
                        )),
                    ))
                    .child(
                        line().flex_wrap().children(
                            [
                                (r::imported, s.imported.len()),
                                (r::overwritten, s.overwritten.len()),
                                (r::renamed, s.renamed.len()),
                                (r::skipped, s.skipped.len()),
                                (r::failed, s.failed.len()),
                            ]
                            .map(|(k, n)| format!("{} {n}", t(k))),
                        ),
                    )
                    .child(note(
                        t_with(
                            r::metadata,
                            &[
                                ("added", &s.metadata.added.to_string()),
                                ("updated", &s.metadata.updated.to_string()),
                                ("unchanged", &s.metadata.unchanged.to_string()),
                            ],
                        ),
                        cx,
                    ))
                    .child(
                        line()
                            .child(pick(r::importAnother))
                            .children((n > 0).then(|| {
                                Button::new("retry", count(r::retryFailed, n))
                                    .on_click(cx.listener(|p, _, w, cx| p.apply(w, cx)))
                            })),
                    );
                body.children(
                    s.failed
                        .iter()
                        .chain(s.skipped.iter().filter(|i| i.code == "cancelled"))
                        .map(|item| {
                            note(
                                format!(
                                    "{}  {}",
                                    item.id,
                                    t(match item.code.as_str() {
                                        "cancelled" => b::issue::cancelled,
                                        "target_exists" => b::issue::target_exists,
                                        _ => b::issue::write_failed,
                                    })
                                ),
                                cx,
                            )
                        }),
                )
            }
            Bundle::Review {
                preview,
                plan,
                filter,
                ..
            } => {
                let preview = &preview.0;
                let skills = &preview.skills;
                let matches = plan.filtered(skills, *filter, &self.input.read(cx).value());
                let n = matches.len();
                let conflicts = skills.iter().filter(|s| conflict(s.status)).count();
                let (pending, writes) = plan.counts();
                let filters = [
                    b::filter::all,
                    b::filter::conflicts,
                    b::filter::new,
                    b::filter::changed,
                    b::filter::exists_unmanaged,
                    b::filter::identical,
                    b::filter::invalid,
                ];
                let items = filters
                    .iter()
                    .enumerate()
                    .map(|(index, k)| {
                        let panel = cx.weak_entity();
                        MenuItem::new(("status", index), t(*k), move |_, cx| {
                            panel
                                .update(cx, |p, cx| {
                                    if let Bundle::Review { filter, .. } = p.state() {
                                        *filter = index;
                                    }
                                    p.scroll = ui::VirtualListScrollHandle::new();
                                    cx.notify();
                                })
                                .ok();
                        })
                        .checked(index == *filter)
                    })
                    .collect();
                let meta = &preview.metadata;
                body = body
                    .child(line().child(pick(i::chooseAnother)).child(note(
                        t_with(
                            i::origin,
                            &[
                                ("kind", &preview.origin_target_kind),
                                ("date", &preview.created_at),
                                ("version", &preview.app_version),
                            ],
                        ),
                        cx,
                    )))
                    .children(
                        (!preview.bundle_skipped_skills.is_empty())
                            .then(|| count(i::bundleSkipped, preview.bundle_skipped_skills.len())),
                    )
                    .child(
                        line()
                            .child(
                                div()
                                    .flex_1()
                                    .child(ui::search_input("bundle-query", &self.input)),
                            )
                            .child(
                                Menu::new(
                                    "status-filter",
                                    Button::new("filter", t(filters[*filter]))
                                        .trailing_icon(IconName::ChevronDown),
                                    items,
                                )
                                .label(t(i::search)),
                            ),
                    )
                    .child(
                        line().flex_wrap().children(
                            [
                                (b::metadata::tags, meta.tags),
                                (b::metadata::tagGroups, meta.tag_groups),
                                (b::metadata::savedViews, meta.saved_views),
                                (b::metadata::registries, meta.registries),
                            ]
                            .map(|(key, m)| {
                                note(
                                    format!(
                                        "{}  {}",
                                        t(key),
                                        t_with(
                                            b::metadata::counts,
                                            &[
                                                ("add", &m.add.to_string()),
                                                ("update", &m.update.to_string()),
                                                ("exists", &m.exists.to_string())
                                            ]
                                        )
                                    ),
                                    cx,
                                )
                            }),
                        ),
                    );
                if conflicts > 0 {
                    let bulk = |id, key, a| {
                        tagged(
                            id,
                            Button::new(id, count(key, conflicts)).on_click(cx.listener(
                                move |p, _, _, cx| {
                                    if let Bundle::Review {
                                        preview,
                                        plan,
                                        rename,
                                        ..
                                    } = p.state()
                                    {
                                        plan.bulk(&preview.0.skills, a);
                                        *rename = None;
                                        cx.notify();
                                    }
                                },
                            )),
                        )
                    };
                    body = body.child(
                        line()
                            .flex_wrap()
                            .child(bulk("bundle-skip", i::skipAll, Action::Skip))
                            .child(bulk("bundle-overwrite", i::overwriteAll, Action::Overwrite)),
                    );
                }
                if n == 0 {
                    body = body.child(t(i::noMatch));
                } else {
                    let h = size::NAV_ROW * 2.5;
                    let list = ui::virtual_list(
                        cx.entity(),
                        "bundle-rows",
                        ui::FixedRows::new(h).sizes(n),
                        move |p, range, _, cx| range.map(|j| p.row(matches[j], cx)).collect(),
                    )
                    .track_scroll(&self.scroll)
                    .size_full();
                    body = body.child(div().h(h * n.min(3) as f32).child(list));
                }
                let ready = plan.ready();
                body.child(
                    line()
                        .flex_wrap()
                        .child(tagged(
                            "bundle-apply",
                            Button::new("apply", count(i::apply, writes))
                                .primary()
                                .disabled(!ready || busy)
                                .on_click(cx.listener(|p, _, w, cx| p.apply(w, cx))),
                        ))
                        .child(note(
                            if pending > 0 {
                                count(i::pending, pending)
                            } else if !ready {
                                t(i::fixRenames)
                            } else {
                                t(i::backupNote)
                            },
                            cx,
                        )),
                )
            }
        }
    }

    fn row(&self, index: usize, cx: &Context<Self>) -> Div {
        let Flow::Bundle(b) = &self.flow else {
            return div();
        };
        let Bundle::Review {
            preview,
            plan,
            rename,
            ..
        } = b.as_ref()
        else {
            return div();
        };
        let s = &preview.0.skills[index];
        let status = match s.status {
            StatusKind::New => b::status::new,
            StatusKind::Changed => b::status::changed,
            StatusKind::Invalid => b::status::invalid,
            StatusKind::Identical => b::status::identical,
            StatusKind::ExistsUnmanaged => b::status::exists_unmanaged,
        };
        let mut row = line().h(size::NAV_ROW * 2.5).child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(format!("{} · {}", s.name, s.id)))
                .child(note(
                    format!("{}   {}", t(status), bytes(s.content_bytes)),
                    cx,
                )),
        );
        if s.status == StatusKind::Invalid {
            return row.child(note(t(b::invalidReason::unknown), cx));
        }
        if let Some((_, field)) = rename.as_ref().filter(|(i, _)| *i == index) {
            row = row.child(
                stack()
                    .flex_1()
                    .child(
                        TextInput::new(("rename", index), field)
                            .label(t_with(i::renameTo, &[("name", &s.name)])),
                    )
                    .children(plan.problem(index).map(|k| note(t(k), cx))),
            );
        }
        let choices = [
            (
                Action::Overwrite,
                if s.status == StatusKind::New {
                    b::action::import
                } else {
                    b::action::overwrite
                },
            ),
            (Action::Skip, b::action::skip),
            (Action::Rename, b::action::rename),
        ];
        let mut label = t(b::status::changed);
        let items = choices
            .into_iter()
            .enumerate()
            .map(|(j, (a, key))| {
                let checked = plan.choice(index).is_some_and(|d| d.action == a);
                if checked {
                    label = plan
                        .choice(index)
                        .and_then(|d| d.rename_to.clone())
                        .filter(|n| !n.is_empty())
                        .map_or_else(|| t(key), Into::into);
                }
                let panel = cx.weak_entity();
                MenuItem::new(("choice", j), t(key), move |w, cx| {
                    panel.update(cx, |p, cx| p.choose(index, a, w, cx)).ok();
                })
                .checked(checked)
            })
            .collect();
        row.child(
            Menu::new(
                ("bundle-action", index),
                Button::new(("choose", index), label).trailing_icon(IconName::ChevronDown),
                items,
            )
            .label(t_with(i::decisionFor, &[("name", &s.name)])),
        )
    }
    fn choose(&mut self, index: usize, a: Action, w: &mut Window, cx: &mut Context<Self>) {
        let Bundle::Review { plan, rename, .. } = self.state() else {
            return;
        };
        if a == Action::Rename {
            let field = ui::input_state(t(i::renamePlaceholder), w, cx);
            let name = plan
                .choice(index)
                .and_then(|d| d.rename_to.clone())
                .unwrap_or_default();
            field.update(cx, |i, cx| i.set_value(name.clone(), w, cx));
            cx.subscribe(&field, move |p, input, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    if let Bundle::Review {
                        plan,
                        rename: Some((_, current)),
                        ..
                    } = p.state()
                    {
                        if input == *current {
                            plan.choose(index, a, &input.read(cx).value());
                            cx.notify();
                        }
                    }
                }
            })
            .detach();
            plan.choose(index, a, &name);
            *rename = Some((index, field));
        } else {
            plan.choose(index, a, "");
            *rename = None;
        }
        cx.notify();
    }
}
use crate::views::central::portability::Status as StatusKind;
