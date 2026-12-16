use super::*;

fn menu(id: &'static str, label: SharedString, items: Vec<MenuItem>) -> impl IntoElement {
    div().debug_selector(move || id.into()).child(
        Menu::new(
            id,
            Button::new(SharedString::from(format!("{id}-toggle")), label.clone())
                .ghost()
                .trailing_icon(IconName::ChevronDown),
            items,
        )
        .label(label),
    )
}
impl Page {
    fn export(&mut self, selected: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy(cx) {
            return;
        }
        let Some(inventory) = self.inventory.clone() else {
            return;
        };
        let scope = if selected { "selected" } else { "all" };
        let names = selected.then(|| self.selected(cx));
        let file = format!(
            "skillport-skills-cli-{scope}-{}.json",
            chrono::Utc::now().date_naive()
        );
        let path = cx.prompt_for_new_path(std::path::Path::new("."), Some(&file));
        self.saving = Some(cx.spawn_in(w, async move |this, cx| {
            let result = path.await;
            this.update_in(cx, |page, w, cx| {
                page.saving = None;
                cx.notify();
                if page.busy(cx)
                    || page
                        .inventory
                        .as_ref()
                        .is_none_or(|new| !Arc::ptr_eq(new, &inventory))
                {
                    return;
                }
                let destination = match result {
                    Ok(Ok(None)) => return,
                    Ok(Ok(Some(path))) => path.to_str().map(String::from),
                    _ => None,
                };
                if let Some(path) = destination {
                    page.model.update(cx, |m, cx| {
                        m.run(
                            Request::Export {
                                path,
                                inventory,
                                selected: names,
                            },
                            cx,
                        )
                    });
                } else {
                    Toast::error(t(
                        crate::i18n::keys::backendErrors::skills_cli::export_failed,
                    ))
                    .push(w, cx);
                }
            })
            .ok();
        }));
        cx.notify();
    }
    pub(super) fn refresh(&self, cx: &Context<Self>) -> impl IntoElement {
        div().debug_selector(|| "skills-cli-refresh".into()).child(
            IconButton::new("cli-refresh", IconName::RefreshCw, t(k::refresh))
                .disabled(self.busy(cx))
                .on_click(cx.listener(|p, _, _, cx| {
                    p.model.update(cx, |m, cx| m.run(Request::Load, cx));
                })),
        )
    }
    pub(super) fn header(&self, header: PageHeader, cx: &Context<Self>) -> PageHeader {
        let list = self.list.clone();
        let subtitle = match self.inventory.as_ref().map(|d| &d.doctor) {
            Some(Ok(info)) => t_with(
                k::doctorOk,
                &[("version", &info.node_version), ("spec", &info.npm_spec)],
            ),
            Some(Err(error)) => i18n::format_backend_error(error),
            None => t(k::doctorChecking),
        };
        let install = Button::new("cli-install", t(k::installSkills))
            .primary()
            .disabled(self.busy(cx) || self.inventory.as_ref().is_none_or(|d| d.doctor.is_err()))
            .on_click(cx.listener(|p, _, w, cx| p.open(Mode::Install, w, cx)));
        header
            .subtitle(subtitle)
            .action(presentation_toggle(
                "cli-presentation",
                list.read(cx).presentation(),
                move |mode, _, cx| list.update(cx, |l, cx| l.set_presentation(mode, cx)),
            ))
            .action(self.refresh(cx))
            .action(
                div()
                    .debug_selector(|| "cli-install-open".into())
                    .child(install),
            )
    }
    fn option(
        &self,
        id: String,
        label: SharedString,
        checked: bool,
        change: impl Fn(&mut Filter) + 'static,
        cx: &Context<Self>,
    ) -> MenuItem {
        let weak = cx.weak_entity();
        MenuItem::new(id, label, move |_, cx| {
            weak.update(cx, |p, cx| {
                change(&mut p.filter);
                p.project(false, cx);
            })
            .ok();
        })
        .checked(checked)
    }
    pub(super) fn toolbar(
        &self,
        data: &Inventory,
        result: &Projection,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mut sections = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .px(spacing::MD)
            .py(spacing::SM)
            .gap(spacing::SM);
        if !self.busy(cx) {
            sections = sections.debug_selector(|| "skills-cli-ready".into());
        }
        let c = &result.census;
        let counts = [
            (k::countLinked, c.linked),
            (k::countUnlinked, c.unlinked),
            (k::countRepositories, c.repositories),
        ];
        let summary = div()
            .child(
                div().debug_selector(|| "cli-census".into()).child(
                    Button::new(
                        "inventory-count",
                        format!("{}  {}", t(k::census::kpiInstalled), c.installed),
                    )
                    .ghost()
                    .trailing_icon(IconName::ChevronRight)
                    .disabled(self.busy(cx))
                    .on_click(cx.listener(|p, _, w, cx| p.open(Mode::Census, w, cx))),
                ),
            )
            .flex()
            .flex_wrap()
            .items_center()
            .gap(spacing::MD)
            .text_role(TextRole::Meta)
            .children(
                counts
                    .into_iter()
                    .map(|(label, n)| div().child(format!("{}  {n}", t(label)))),
            );
        let mut filters = vec![
            self.option(
                "all".into(),
                t(k::buckets::all),
                self.filter.agent.is_none(),
                |f| f.agent = None,
                cx,
            ),
            self.option(
                "unlinked".into(),
                t(k::unlinkedOnly),
                self.filter.unlinked,
                |f| f.unlinked = !f.unlinked,
                cx,
            ),
        ];
        for target in &data.targets {
            let id = target.id.clone();
            filters.push(self.option(
                format!("agent-{id}"),
                target.display_name.clone().into(),
                self.filter.agent.as_ref() == Some(&id),
                move |f| f.agent = Some(id.clone()),
                cx,
            ));
        }
        let modes = [
            (Group::None, k::groupByNone),
            (Group::Repository, k::groupByRepo),
            (Group::Platform, k::groupByPlatform),
            (Group::Status, k::groupByStatus),
        ];
        let groups = modes
            .into_iter()
            .enumerate()
            .map(|(i, (group, label))| {
                self.option(
                    format!("group-{i}"),
                    t(label),
                    self.filter.group == group,
                    move |f| f.group = group,
                    cx,
                )
            })
            .collect();
        let list = self.list.clone();
        let row = div()
            .flex()
            .items_center()
            .gap(spacing::XS)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .debug_selector(|| "skills-cli-search".into())
                    .child(ui::search_input("cli-search", &self.input)),
            )
            .child(menu("cli-filter", t(k::platformFilter), filters))
            .child(menu("cli-group", t(k::groupBy), groups))
            .child(
                Button::new("cli-select", t(k::selectAll))
                    .ghost()
                    .disabled(self.list.read(cx).is_empty())
                    .on_click(move |_, _, cx| list.update(cx, |l, cx| l.select_all(cx))),
            );
        let count = self
            .updates
            .iter()
            .flat_map(|u| &u.skills)
            .filter(|r| r.pending_revision_sha.is_some())
            .count();
        let caption = if count > 0 {
            t_with(k::updateBadge, &[("count", &count.to_string())])
        } else {
            t(k::updates::checkUpdates)
        };
        let summary = summary.child(
            div().debug_selector(|| "cli-updates".into()).child(
                Button::new("cli-update-review", caption)
                    .ghost()
                    .disabled(self.busy(cx))
                    .on_click(cx.listener(|p, _, w, cx| {
                        if let Some(data) = &p.inventory {
                            let all = data
                                .snapshot
                                .skills
                                .iter()
                                .map(|s| s.name.clone())
                                .collect();
                            p.open(Mode::Updates(all), w, cx)
                        }
                    })),
            ),
        );
        let summary = summary.child(
            div().debug_selector(|| "cli-cleanup".into()).child(
                Button::new("cleanup", t(k::cleanupUnavailable))
                    .ghost()
                    .disabled(
                        self.busy(cx)
                            || !data
                                .snapshot
                                .skills
                                .iter()
                                .any(|s| view::cleanup(s).is_some()),
                    )
                    .on_click(cx.listener(|p, _, w, cx| p.open(Mode::Cleanup, w, cx))),
            ),
        );
        sections = sections
            .child(
                summary.child(
                    Button::new("cli-export", t(k::exportAll))
                        .ghost()
                        .disabled(self.busy(cx))
                        .on_click(cx.listener(|p, _, w, cx| p.export(false, w, cx))),
                ),
            )
            .child(row);
        let selected = self.selected(cx);
        if !selected.is_empty() {
            let list = self.list.clone();
            let batch = div()
                .debug_selector(|| "skills-cli-batch".into())
                .flex()
                .flex_wrap()
                .items_center()
                .gap(spacing::SM)
                .child(t_with(
                    k::batch::selectedCount,
                    &[("count", &selected.len().to_string())],
                ))
                .child(
                    Button::new("cli-clear", t(k::batch::clear))
                        .ghost()
                        .on_click(move |_, _, cx| list.update(cx, |l, cx| l.clear_selection(cx))),
                );
            let batch = batch
                .child(
                    div().debug_selector(|| "cli-batch-update".into()).child(
                        Button::new("batch-update", t(k::batch::update))
                            .disabled(self.busy(cx))
                            .on_click(cx.listener(|p, _, w, cx| {
                                p.open(Mode::Updates(p.selected(cx)), w, cx)
                            })),
                    ),
                )
                .child(
                    div().debug_selector(|| "cli-batch-open".into()).child(
                        Button::new("cli-links", t(k::manageLinks))
                            .disabled(self.busy(cx))
                            .on_click(cx.listener(|p, _, w, cx| {
                                p.open(Mode::Batch(p.selected(cx)), w, cx)
                            })),
                    ),
                )
                .child(
                    div().debug_selector(|| "cli-export-selected".into()).child(
                        Button::new("cli-selected", t(k::batch::exportSelected))
                            .disabled(self.busy(cx))
                            .on_click(cx.listener(|p, _, w, cx| p.export(true, w, cx))),
                    ),
                )
                .child(
                    Button::new("cli-batch-remove", t(k::uninstallConfirm))
                        .destructive()
                        .disabled(self.busy(cx))
                        .on_click(cx.listener(|p, _, w, cx| {
                            let names = p.selected(cx);
                            if let Some(data) = &p.inventory {
                                let ordered = data
                                    .snapshot
                                    .skills
                                    .iter()
                                    .filter(|s| names.contains(&s.name))
                                    .map(|s| s.name.clone())
                                    .collect();
                                p.open(Mode::Remove(ordered), w, cx);
                            }
                        })),
                );
            sections = sections.child(batch);
        }
        sections
    }
}
