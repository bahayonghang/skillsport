use super::*;
use crate::theme::tokens::Tint;
use crate::ui::skill_card::{repo_color_index, UNKNOWN_REPO_COLOR};
use crate::ui::{
    semantic_icons, FacetBadgeTone, FacetDivider, FacetHeaderButton, FacetIconButton, FacetLeading,
    FacetRow, FacetSectionHeader, FacetSectionTier, FacetTreeBranch, Glyph,
};
use crate::views::central::{Title, SMART};

fn facet_row(
    id: &str,
    leading: FacetLeading,
    label: SharedString,
    count: Option<usize>,
    active: bool,
) -> FacetRow {
    FacetRow::new(SharedString::from(format!("facet-{id}")), label, leading)
        .automation_id(SharedString::from(format!("central-facet-{id}")))
        .count(count)
        .active(active)
}

fn section_block(children: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(spacing::XS)
        .children(children)
        .into_any_element()
}

impl CentralPage {
    fn section_header(
        &self,
        id: &str,
        title: SharedString,
        tier: FacetSectionTier,
        automation_id: SharedString,
        cx: &Context<Self>,
    ) -> FacetSectionHeader {
        let key = id.to_string();
        let expanded = !self.collapsed.contains(&key);
        let action = t_with(
            if expanded {
                v::ownerCollapse
            } else {
                v::ownerExpand
            },
            &[("owner", &title)],
        );
        FacetSectionHeader::new(
            SharedString::from(format!("section-{key}")),
            title,
            action,
            expanded,
        )
        .tier(tier)
        .automation_id(automation_id)
        .on_toggle(cx.listener(move |this, _, _, cx| {
            if !this.collapsed.remove(&key) {
                this.collapsed.insert(key.clone());
            }
            cx.notify();
        }))
    }

    fn smart_section(&self, cx: &Context<Self>) -> AnyElement {
        let mut items = vec![self
            .section_header(
                "smart",
                t(v::smartViews),
                FacetSectionTier::Group,
                "central-facet-section-smart".into(),
                cx,
            )
            .into_any_element()];
        if !self.collapsed.contains("smart") {
            let specs = [
                (v::allSkills, semantic_icons::SMART_ALL_SKILLS, None),
                (v::uncategorized, semantic_icons::SMART_UNCATEGORIZED, None),
                (
                    v::updates,
                    semantic_icons::SMART_UPDATES,
                    Some(FacetBadgeTone::Warning),
                ),
                (
                    v::aiReview,
                    semantic_icons::SMART_AI_REVIEW,
                    Some(FacetBadgeTone::Secondary),
                ),
            ];
            for (index, (label, glyph, badge_tone)) in specs.into_iter().enumerate() {
                let key = SMART[index];
                let active = if index == 0 {
                    self.view.tags.is_empty() && self.view.repo.is_none()
                } else {
                    self.view.tags.iter().any(|tag| tag == key)
                };
                let mut entry = facet_row(
                    key,
                    FacetLeading::Glyph(glyph),
                    t(label),
                    Some(self.results.counts.smart[index]),
                    active,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    if index == 0 {
                        this.clear(window, cx);
                    } else {
                        this.view.toggle_tag(key.into());
                        this.project(false, cx);
                    }
                }));
                if let Some(tone) = badge_tone {
                    entry = entry.badge_tone(tone);
                }
                items.push(entry.into_any_element());
            }
        }
        section_block(items)
    }

    fn saved_section(&self, lib: &Library, cx: &Context<Self>) -> AnyElement {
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
        let mut items = vec![self
            .section_header(
                "saved",
                t(v::savedViews),
                FacetSectionTier::Group,
                "central-facet-section-saved".into(),
                cx,
            )
            .trailing(
                div()
                    .debug_selector(|| "central-save-view".into())
                    .child(save),
            )
            .into_any_element()];
        if !self.collapsed.contains("saved") {
            let current = self.view.encode();
            for (index, view) in lib.views.iter().enumerate() {
                let query = view.query.clone();
                let mut entry = facet_row(
                    &view.id,
                    FacetLeading::Glyph(Glyph::PanelsTopLeft),
                    view.name.clone().into(),
                    None,
                    current == query,
                )
                .overflow(
                    format!("view-{}", view.id),
                    self.manage(lib, index, false, cx),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.apply(View::parse(&query), window, cx)
                }));
                if view.pinned {
                    entry = entry.marker(Glyph::Pin, t(v::savedViewsPin));
                }
                items.push(entry.into_any_element());
            }
            if lib.views.is_empty() {
                items.push(hint(None, t(v::savedViewsEmpty), cx));
            }
        }
        section_block(items)
    }

    fn tags_section(&self, lib: &Library, cx: &Context<Self>) -> AnyElement {
        let new_group = IconButton::new("new-group", IconName::Plus, t(v::tagGroupsCreate))
            .disabled(self.central.read(cx).editing())
            .on_click(cx.listener(|this, _, window, cx| {
                this.command(CentralCommand::CreateTagGroup, window, cx)
            }));
        let mut items = vec![self
            .section_header(
                "tags",
                t(v::tagGroups),
                FacetSectionTier::Group,
                "central-facet-section-tags".into(),
                cx,
            )
            .trailing(
                div()
                    .debug_selector(|| "central-new-group".into())
                    .child(new_group),
            )
            .into_any_element()];
        if self.collapsed.contains("tags") {
            return section_block(items);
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
            let mut header = self.section_header(
                section,
                group
                    .map(|g| g.name.clone().into())
                    .unwrap_or_else(|| t(v::tagGroupsUngrouped)),
                FacetSectionTier::Sub,
                SharedString::from(format!("central-facet-tag-group-{section}")),
                cx,
            );
            if let Some(group) = group {
                let group_id = group.id.clone();
                header = header.trailing(
                    div()
                        .debug_selector(move || format!("central-facet-tag-group-more-{group_id}"))
                        .child(self.manage(lib, index, true, cx)),
                );
            }
            items.push(header.into_any_element());
            if self.collapsed.contains(section) {
                continue;
            }
            for tag in tags {
                let id = tag.id.clone();
                let active = self.view.tags.contains(&id);
                let count = self
                    .results
                    .counts
                    .tags
                    .get(&id)
                    .copied()
                    .unwrap_or_default();
                let mut entry = facet_row(
                    &id,
                    FacetLeading::Glyph(Glyph::Tag),
                    tag.name.clone().into(),
                    Some(count),
                    active,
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
                if !options.is_empty() {
                    entry = entry.overflow(
                        format!("tag-{}", tag.id),
                        edits::more(&tag.id, &tag.name, options),
                    );
                }
                items.push(entry.into_any_element());
            }
        }
        if lib.groups.is_empty()
            && lib
                .tags
                .iter()
                .all(|tag| !central::visible_tag(tag, &self.results.counts))
        {
            items.push(hint(None, t(v::tagGroupsEmpty), cx));
        }
        section_block(items)
    }

    fn repositories_section(&self, lib: &Library, cx: &Context<Self>) -> AnyElement {
        let mut items = vec![self
            .section_header(
                "repos",
                t(v::repositories),
                FacetSectionTier::Group,
                "central-facet-section-repos".into(),
                cx,
            )
            .into_any_element()];
        if self.collapsed.contains("repos") {
            return section_block(items);
        }
        items.push(
            div()
                .flex_shrink_0()
                .pb(spacing::XS)
                .debug_selector(|| "central-repo-input".into())
                .child(ui::search_input("central-repo-input", &self.repo_input))
                .into_any_element(),
        );
        let query = self.repo_input.read(cx).value();
        let searching = !query.trim().is_empty();
        let mut tree = central::repositories(&lib.repositories, &query);
        if !searching {
            // The pinned Unassigned filter covers the built-in unknown repository.
            // Never duplicate unknown repositories inside the tree or show an empty Local heading.
            tree.retain(|group| {
                group
                    .indices
                    .iter()
                    .any(|&i| !lib.repositories[i].repository.is_unknown)
            });
            for (id, label, leading) in [
                (
                    "all",
                    t(c::allRepositories),
                    FacetLeading::Glyph(Glyph::GitBranch),
                ),
                (
                    "unassigned",
                    t(c::unassignedSource),
                    FacetLeading::RepoDot(UNKNOWN_REPO_COLOR),
                ),
            ] {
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
                items.push(
                    self.repo_row(id, leading, label.clone(), label, count, cx)
                        .into_any_element(),
                );
            }
        } else if tree.is_empty() {
            items.push(hint(
                Some("central-repo-search-empty"),
                t(v::repositorySearchEmpty),
                cx,
            ));
        }
        for (section, label, local) in [
            ("github", v::githubSection, false),
            ("local", v::localSection, true),
        ] {
            if !tree.iter().any(|g| (g.title == Title::Local) == local) {
                continue;
            }
            items.push(
                div()
                    .pt(spacing::XS)
                    .flex_shrink_0()
                    .child(self.section_header(
                        section,
                        t(label),
                        FacetSectionTier::Sub,
                        SharedString::from(format!("central-facet-section-{section}")),
                        cx,
                    ))
                    .into_any_element(),
            );
            if self.collapsed.contains(section) {
                continue;
            }
            if !local {
                for group in tree.iter().filter(|g| g.title != Title::Local) {
                    let owner_count = group.filtered_count(
                        &lib.repositories,
                        &self.results.counts.repositories,
                        searching,
                    );
                    items.push(
                        self.section_header(
                            &group.key,
                            cards::title(&group.title),
                            FacetSectionTier::Owner,
                            SharedString::from(format!("central-facet-owner-{}", group.key)),
                            cx,
                        )
                        .count(owner_count)
                        .into_any_element(),
                    );
                    if self.collapsed.contains(&group.key) {
                        continue;
                    }
                    let children = self.repo_children(lib, group, searching, cx);
                    if !children.is_empty() {
                        items.push(
                            FacetTreeBranch::new(children)
                                .with_guide(group.key.clone())
                                .into_any_element(),
                        );
                    }
                }
            } else {
                let mut children = Vec::new();
                for group in tree.iter().filter(|g| g.title == Title::Local) {
                    children.extend(self.repo_children(lib, group, searching, cx));
                }
                if !children.is_empty() {
                    items.push(FacetTreeBranch::new(children).into_any_element());
                }
            }
        }
        section_block(items)
    }

    fn repo_children(
        &self,
        lib: &Library,
        group: &central::Group,
        searching: bool,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let mut children = Vec::new();
        for &i in &group.indices {
            let repo = &lib.repositories[i].repository;
            if repo.is_unknown && !searching {
                continue;
            }
            let count = self
                .results
                .counts
                .repositories
                .get(&repo.id)
                .copied()
                .unwrap_or_default();
            let (display_label, full_label, dot_index) = if repo.is_unknown {
                let unassigned = t(c::unassignedSource);
                (unassigned.clone(), unassigned, UNKNOWN_REPO_COLOR)
            } else {
                let short = group.short_repo_name(&repo.name).to_string();
                (
                    SharedString::from(short),
                    SharedString::from(repo.name.clone()),
                    repo_color_index(&repo.name),
                )
            };
            let mut entry = self.repo_row(
                &repo.id,
                FacetLeading::RepoDot(dot_index),
                display_label,
                full_label.clone(),
                count,
                cx,
            );
            if repo.pinned {
                entry = entry.marker(Glyph::Pin, t(v::sidebarPinRepo));
            }
            if !repo.is_unknown {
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
                entry = entry.overflow(
                    format!("repo-{}", repo.id),
                    edits::more(&repo.id, &full_label, options),
                );
            }
            children.push(entry.into_any_element());
        }
        children
    }

    fn repo_row(
        &self,
        id: &str,
        leading: FacetLeading,
        label: SharedString,
        full_label: SharedString,
        count: usize,
        cx: &Context<Self>,
    ) -> FacetRow {
        // Default unfiltered `All repositories` stays calm/neutral so active
        // narrowing filters and specific repositories lead visually.
        let active = id != "all" && self.view.repo.as_deref() == Some(id);
        let next = (!active && id != "all").then(|| id.to_string());
        facet_row(&format!("repo-{id}"), leading, label, Some(count), active)
            .full_label(full_label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.view.repo = next.clone();
                this.project(false, cx);
            }))
    }

    pub(super) fn facets(&self, lib: &Library, cx: &Context<Self>) -> AnyElement {
        let tokens = theme::tokens(cx);
        let pinned = self.settings.read(cx).central_sidebar_pinned();
        let collapse = self.collapsed.is_empty();

        let collapse_all = FacetHeaderButton::new(
            "facet-collapse-all",
            if collapse {
                semantic_icons::COLLAPSE_ALL_GROUPS
            } else {
                semantic_icons::EXPAND_ALL_GROUPS
            },
            t(if collapse {
                v::sidebarCollapseAllShort
            } else {
                v::sidebarExpandAllShort
            }),
            t(if collapse {
                v::sidebarCollapseAllGroupsAria
            } else {
                v::sidebarExpandAllGroupsAria
            }),
            t(if collapse {
                v::sidebarCollapseAllGroups
            } else {
                v::sidebarExpandAllGroups
            }),
        )
        .automation_id("facet-collapse-all")
        .on_click(cx.listener(move |this, _, _, cx| {
            this.collapsed.clear();
            if collapse {
                this.collapsed
                    .extend(["smart", "saved", "repos", "tags"].map(String::from));
            }
            cx.notify();
        }));

        let pin = FacetIconButton::new(
            "pin-facets",
            if pinned {
                semantic_icons::UNPIN
            } else {
                semantic_icons::PIN
            },
            t(if pinned {
                v::sidebarUnpin
            } else {
                v::sidebarPin
            }),
        )
        .automation_id("central-pin-facets")
        .active(pinned)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.settings.update(cx, |settings, cx| {
                settings.set_central_sidebar_pinned(!pinned, cx)
            });
            this.facets_open = None;
            cx.notify();
        }));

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
            .child(div().min_w_0().flex_1().child(collapse_all))
            .child(pin);

        // Sit directly on the parent `content_bg` canvas in Mica (avoiding a
        // second translucent `content_bg` stack that would brighten to `card_bg`)
        // and paint solid `content_bg` in opaque chains.
        let panel_bg = if tokens.is_opaque_chain() {
            tokens.content_bg
        } else {
            Tint::TRANSPARENT
        };

        div()
            .id("central-facets")
            .debug_selector(|| "central-facets".into())
            .flex_shrink_0()
            .w(size::FACET_PANEL_W)
            .h_full()
            .flex()
            .flex_col()
            .bg(panel_bg)
            .border_r_1()
            .border_color(tokens.divider)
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
                    .child(self.smart_section(cx))
                    .child(FacetDivider::new().automation_id("central-facet-divider-0"))
                    .child(self.saved_section(lib, cx))
                    .child(FacetDivider::new().automation_id("central-facet-divider-1"))
                    .child(self.tags_section(lib, cx))
                    .child(FacetDivider::new().automation_id("central-facet-divider-2"))
                    .child(self.repositories_section(lib, cx)),
            )
            .into_any_element()
    }
}

fn hint(selector: Option<&'static str>, label: SharedString, cx: &App) -> AnyElement {
    let mut el = div()
        .text_role(TextRole::Meta)
        .px(spacing::SM)
        .py(spacing::XS)
        .text_color(theme::tokens(cx).muted)
        .child(label);
    if let Some(selector) = selector {
        el = el.debug_selector(move || selector.into());
    }
    el.into_any_element()
}
