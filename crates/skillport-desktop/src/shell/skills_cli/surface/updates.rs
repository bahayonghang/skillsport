use super::*;
use k::updates as tr;
use skillport_core::services::skills_cli::SkillsCliUpdateInventory;
use skillport_core::services::skills_cli::SkillsCliUpdateStatus as Status;

fn status_label(status: Status) -> SharedString {
    use tr::status as key;
    t(match status {
        Status::NotChecked => key::not_checked,
        Status::Checking => key::checking,
        Status::Current => key::current,
        Status::UpdateAvailable => key::update_available,
        Status::LocalModified => key::local_modified,
        Status::BaselineRequired => key::baseline_required,
        Status::Unsupported => key::unsupported,
        Status::RateLimited => key::rate_limited,
        Status::Failed => key::failed,
    })
}

impl Panel {
    pub(super) fn update_view(&self, names: &HashSet<String>, cx: &Context<Self>) -> Div {
        let model = self.model.read(cx);
        let busy = self.busy(cx);
        let mut shell = column().child(tagged(
            "cli-update-check",
            Button::new("check", t(tr::checkUpdates))
                .disabled(busy)
                .on_click(cx.listener(|p, _, _, cx| p.submit(Request::Check, cx))),
        ));
        if matches!(model.job(), Some(Job::Check | Job::Verify | Job::Apply)) {
            let applying = model.job() == Some(Job::Apply);
            let phase = t(if applying { tr::updating } else { tr::checking });
            let text = if let Some(progress) = &model.progress {
                let (done, total) = if applying {
                    (progress.selected_completed, progress.selected_total)
                } else {
                    (progress.repository_completed, progress.repository_total)
                };
                t_with(
                    tr::progress,
                    &[
                        ("phase", &phase),
                        ("completed", &done.to_string()),
                        ("total", &total.to_string()),
                    ],
                )
            } else {
                phase
            };
            shell = shell.child(
                row().child(text).child(tagged(
                    "cli-update-cancel",
                    Button::new(
                        "cancel-check",
                        t(if applying { k::cancel } else { tr::cancelCheck }),
                    )
                    .disabled(model.cancelling())
                    .on_click(cx.listener(|p, _, w, cx| {
                        p.focus.focus(w, cx);
                        p.model.update(cx, |m, cx| m.cancel(cx));
                    })),
                )),
            );
        }
        if let Some(err) = &model.updates_error {
            return shell.child(tagged(
                "cli-update-error",
                meta(i18n::format_backend_error(err), cx),
            ));
        }
        let Some(data) = &model.updates else {
            return shell;
        };
        if let Some(recovery) = &data.pending_recovery {
            let id = recovery.operation_id.clone();
            shell = shell.child(t(tr::recoveryRequired)).child(tagged(
                "cli-recover",
                Button::new("recover", t(tr::retryRecovery))
                    .disabled(busy)
                    .on_click(cx.listener(move |p, _, w, cx| {
                        p.focus.focus(w, cx);
                        p.submit(Request::Recover(id.clone()), cx);
                    })),
            ));
        }
        if data.skills.is_empty() {
            shell = shell.child(t(tr::notChecked));
        }
        let skills = &self.data.snapshot.skills;
        let by_name = data
            .skills
            .iter()
            .enumerate()
            .map(|(i, r)| (r.skill_name.as_str(), i))
            .collect::<std::collections::HashMap<_, _>>();
        let mut rows = vec![];
        let mut baseline = vec![];
        for (index, skill) in skills.iter().enumerate() {
            let Some(&i) = by_name.get(skill.name.as_str()) else {
                continue;
            };
            let r = &data.skills[i];
            if names.contains(&skill.name) && r.status == Status::BaselineRequired {
                baseline.push(skill.name.clone());
            }
            rows.push((index, i));
        }
        let groups = view::apply_groups(
            skills,
            &data.skills,
            names,
            false,
            data.pending_recovery.is_some(),
        );
        let reinstall = view::apply_groups(
            skills,
            &data.skills,
            names,
            true,
            data.pending_recovery.is_some(),
        );
        if !rows.is_empty() {
            let data = data.clone();
            let height = size::LIST_ROW * 3.;
            let mut sizes = ui::FixedRows::new(height);
            let heights = sizes.sizes(rows.len());
            let list = div().h(height * rows.len().min(3) as f32).child(
                ui::virtual_list(
                    cx.entity(),
                    "cli-update-list",
                    heights,
                    move |p, range, _, cx| {
                        range
                            .map(|i| {
                                let (skill, index) = rows[i];
                                p.update_row(&data, index, skill, cx)
                                    .h(height)
                                    .overflow_hidden()
                            })
                            .collect()
                    },
                )
                .track_scroll(&self.scroll)
                .size_full(),
            );
            shell = shell.child(list);
        }
        if !baseline.is_empty() {
            shell = shell
                .child(t(tr::baselineRequired))
                .child(meta(t(tr::reinstallHint), cx))
                .child(tagged(
                    "cli-verify",
                    Button::new("verify-baseline", t(tr::verifyBaseline))
                        .disabled(busy || data.pending_recovery.is_some())
                        .on_click(cx.listener(move |p, _, _, cx| {
                            p.submit(Request::Verify(baseline.clone()), cx)
                        })),
                ));
        }
        if !reinstall.is_empty() {
            shell = shell
                .child(tagged(
                    "cli-overwrite-warning",
                    div()
                        .child(t(tr::reinstallOverwrite))
                        .text_color(theme::tokens(cx).warning_text),
                ))
                .child(self.apply_button(reinstall, true, cx));
        }
        shell.child(self.apply_button(groups, false, cx))
    }

    fn update_row(
        &self,
        data: &SkillsCliUpdateInventory,
        i: usize,
        index: usize,
        cx: &Context<Self>,
    ) -> Div {
        let Mode::Updates(names) = &self.mode else {
            return div();
        };
        let Some(skill) = self.data.snapshot.skills.get(index) else {
            return div();
        };
        let r = &data.skills[i];
        let busy = self.busy(cx);
        let name = r.skill_name.clone();
        let weak = cx.weak_entity();
        let label = format!("{}  {}", name, status_label(r.status));
        let checkbox = ui::Checkbox::new(("update-row", i), names.contains(&name))
            .label(label)
            .disabled(busy)
            .on_change(move |on, _, cx| {
                weak.update(cx, |p, cx| {
                    if let Mode::Updates(names) = &mut p.mode {
                        if on {
                            names.insert(name.clone());
                        } else {
                            names.remove(&name);
                        }
                        cx.notify();
                    }
                })
                .ok();
            });
        let short = |sha: &Option<String>| {
            sha.as_deref()
                .unwrap_or("—")
                .chars()
                .take(8)
                .collect::<String>()
        };
        let installed = t_with(
            tr::installedRevision,
            &[("sha", &short(&r.installed_revision_sha))],
        );
        let observed = t_with(
            tr::observedRevision,
            &[("sha", &short(&r.observed_revision_sha))],
        );

        let mut line = column()
            .gap(spacing::XS)
            .child(div().truncate().child(checkbox))
            .child(meta(format!("{installed} → {observed}"), cx).truncate());
        let hint = if r.is_stale {
            Some(t(tr::stalePending))
        } else if skill
            .placements
            .iter()
            .any(|p| matches!(p.state, State::DirectCopy | State::Conflict))
        {
            Some(t(
                crate::i18n::keys::backendErrors::skills_cli::update_topology_conflict,
            ))
        } else if let Some(blocker) = r.blockers.first() {
            Some(t(i18n::catalog()
                .find(&format!("backendErrors.{}", blocker.code))
                .unwrap_or(tr::noActionable)))
        } else {
            match r.status {
                Status::LocalModified => Some(t(tr::localModified)),
                Status::Unsupported => Some(t(tr::unsupported)),
                Status::Failed => Some(t(tr::repositoryFailed)),
                Status::RateLimited => data
                    .repositories
                    .iter()
                    .find(|repo| Some(&repo.repository_key) == r.repository_key.as_ref())
                    .and_then(|repo| repo.rate_limit_reset_at.as_ref())
                    .map(|time| t_with(tr::rateReset, &[("time", time)])),
                _ => None,
            }
        };
        if let Some(hint) = hint {
            line = line.child(meta(hint, cx).text_color(theme::tokens(cx).warning_text));
        } else {
            let summary = if r.change_summary.is_empty() {
                t(tr::emptySummary)
            } else {
                r.change_summary.join(", ").into()
            };
            line = line.child(meta(summary, cx).truncate());
            if names.contains(&r.skill_name)
                && view::selectable(
                    skill,
                    r,
                    r.status == Status::BaselineRequired,
                    data.pending_recovery.is_some(),
                )
            {
                line = line.child(tagged(
                    "cli-update-preview",
                    meta(view::display_args(r), cx).truncate(),
                ));
            }
        }
        line
    }

    fn apply_button(
        &self,
        groups: Vec<(
            String,
            Vec<skillport_core::services::skills_cli::SkillsCliApplySelection>,
        )>,
        reinstall: bool,
        cx: &Context<Self>,
    ) -> Div {
        let (tag, button) = if reinstall {
            (
                "cli-reinstall",
                Button::new("reinstall", t(tr::reinstallCurrent)).destructive(),
            )
        } else {
            (
                "cli-update-apply",
                Button::new("apply", t(tr::updateSelected)).primary(),
            )
        };
        tagged(
            tag,
            button
                .disabled(groups.is_empty() || self.busy(cx))
                .on_click(cx.listener(move |p, _, _, cx| {
                    let jobs = groups
                        .iter()
                        .map(|(key, pins)| Request::Apply(key.clone(), pins.clone()))
                        .collect();
                    if p.model.update(cx, |m, cx| m.run_all(jobs, cx)) {
                        p.locked.set(true);
                        p.error = None;
                    }
                })),
        )
    }
}
