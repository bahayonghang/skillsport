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
            (k::countInstalled, c.installed),
            (k::countLinked, c.linked),
            (k::countUnlinked, c.unlinked),
            (k::countRepositories, c.repositories),
        ];
        let summary = div()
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
        sections = sections.child(summary).child(row);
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
            sections = sections.child(batch);
        }
        sections
    }
}
