use super::*;
use crate::ui::skill_card::presentation_toggle;
use crate::views::central::query::{Predicate, Query};
use crate::views::platform_targets::sidebar_targets;

impl CentralPage {
    pub(super) fn header(&self, open: bool, cx: &Context<Self>) -> PageHeader {
        let toggle = if open {
            (IconName::PanelLeftClose, v::sidebarCollapse)
        } else {
            (IconName::PanelLeftOpen, v::sidebarExpand)
        };
        let mut header = PageHeader::new("central-header", t(keys::sidebar::centralSkills));
        if let Some(library) = &self.library {
            let selected = self.list.read(cx).selection().len();
            let count = self.results.matches.len();
            header = if selected > 0 {
                let label = t_with(c::selectedCount, &[("count", &selected.to_string())]);
                header.stacked_subtitle(format!("{label} / {count}"))
            } else {
                header.subtitle(format!("{count} / {} · {}", library.rows.len(), t(c::path)))
            };
            let cards = self.list.clone();
            header = header
                .action(
                    div()
                        .debug_selector(|| "central-facets-toggle".into())
                        .child(
                            IconButton::new("central-toggle", toggle.0, t(toggle.1))
                                .expanded(open)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.facets_open = Some(!open);
                                    cx.notify();
                                })),
                        ),
                )
                .action(presentation_toggle(
                    "central-presentation",
                    self.view.presentation,
                    move |p, _, cx| cards.update(cx, |list, cx| list.set_presentation(p, cx)),
                ));
        }
        if self.library.is_some() {
            use c::addSkillLauncher as add;
            let intents = self.intents.clone();
            let page = cx.weak_entity();
            let local = self.target.read(cx).state().active().kind == TargetKind::Local;
            let items = vec![
                MenuItem::new("add-github", t(add::github), move |_, cx| {
                    intents.update(cx, |i, cx| i.open_launcher(cx))
                }),
                MenuItem::new("add-zip", t(add::localZip), move |w, cx| {
                    page.update(cx, |p, cx| {
                        p.transfer(
                            manage::transfer::Flow::Zip(None),
                            c::localArchiveWizard::title,
                            w,
                            cx,
                        )
                    })
                    .ok();
                })
                .disabled(!local || self.central.read(cx).mutating())
                .detail(t(if local {
                    add::localZipDesc
                } else {
                    add::localZipRemoteDisabled
                })),
            ];
            header = header
                .action(
                    div()
                        .debug_selector(|| "central-add".into())
                        .child(primary_menu("central-add", t(add::label), items)),
                )
                .action(self.more(cx));
        }
        header.action(
            div().debug_selector(|| "central-refresh".into()).child(
                IconButton::new(
                    "central-refresh",
                    IconName::RefreshCw,
                    t(keys::common::refresh),
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.command(CentralCommand::Refresh, window, cx)
                })),
            ),
        )
    }

    fn more(&self, cx: &Context<Self>) -> impl IntoElement {
        let page = cx.weak_entity();
        let tasks = MenuItem::new("task-center", t(c::taskCenterMenuItem), move |w, cx| {
            page.update(cx, |this, cx| this.tasks(w, cx)).ok();
        });
        let updates = self.update_items(cx);
        let page = cx.weak_entity();
        let tags = MenuItem::new("categories", t(c::bulkBarOpenCategorize), move |w, cx| {
            page.update(cx, |p, cx| p.categorize(None, w, cx)).ok();
        });
        let page = cx.weak_entity();
        let bundle = MenuItem::new("portability", t(c::portabilityOpen), move |w, cx| {
            page.update(cx, |p, cx| p.portability(w, cx)).ok();
        })
        .disabled(self.central.read(cx).mutating());
        let page = cx.weak_entity();
        let location = MenuItem::new(
            "location",
            t(c::storeLocation::changeButton),
            move |w, cx| {
                page.update(cx, |p, cx| {
                    p.transfer(
                        manage::transfer::Flow::Location(None),
                        c::storeLocation::title,
                        w,
                        cx,
                    )
                })
                .ok();
            },
        )
        .disabled(
            self.target.read(cx).state().active().kind != TargetKind::Local
                || self.central.read(cx).mutating(),
        );
        let page = cx.weak_entity();
        let clear = MenuItem::new("clear-library", t(c::clearAll::menuItem), move |w, cx| {
            page.update(cx, |this, cx| this.preview_clear(w, cx)).ok();
        })
        .danger(true)
        .disabled(self.central.read(cx).mutating());
        let active = self
            .central
            .read(cx)
            .tasks()
            .jobs()
            .filter(|(_, j)| j.status.active())
            .count();
        let label = if active > 0 {
            t_with(c::taskCenterRunningChip, &[("count", &active.to_string())])
        } else {
            t(c::toolbarMore)
        };
        div().debug_selector(|| "central-more".into()).child(menu(
            "central-more",
            label,
            std::iter::once(tasks)
                .chain(updates)
                .chain([location, bundle, tags, clear])
                .collect(),
        ))
    }

    fn sort_menu(&self, cx: &Context<Self>) -> impl IntoElement {
        let mut items = vec![];
        let labels = [
            c::sortByName,
            c::sortByCreatedAt,
            c::sortByUpdatedAt,
            c::sortByInstalledPlatformCount,
        ];
        for (field, label) in Sort::ALL.into_iter().zip(labels) {
            let page = cx.entity().downgrade();
            items.push(
                MenuItem::new(field.slug(), t(label), move |_, cx| {
                    page.update(cx, |this, cx| {
                        this.view.sort = field;
                        this.project(false, cx);
                    })
                    .ok();
                })
                .checked(field == self.view.sort),
            );
        }
        for (desc, label) in [(false, c::sortAscending), (true, c::sortDescending)] {
            let page = cx.entity().downgrade();
            items.push(
                MenuItem::new(if desc { "desc" } else { "asc" }, t(label), move |_, cx| {
                    page.update(cx, |this, cx| {
                        this.view.descending = desc;
                        this.project(false, cx);
                    })
                    .ok();
                })
                .checked(self.view.descending == desc),
            );
        }
        menu("central-sort", t(c::toolbarSort), items)
    }

    fn group_menu(&self, cx: &Context<Self>) -> impl IntoElement {
        let items = GroupByMode::ALL
            .into_iter()
            .map(|mode| {
                let page = cx.entity().downgrade();
                MenuItem::new(mode.slug(), t(mode.label_key()), move |window, cx| {
                    page.update(cx, |this, cx| {
                        this.command(CentralCommand::GroupBy(mode), window, cx)
                    })
                    .ok();
                })
                .checked(mode == self.view.group)
            })
            .collect();
        let label = if self.view.group == GroupByMode::None {
            v::groupByLabel
        } else {
            self.view.group.label_key()
        };
        menu("central-group", t(label), items)
    }

    fn installed_menu(&self, library: &Library, cx: &Context<Self>) -> impl IntoElement {
        let model = self.platforms.read(cx);
        let platforms = sidebar_targets(model.agents(), model.visibility(), model.counts(), false);
        let installed = library
            .rows
            .iter()
            .filter(|row| !row.installed.is_empty())
            .count();
        let count = installed.to_string();
        let choices = [
            (Installed::All, t(c::toolbarViewInstalledAll)),
            (
                Installed::Any,
                t_with(c::installedSkillsFilterAny, &[("count", &count)]),
            ),
        ];
        let mut label = t(c::installedSkillsFilterLabel);
        let items = choices
            .into_iter()
            .chain(platforms.into_iter().map(|target| {
                (
                    Installed::Platform(target.id),
                    target
                        .name
                        .map(Into::into)
                        .unwrap_or_else(|| t(keys::platformTargets::universalShortLabel)),
                )
            }))
            .enumerate()
            .map(|(index, (choice, name))| {
                let page = cx.entity().downgrade();
                let checked = self.view.installed == choice;
                if checked && choice != Installed::All {
                    label = name.clone();
                }
                MenuItem::new(("installed", index), name, move |window, cx| {
                    page.update(cx, |this, cx| {
                        let mut view = this.view.clone();
                        view.installed = choice.clone();
                        this.apply(view, window, cx);
                    })
                    .ok();
                })
                .checked(checked)
            })
            .collect();
        menu("central-installed", label, items)
    }

    pub(super) fn toolbar(&self, lib: &Library, cx: &Context<Self>) -> impl IntoElement {
        let query = Query::parse(&self.view.q);
        let source = query.filters.iter().find_map(|filter| match filter {
            (false, Predicate::Source(source)) => Some(source.as_str()),
            _ => None,
        });
        let sources = [None, Some("local"), Some("github"), Some("manual")];
        let active = sources.iter().position(|key| *key == source).unwrap_or(0);
        let selector = ui::Segmented::new("central-source", t(c::topFilterSourceLabel))
            .items(
                [
                    c::topFilterSourceAll,
                    c::topFilterSourceLocal,
                    c::topFilterSourceGit,
                    c::topFilterSourceManual,
                ]
                .map(t),
            )
            .selected(active);
        let page = cx.entity().downgrade();
        let selector = selector.on_change(move |index, window, cx| {
            page.update(cx, |this, cx| {
                this.view.set_source(sources[index]);
                this.sync_field(window, cx);
                this.project(false, cx);
            })
            .ok();
        });
        let mut tags = lib
            .tags
            .iter()
            .filter(|tag| {
                central::visible_tag(tag, &self.results.counts) || self.view.tags.contains(&tag.id)
            })
            .collect::<Vec<_>>();
        tags.sort_by_cached_key(|t| t.name.to_lowercase());
        let mut filters = div()
            .flex()
            .items_center()
            .gap(spacing::SM)
            .px(spacing::PAGE)
            .h(size::COMMAND_BAR)
            .flex_shrink_0()
            .child(selector)
            .child(
                div()
                    .id("central-tag-strip")
                    .flex()
                    .items_center()
                    .overflow_x_scroll()
                    .gap(spacing::XS)
                    .flex_1()
                    .min_w_0()
                    .children(tags.into_iter().map(|tag| {
                        let id = tag.id.clone();
                        let count = self
                            .results
                            .counts
                            .tags
                            .get(&id)
                            .copied()
                            .unwrap_or_default();
                        let button = Button::new(
                            SharedString::from(format!("filter-{id}")),
                            format!("{}  {count}", tag.name),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.view.toggle_tag(id.clone());
                            this.project(false, cx);
                        }));
                        if self.view.tags.contains(&tag.id) {
                            button.icon(IconName::Check)
                        } else {
                            button.ghost()
                        }
                    })),
            );
        let filtered = !self.view.q.is_empty()
            || self.view.repo.is_some()
            || !self.view.tags.is_empty()
            || self.view.installed != Installed::All;
        if self.view.installed != Installed::All {
            filters = filters.child(
                Button::new(
                    "central-select-results",
                    t_with(
                        c::installedSkillsFilterSelectResults,
                        &[("count", &self.results.matches.len().to_string())],
                    ),
                )
                .disabled(self.projecting.is_some() || self.results.matches.is_empty())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.list.update(cx, |list, cx| list.select_all(cx))
                })),
            );
        }
        if filtered {
            filters = filters.child(
                Button::new("central-clear-filters", t(v::selectionClear))
                    .ghost()
                    .on_click(cx.listener(|this, _, window, cx| this.clear(window, cx))),
            );
        }
        let search = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(spacing::XS)
            .w_full()
            .min_w_0()
            .child(
                div()
                    .flex_1()
                    .min_w(size::SELECT_MIN_W)
                    .debug_selector(|| "central-search".into())
                    .child(ui::search_input("central-query", &self.input)),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .debug_selector(|| "central-installed-menu".into())
                    .child(self.installed_menu(lib, cx)),
            )
            .child(self.sort_menu(cx))
            .child(self.group_menu(cx));
        let page_updates = cx.weak_entity();
        let updates_disabled = self.central.read(cx).mutating() || self.projecting.is_some();
        let command_bar = ui::CommandBar::new("central-commands")
            .leading(search)
            .item(
                ui::CommandItem::new(
                    "updates",
                    t(c::updateCenter::openButton),
                    IconName::ArrowDown,
                    move |w, cx| {
                        page_updates
                            .update(cx, |p, cx| p.updates(false, w, cx))
                            .ok();
                    },
                )
                .disabled(updates_disabled),
            );
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .border_b_1()
            .border_color(theme::tokens(cx).divider)
            .child(command_bar)
            .child(filters)
            .children((!self.results.invalid.is_empty()).then(|| {
                div()
                    .text_role(TextRole::Meta)
                    .px(spacing::PAGE)
                    .text_color(theme::tokens(cx).danger)
                    .child(t_with(
                        v::searchInvalidTokens,
                        &[("tokens", &self.results.invalid.join(" "))],
                    ))
            }))
    }
}

fn menu(id: &'static str, label: SharedString, items: Vec<MenuItem>) -> impl IntoElement {
    Menu::new(
        id,
        Button::new(SharedString::from(format!("{id}-trigger")), label.clone())
            .ghost()
            .trailing_icon(IconName::ChevronDown),
        items,
    )
    .label(label)
}

fn primary_menu(id: &'static str, label: SharedString, items: Vec<MenuItem>) -> impl IntoElement {
    Menu::new(
        id,
        Button::new(SharedString::from(format!("{id}-trigger")), label.clone())
            .primary()
            .icon(IconName::Plus)
            .trailing_icon(IconName::ChevronDown),
        items,
    )
    .label(label)
}
