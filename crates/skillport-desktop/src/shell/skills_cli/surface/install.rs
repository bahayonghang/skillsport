use super::*;
use k::install as tr;

impl Panel {
    pub(super) fn install_view(&mut self, cx: &Context<Self>) -> Div {
        let step = self.install.step;
        let busy = self.busy(cx);
        let steps = row().children(
            [
                (Step::Source, tr::stepSource),
                (Step::Skills, tr::stepSkills),
                (Step::Platforms, tr::stepPlatforms),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, (kind, label))| {
                let color = if kind == step {
                    theme::tokens(cx).accent_text
                } else {
                    theme::tokens(cx).muted
                };
                div()
                    .text_role(TextRole::Meta)
                    .text_color(color)
                    .child(format!("{}  {}", i + 1, t(label)))
            }),
        );
        let mut shell = column().child(steps);
        if step == Step::Source {
            let input = ui::TextInput::new("cli-source", &self.input)
                .label(t(k::sourceLabel))
                .disabled(busy);
            shell = shell
                .child(input)
                .child(tagged(
                    "cli-preview",
                    Button::new("preview", t(k::preview))
                        .primary()
                        .disabled(busy)
                        .on_click(cx.listener(|p, _, _, cx| {
                            let text = p.input.read(cx).value().trim().to_owned();
                            p.preview(text, cx);
                        })),
                ))
                .child(t(tr::recentHeading));
            let Some(recent) = self.data.recent.as_ref() else {
                return shell.child(meta(t(tr::recentLoadWarning), cx));
            };
            if recent.is_empty() {
                return shell.child(meta(t(tr::recentEmpty), cx));
            }
            return shell.children(recent.iter().enumerate().map(|(i, source)| {
                let value = source.clone();
                div()
                    .debug_selector(move || format!("cli-recent-{i}"))
                    .child(
                        Button::new(("recent", i), source.clone())
                            .ghost()
                            .disabled(busy)
                            .on_click(cx.listener(move |p, _, w, cx| {
                                p.input
                                    .update(cx, |field, cx| field.set_value(value.clone(), w, cx));
                                p.preview(value.clone(), cx);
                            })),
                    )
            }));
        }

        let skills = step == Step::Skills;
        let count = if skills {
            self.install.preview.len()
        } else {
            self.data.targets.len()
        };
        let chosen = if skills {
            self.install.names.len()
        } else {
            self.install.agents.len()
        };
        let toggle = Button::new(
            "cli-select-all",
            if chosen == count {
                t(tr::clearAll)
            } else {
                t(tr::selectAll)
            },
        )
        .ghost()
        .disabled(busy)
        .on_click(cx.listener(move |p, _, _, cx| {
            if skills {
                p.install.names = if chosen == count {
                    HashSet::new()
                } else {
                    p.install.preview.iter().cloned().collect()
                };
            } else {
                p.install.agents = if chosen == count {
                    HashSet::new()
                } else {
                    p.data.targets.iter().map(|t| t.id.clone()).collect()
                };
            }
            cx.notify();
        }));
        shell = shell.child(meta(self.install.source.clone(), cx)).child(
            row()
                .child(t_with(
                    k::batch::selectedCount,
                    &[("count", &chosen.to_string())],
                ))
                .child(toggle),
        );
        if count == 0 {
            shell = shell.child(t(if skills {
                tr::previewEmpty
            } else {
                tr::platformsEmpty
            }));
        } else {
            shell = shell.child(self.choices(count, Self::install_choice, cx));
        }
        let mut actions = row().child(Button::new("back", t(tr::back)).disabled(busy).on_click(
            cx.listener(move |p, _, _, cx| {
                p.install.step = if skills { Step::Source } else { Step::Skills };
                p.error = None;
                p.scroll = ui::VirtualListScrollHandle::new();
                cx.notify();
            }),
        ));
        if skills {
            actions = actions.child(tagged(
                "cli-step-next",
                Button::new("next", t(tr::r#continue))
                    .primary()
                    .disabled(chosen == 0 || busy)
                    .on_click(cx.listener(|p, _, _, cx| {
                        p.install.step = Step::Platforms;
                        p.scroll = ui::VirtualListScrollHandle::new();
                        cx.notify();
                    })),
            ));
        } else {
            let spec = self
                .data
                .doctor
                .as_ref()
                .map(|d| d.npm_spec.as_str())
                .unwrap_or_default();
            let command = self.install.command(spec, &self.data.targets);
            if !command.is_empty() {
                shell = shell.child(t(tr::commandPreview)).child(meta(command, cx));
            }
            if self.model.read(cx).job() == Some(Job::Install) {
                actions =
                    actions.child(Button::new("cancel", t(k::cancel)).on_click(
                        cx.listener(|p, _, _, cx| p.model.update(cx, |m, cx| m.cancel(cx))),
                    ));
            }
            actions = actions.child(tagged(
                "cli-install-commit",
                Button::new("commit", t(k::add))
                    .primary()
                    .disabled(chosen == 0 || busy || spec.is_empty())
                    .on_click(cx.listener(|p, _, _, cx| {
                        if let Some(input) = p.install.selection(&p.data.targets) {
                            p.submit(Request::Install(input), cx);
                        }
                    })),
            ));
        }
        shell.child(actions)
    }

    fn preview(&mut self, source: String, cx: &mut Context<Self>) {
        if self.busy(cx) {
            return;
        }
        self.install = Install {
            source: source.clone(),
            ..Default::default()
        };
        self.submit(Request::Preview(source), cx);
    }

    fn install_choice(&self, i: usize, cx: &Context<Self>) -> Div {
        let skill = self.install.step == Step::Skills;
        let (id, label, checked) = if skill {
            let name = &self.install.preview[i];
            let label = if self.data.snapshot.skills.iter().any(|s| &s.name == name) {
                format!("{name} · {}", t(tr::skillInstalled))
            } else {
                name.clone()
            };
            (name.clone(), label, self.install.names.contains(name))
        } else {
            let target = &self.data.targets[i];
            let n = self
                .data
                .snapshot
                .skills
                .iter()
                .filter(|s| {
                    s.placements.iter().any(|p| {
                        p.agent_id == target.id
                            && matches!(p.state, State::ManagedLink | State::DirectCopy)
                    })
                })
                .count();
            let label = format!(
                "{} · {}",
                target.display_name,
                t_with(tr::platformCount, &[("count", &n.to_string())])
            );
            (
                target.id.clone(),
                label,
                self.install.agents.contains(&target.id),
            )
        };
        let weak = cx.weak_entity();
        row().child(
            div().min_w_0().child(
                ui::Checkbox::new(("choice", i), checked)
                    .label(label)
                    .disabled(self.busy(cx))
                    .on_change(move |on, _, cx| {
                        weak.update(cx, |p, cx| {
                            let set = if skill {
                                &mut p.install.names
                            } else {
                                &mut p.install.agents
                            };
                            if on {
                                set.insert(id.clone());
                            } else {
                                set.remove(&id);
                            }
                            cx.notify();
                        })
                        .ok();
                    }),
            ),
        )
    }
}
