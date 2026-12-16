use super::*;
use crate::ui::{Glyph, NavIcon, NavRow, SectionHeader};
use crate::views::central::{Title, SMART};

fn row(
    id: &str,
    glyph: Glyph,
    label: SharedString,
    count: Option<usize>,
    selected: bool,
) -> NavRow {
    NavRow::new(
        SharedString::from(format!("facet-{id}")),
        label,
        NavIcon::Glyph(glyph),
    )
    .automation_id(SharedString::from(format!("central-facet-{id}")))
    .count(count)
    .selected(selected)
}

fn pair(row: impl IntoElement, actions: AnyElement) -> AnyElement {
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .child(div().flex_1().min_w_0().child(row))
        .child(actions)
        .into_any_element()
}

impl CentralPage {
    fn section(&self, id: &str, title: SharedString, cx: &Context<Self>) -> SectionHeader {
        let id = id.to_string();
        let expanded = !self.collapsed.contains(&id);
        let action = t_with(
            if expanded {
                v::ownerCollapse
            } else {
                v::ownerExpand
            },
            &[("owner", &title)],
        );
        SectionHeader::new(
            SharedString::from(format!("section-{id}")),
            title,
            action,
            expanded,
        )
        .on_toggle(cx.listener(move |this, _, _, cx| {
            if !this.collapsed.remove(&id) {
                this.collapsed.insert(id.clone());
            }
            cx.notify();
        }))
    }

    fn views(&self, lib: &Library, items: &mut Vec<AnyElement>, cx: &Context<Self>) {
        items.push(
            self.section("smart", t(v::smartViews), cx)
                .into_any_element(),
        );
        if !self.collapsed.contains("smart") {
            let labels = [v::allSkills, v::uncategorized, v::updates, v::aiReview];
            let glyphs = [
                Glyph::Layers,
                Glyph::FolderSearch,
                Glyph::ChevronsLeftRight,
                Glyph::Gem,
            ];
            for (index, label) in labels.into_iter().enumerate() {
                let key = SMART[index];
                let selected = if index == 0 {
                    self.view.tags.is_empty() && self.view.repo.is_none()
                } else {
                    self.view.tags.iter().any(|tag| tag == key)
                };
                items.push(
                    row(
                        key,
                        glyphs[index],
                        t(label),
                        Some(self.results.counts.smart[index]),
                        selected,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if index == 0 {
                            this.clear(window, cx);
                        } else {
                            this.view.toggle_tag(key.into());
                            this.project(false, cx);
                        }
                    }))
                    .into_any_element(),
                );
            }
        }
        let save = IconButton::new("save-view", IconName::Plus, t(v::savedViewsSaveCurrent))
            .disabled(!self.can_save(cx))
            .on_click(cx.listener(|this, _, window, cx| {
                this.command(
                    CentralCommand::SaveCurrentView {
                        default_name: t(v::savedViewsNameDefault),
                    },
                    window,
                    cx,
                )
            }));
        items.push(
            self.section("saved", t(v::savedViews), cx)
                .trailing(
                    div()
                        .debug_selector(|| "central-save-view".into())
                        .child(save),
                )
                .into_any_element(),
        );
        if !self.collapsed.contains("saved") {
            let current = self.view.encode();
            for (index, view) in lib.views.iter().enumerate() {
                let query = view.query.clone();
                let mut entry = row(
                    &view.id,
                    Glyph::PanelsTopLeft,
                    view.name.clone().into(),
                    None,
                    current == query,
                );
                if view.pinned {
                    entry = entry.marker(ui::Glyph::Pin, t(v::savedViewsPin));
                }
                let entry = entry.on_click(cx.listener(move |this, _, window, cx| {
                    this.apply(View::parse(&query), window, cx)
                }));
                items.push(pair(entry, self.manage(lib, index, false, cx)));
            }
            if lib.views.is_empty() {
                items.push(hint(t(v::savedViewsEmpty), cx));
            }
        }
    }

    fn tags(&self, lib: &Library, items: &mut Vec<AnyElement>, cx: &Context<Self>) {
        let new_group = IconButton::new("new-group", IconName::Plus, t(v::tagGroupsCreate))
            .disabled(self.central.read(cx).editing())
            .on_click(cx.listener(|this, _, window, cx| {
                this.command(CentralCommand::CreateTagGroup, window, cx)
            }));
        items.push(
            self.section("tags", t(v::tagGroups), cx)
                .trailing(
                    div()
                        .debug_selector(|| "central-new-group".into())
                        .child(new_group),
                )
                .into_any_element(),
        );
        if self.collapsed.contains("tags") {
            return;
        }
        let mut members: HashMap<Option<&str>, Vec<_>> = HashMap::new();
        for tag in lib
            .tags
            .iter()
            .filter(|tag| central::visible_tag(tag, &self.results.counts))
        {
            members
                .entry(tag.group_id.as_deref())
                .or_default()
                .push(tag);
        }
        for index in 0..=lib.groups.len() {
            let group = lib.groups.get(index);
            let key = group.map(|g| g.id.as_str());
            let tags = members.remove(&key).unwrap_or_default();
            if group.is_none() && tags.is_empty() {
                continue;
            }
            let section = key.unwrap_or("ungrouped");
            let mut header = self.section(
                section,
                group
                    .map(|g| g.name.clone().into())
                    .unwrap_or_else(|| t(v::tagGroupsUngrouped)),
                cx,
            );
            if group.is_some() {
                header = header.trailing(self.manage(lib, index, true, cx));
            }
            items.push(header.into_any_element());
            if self.collapsed.contains(section) {
                continue;
            }
            for tag in tags {
                let id = tag.id.clone();
                let selected = self.view.tags.contains(&id);
                let count = self
                    .results
                    .counts
                    .tags
                    .get(&id)
                    .copied()
                    .unwrap_or_default();
                let entry = row(
                    &id,
                    Glyph::Tag,
                    tag.name.clone().into(),
                    Some(count),
                    selected,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.view.toggle_tag(id.clone());
                    this.project(false, cx);
                }));
                let mut options = vec![];
                for group in &lib.groups {
                    options.push(
                        self.edit_item(
                            SharedString::from(group.id.clone()),
                            group.name.clone().into(),
                            Edit::Assign(tag.id.clone(), Some(group.id.clone())),
                            cx,
                        )
                        .checked(Some(&group.id) == tag.group_id.as_ref()),
                    );
                }
                if key.is_some() {
                    options.push(self.edit_item(
                        "ungrouped",
                        t(v::tagGroupsAssignNone),
                        Edit::Assign(tag.id.clone(), None),
                        cx,
                    ));
                }
                items.push(if options.is_empty() {
                    entry.into_any_element()
                } else {
                    pair(entry, edits::more(&tag.id, &tag.name, options))
                });
            }
        }
        if lib.groups.is_empty()
            && lib
                .tags
                .iter()
                .all(|tag| !central::visible_tag(tag, &self.results.counts))
        {
            items.push(hint(t(v::tagGroupsEmpty), cx));
        }
    }

    fn repositories(&self, lib: &Library, items: &mut Vec<AnyElement>, cx: &Context<Self>) {
        items.push(
            self.section("repos", t(v::repositories), cx)
                .into_any_element(),
        );
        if self.collapsed.contains("repos") {
            return;
        }
        items.push(
            div()
                .flex_shrink_0()
                .child(ui::search_input("central-repo-input", &self.repo_input))
                .into_any_element(),
        );
        let query = self.repo_input.read(cx).value();
        let mut tree = central::repositories(&lib.repositories, &query);
        if query.trim().is_empty() {
            // The unassigned filter above the tree covers the built-in
            // repository. Avoid an empty Local heading when it is the only one.
            tree.retain(|group| {
                group
                    .indices
                    .iter()
                    .any(|&i| !lib.repositories[i].repository.is_unknown)
            });
        }
        if tree.is_empty() && !query.trim().is_empty() {
            items.push(hint(t(v::repositorySearchEmpty), cx));
        }
        for (id, label) in [
            ("all", t(c::allRepositories)),
            ("unassigned", t(c::unassignedSource)),
        ] {
            if !query.trim().is_empty() {
                break;
            }
            let count = self
                .results
                .counts
                .repositories
                .get(id)
                .copied()
                .unwrap_or_default();
            if id == "unassigned" && count == 0 {
                continue;
            }
            items.push(self.repo_row(id, label, count, cx).into_any_element());
        }
        for (section, label, local) in [
            ("github", v::githubSection, false),
            ("local", v::localSection, true),
        ] {
            if !tree.iter().any(|g| (g.title == Title::Local) == local) {
                continue;
            }
            items.push(self.section(section, t(label), cx).into_any_element());
            if self.collapsed.contains(section) {
                continue;
            }
            for group in tree.iter().filter(|g| (g.title == Title::Local) == local) {
                if !local {
                    let label = cards::title(&group.title);
                    items.push(
                        self.section(&group.key, format!("{label}  {}", group.total).into(), cx)
                            .into_any_element(),
                    );
                    if self.collapsed.contains(&group.key) {
                        continue;
                    }
                }
                for &i in &group.indices {
                    let repo = &lib.repositories[i].repository;
                    if repo.is_unknown && query.trim().is_empty() {
                        continue;
                    }
                    let count = self
                        .results
                        .counts
                        .repositories
                        .get(&repo.id)
                        .copied()
                        .unwrap_or_default();
                    let label = if repo.is_unknown {
                        t(c::unassignedSource)
                    } else {
                        repo.name.clone().into()
                    };
                    let mut entry = self.repo_row(&repo.id, label.clone(), count, cx);
                    if repo.pinned {
                        entry = entry.marker(ui::Glyph::Pin, t(v::sidebarPinRepo));
                    }
                    let options = vec![self.edit_item(
                        "pin-repo",
                        t(if repo.pinned {
                            v::sidebarUnpinRepo
                        } else {
                            v::sidebarPinRepo
                        }),
                        Edit::PinRepository(repo.id.clone(), !repo.pinned),
                        cx,
                    )];
                    items.push(pair(entry, edits::more(&repo.id, &label, options)));
                }
            }
        }
    }

    fn repo_row(&self, id: &str, label: SharedString, count: usize, cx: &Context<Self>) -> NavRow {
        let selected = self.view.repo.as_deref().unwrap_or("all") == id;
        let next = (!selected && id != "all").then(|| id.to_string());
        row(
            &format!("repo-{id}"),
            Glyph::GitBranch,
            label,
            Some(count),
            selected,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.view.repo = next.clone();
            this.project(false, cx);
        }))
    }

    pub(super) fn facets(&self, lib: &Library, cx: &Context<Self>) -> AnyElement {
        let tokens = theme::tokens(cx);
        let mut items = vec![];
        let pinned = self.settings.read(cx).central_sidebar_pinned();
        let toggle = Button::new(
            "pin-facets",
            t(if pinned {
                v::sidebarUnpin
            } else {
                v::sidebarPin
            }),
        )
        .ghost()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.settings.update(cx, |settings, cx| {
                settings.set_central_sidebar_pinned(!pinned, cx)
            });
            this.facets_open = None;
            cx.notify();
        }));
        let collapse = self.collapsed.is_empty();
        let all = IconButton::new(
            "facet-collapse-all",
            if collapse {
                IconName::ChevronRight
            } else {
                IconName::ChevronDown
            },
            t(if collapse {
                v::sidebarCollapseAllGroups
            } else {
                v::sidebarExpandAllGroups
            }),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.collapsed.clear();
            if collapse {
                this.collapsed
                    .extend(["smart", "saved", "repos", "tags"].map(String::from));
            }
            cx.notify();
        }));
        self.views(lib, &mut items, cx);
        self.tags(lib, &mut items, cx);
        self.repositories(lib, &mut items, cx);
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(spacing::XS)
            .flex_shrink_0()
            .px(spacing::SM)
            .py(spacing::XS)
            .border_b_1()
            .border_color(tokens.divider)
            .child(
                div()
                    .debug_selector(|| "central-pin-facets".into())
                    .child(toggle),
            )
            .child(
                div()
                    .debug_selector(|| "facet-collapse-all".into())
                    .child(all),
            );
        div()
            .flex_shrink_0()
            .h_full()
            .pl(spacing::MD)
            .py(spacing::SM)
            .child(
                div()
                    .id("central-facets")
                    .debug_selector(|| "central-facets".into())
                    .w(size::SIDEBAR_W)
                    .h_full()
                    .flex()
                    .flex_col()
                    .rounded(crate::theme::tokens::radius::CARD)
                    .bg(tokens.card_bg)
                    .border_1()
                    .border_color(tokens.border)
                    .overflow_hidden()
                    .child(header)
                    .child(
                        div()
                            .id("central-facets-scroll")
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .overflow_y_scroll()
                            .px(spacing::SM)
                            .py(spacing::SM)
                            .children(items),
                    ),
            )
            .into_any_element()
    }
}

fn hint(label: SharedString, cx: &App) -> AnyElement {
    div()
        .text_role(TextRole::Meta)
        .px(spacing::ROW_X)
        .text_color(theme::tokens(cx).muted)
        .child(label)
        .into_any_element()
}
