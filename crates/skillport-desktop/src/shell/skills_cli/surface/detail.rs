use super::*;
use skillport_core::services::skills_cli::SkillsCliPlacement;

fn reason(p: &SkillsCliPlacement) -> SharedString {
    t(match p.state {
        State::ManagedLink => k::countLinked,
        State::Missing => k::placement::missing,
        State::DirectCopy => k::placement::copy,
        State::Unavailable => k::placement::unavailable,
        State::Conflict => match p.reason_code.as_deref() {
            Some("wrong_link_target") => k::placementReasons::wrong_link_target,
            Some("broken_link") => k::placementReasons::broken_link,
            Some("not_a_directory") => k::placementReasons::not_a_directory,
            _ => k::placementReasons::unreadable_entry,
        },
    })
}

impl Panel {
    pub(super) fn batch(&self, names: &HashSet<String>, cx: &Context<Self>) -> Div {
        let mut body = column().child(t_with(
            k::batch::selectedCount,
            &[("count", &names.len().to_string())],
        ));
        let mut managed = 0;
        for (index, target) in self.data.targets.iter().enumerate() {
            let id = &target.id;
            let skills = &self.data.snapshot.skills;
            let (links, _) = view::partition(skills, names, Some(id), Mutation::Link);
            let (unlinks, _) = view::partition(skills, names, Some(id), Mutation::Unlink);
            managed += unlinks.len();
            let mut line = row();
            for (action, label, count, tag) in [
                (Mutation::Link, k::batch::linkable, links.len(), "link"),
                (Mutation::Unlink, k::batch::managed, unlinks.len(), "unlink"),
            ] {
                let id = id.clone();
                let names = names.clone();
                let caption = t_with(label, &[("count", &count.to_string())]);
                let label = if action == Mutation::Unlink {
                    format!("{} · {caption}", t(k::batch::unlink))
                } else {
                    caption.to_string()
                };
                line = line.child(
                    div()
                        .debug_selector(move || format!("cli-batch-{tag}-{index}"))
                        .child(
                            Button::new(SharedString::from(format!("{tag}-{index}")), label)
                                .disabled(self.busy(cx) || count == 0)
                                .on_click(cx.listener(move |p, _, _, cx| {
                                    p.mutate(names.clone(), Some(&id), action, cx)
                                })),
                        ),
                );
            }
            body = body.child(column().child(target.display_name.clone()).child(line));
        }
        let names = names.clone();
        body.child(
            Button::new("cli-unlink-all", t(k::batch::unlinkAll))
                .disabled(self.busy(cx) || managed == 0)
                .on_click(cx.listener(move |p, _, _, cx| {
                    p.mutate(names.clone(), None, Mutation::Unlink, cx)
                })),
        )
    }
    pub(super) fn mutate(
        &mut self,
        names: HashSet<String>,
        agent: Option<&str>,
        action: Mutation,
        cx: &mut Context<Self>,
    ) {
        let (items, skipped) = view::partition(&self.data.snapshot.skills, &names, agent, action);
        if !items.is_empty() {
            self.submit(Request::Placement(action, items, skipped), cx);
        }
    }

    pub(super) fn detail(&mut self, name: String, links: bool, cx: &mut Context<Self>) -> Div {
        let Some(skill) = self.data.snapshot.skills.iter().find(|s| s.name == name) else {
            return column().child(t(k::empty));
        };
        let busy = self.busy(cx);
        let mut shell = column();
        if !busy {
            shell = shell.debug_selector(|| "cli-detail-ready".into());
        }
        let mut info = column().child(meta(
            skill
                .source
                .clone()
                .unwrap_or_else(|| t(k::buckets::unknown).to_string()),
            cx,
        ));
        for s in [
            &skill.canonical_path,
            &skill.installed_at,
            &skill.updated_at,
            &skill.folder_hash,
        ]
        .into_iter()
        .flatten()
        {
            info = info.child(meta(s.clone(), cx));
        }
        let reveal = name.clone();
        let selection = vec![name.clone()];
        let actions = row()
            .child(
                Button::new("cli-reveal", t(k::detail::reveal))
                    .disabled(busy || skill.canonical_path.is_none())
                    .on_click(cx.listener(move |p, _, _, cx| {
                        p.submit(Request::Reveal(reveal.clone()), cx)
                    })),
            )
            .child(tagged(
                "cli-detail-remove",
                Button::new("cli-remove", t(k::detail::uninstall))
                    .destructive()
                    .disabled(busy)
                    .on_click(cx.listener(move |p, _, _, cx| p.plan(selection.clone(), cx))),
            ));
        let update_name = name.clone();
        let actions = actions.child(tagged(
            "cli-detail-update",
            Button::new("update", t(k::detail::update))
                .disabled(busy)
                .on_click(cx.listener(move |p, _, w, cx| {
                    p.focus.focus(w, cx);
                    p.mode = Mode::Updates(HashSet::from([update_name.clone()]));
                    p.error = None;
                    cx.notify();
                })),
        ));
        let placements = view::ordered(skill, &self.data.targets);
        let associated = placements
            .iter()
            .filter(|p| matches!(p.state, State::ManagedLink | State::DirectCopy))
            .count();
        let summary = t_with(
            k::detail::linksSummary,
            &[
                ("associated", &associated.to_string()),
                ("total", &placements.len().to_string()),
            ],
        );
        let mut rows = column()
            .child(t(k::detail::linksHeading))
            .child(meta(summary, cx));
        let missing = placements.iter().any(|p| p.state == State::Missing);
        let managed = placements.iter().any(|p| p.state == State::ManagedLink);
        for (index, placement) in placements.into_iter().enumerate() {
            let mut line = column()
                .child(div().child(placement.display_name.clone()))
                .child(meta(reason(placement), cx));
            if let Some(action) = view::available(placement) {
                let id = placement.agent_id.clone();
                let skill = name.clone();
                let force = action == Mutation::Force;
                let confirmed = force && self.confirm_unlink.as_ref() == Some(&id);
                let label = match action {
                    Mutation::Link => k::batch::linkToPlatform,
                    Mutation::Unlink => k::batch::unlink,
                    Mutation::Force => k::detail::forceUnlink,
                };
                let mut button = Button::new(("cli-mutate", index), t(label)).disabled(busy);
                if confirmed {
                    button = button.destructive();
                    line = line.child(t(k::detail::reasonConflict));
                }
                line = line.child(
                    div()
                        .debug_selector(move || format!("cli-placement-{index}"))
                        .child(button.on_click(cx.listener(move |p, _, _, cx| {
                            if force && !confirmed {
                                p.confirm_unlink = Some(id.clone());
                                cx.notify();
                            } else {
                                p.mutate(HashSet::from([skill.clone()]), Some(&id), action, cx);
                            }
                        }))),
                );
            }
            rows = rows.child(line);
        }
        if missing || managed {
            let (action, label) = if missing {
                (Mutation::Link, k::detail::linkAll)
            } else {
                (Mutation::Unlink, k::detail::unlinkAll)
            };
            let skill = name.clone();
            rows = rows.child(
                Button::new("cli-all-links", t(label))
                    .disabled(busy)
                    .on_click(cx.listener(move |p, _, _, cx| {
                        p.mutate(HashSet::from([skill.clone()]), None, action, cx);
                    })),
            );
        }
        if links {
            shell = shell.child(rows).child(info).child(actions);
        } else {
            shell = shell.child(info).child(actions).child(rows);
        }
        shell = shell.child(t(k::detail::docHeading));
        if let Some(doc) = &self.document {
            let body = if doc.content.trim().is_empty() {
                div().child(t(k::detail::docEmpty))
            } else {
                div()
                    .h(size::LIST_ROW * 6.)
                    .child(self.reader.preview(&doc.content, cx))
            };
            shell = shell
                .child(meta(
                    t_with(
                        k::detail::docBytes,
                        &[("bytes", &doc.byte_size.to_string())],
                    ),
                    cx,
                ))
                .child(tagged("cli-document", body));
        } else if busy {
            shell = shell.child(t(k::detail::docLoading));
        } else {
            shell = shell.child(
                Button::new("retry-doc", t(crate::i18n::keys::common::retry)).on_click(
                    cx.listener(move |p, _, _, cx| p.submit(Request::Document(name.clone()), cx)),
                ),
            );
        }
        shell
    }
}
