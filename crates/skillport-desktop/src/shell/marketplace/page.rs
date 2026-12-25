use super::*;
use crate::{
    models::settings::{ListPage, SettingsModel},
    ui::skill_card::*,
    views::marketplace::{catalog, registry_repo, Entry, Origin},
};
use k::catalog as labels;

const TAGS: [(&str, i18n::Key); 10] = [
    ("frontend", labels::frontend),
    ("backend", labels::backend),
    ("ecommerce", labels::ecommerce),
    ("app", labels::app),
    ("devops", labels::devops),
    ("ai-ml", labels::ai),
    ("database", labels::database),
    ("security", labels::security),
    ("testing", labels::testing),
    ("docs", labels::docs),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Recommended,
    Official,
    Community,
}

pub(super) struct Page {
    shared: Shared,
    list: Entity<CardList<MarketplaceCard>>,
    search: Entity<InputState>,
    publisher: Entity<InputState>,
    query: Entity<InputState>,
    tab: Tab,
    tag: usize,
    repo: Option<String>,
    entries: Vec<Entry>,
    repositories: Vec<(String, String, usize)>,
    rows: ui::FixedRows,
}

impl Page {
    pub(super) fn new(shared: Shared, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = SettingsModel::global(cx);
        let presentation = settings.read(cx).presentation(ListPage::Marketplace);
        let list = cx.new(|cx| CardList::new("market-cards", presentation, cx));
        let search = ui::input_state(t(k::searchPlaceholder), w, cx);
        let publisher = ui::input_state(t(k::publisherSearchPlaceholder), w, cx);
        let query = ui::input_state(t(k::skillsShSearchPlaceholder), w, cx);
        cx.subscribe(&query, |p, _, e, cx| {
            if matches!(e, InputEvent::PressEnter { .. }) {
                p.search(cx)
            }
        })
        .detach();
        cx.observe(&shared.central, |_, _, cx| cx.notify()).detach();
        for f in [&search, &publisher] {
            cx.subscribe(f, |p, _, e, cx| {
                if matches!(e, InputEvent::Change) {
                    p.refresh(cx);
                }
            })
            .detach();
        }
        cx.subscribe_in(
            &list,
            w,
            |page, _, event: &CardListEvent<MarketplaceAction>, w, cx| {
                if let CardListEvent::Action { key, action } = event {
                    if let Some(entry) = page
                        .entries
                        .iter()
                        .find(|s| s.key() == key.as_ref())
                        .cloned()
                    {
                        match action {
                            MarketplaceAction::Detail => {
                                detail::open(page.shared.clone(), entry, w, cx)
                            }
                            MarketplaceAction::Install => {
                                detail::install(&page.shared, entry, w, cx)
                            }
                        }
                    }
                }
                if let CardListEvent::PresentationChanged(mode) = event {
                    SettingsModel::global(cx).update(cx, |s, cx| {
                        s.set_presentation(ListPage::Marketplace, *mode, cx)
                    });
                    cx.notify();
                }
            },
        )
        .detach();
        cx.observe(&settings, |p, settings, cx| {
            let view = settings.read(cx).presentation(ListPage::Marketplace);
            p.list
                .update(cx, |list, cx| list.show_presentation(view, cx));
            p.refresh(cx);
        })
        .detach();
        cx.observe(&shared.model, |p, _, cx| p.refresh(cx)).detach();
        shared.model.update(cx, |m, cx| m.registries(cx));
        let mut p = Self {
            shared,
            list,
            search,
            publisher,
            query,
            tab: Tab::Recommended,
            tag: 0,
            repo: None,
            entries: vec![],
            repositories: vec![],
            rows: ui::FixedRows::new(size::LIST_ROW),
        };
        p.refresh(cx);
        p
    }
    fn search(&self, cx: &mut Context<Self>) {
        let query = self.query.read(cx).value().to_string();
        self.shared.model.update(cx, |m, cx| m.search(query, cx));
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let model = self.shared.model.read(cx);
        let mut loading = false;
        self.entries = match self.tab {
            Tab::Recommended => catalog()
                .recommended(
                    &self.search.read(cx).value(),
                    self.tag.checked_sub(1).map(|i| TAGS[i].0),
                )
                .into_iter()
                .map(Entry::from)
                .collect(),
            Tab::Community => {
                loading = model.community.loading;
                model
                    .community
                    .results
                    .as_ref()
                    .and_then(|r| r.as_ref().ok())
                    .cloned()
                    .unwrap_or_default()
            }
            Tab::Official => {
                if let Some(repo) = &self.repo {
                    loading = model.directory.loading(repo);
                    model.directory.cache.get(repo).cloned().unwrap_or_default()
                } else {
                    let query = self.publisher.read(cx).value();
                    self.repositories = catalog()
                        .publishers(&query)
                        .into_iter()
                        .flat_map(|p| {
                            p.repos
                                .iter()
                                .map(move |r| (p.name.clone(), r.full_name.clone(), r.skill_count))
                        })
                        .collect();
                    let query = query.trim().to_lowercase();
                    for registry in &model.registries {
                        if registry.is_enabled {
                            if let Some(repo) = registry_repo(&registry.url) {
                                if !self
                                    .repositories
                                    .iter()
                                    .any(|(_, key, _)| key.eq_ignore_ascii_case(&repo))
                                    && (registry.name.to_lowercase().contains(&query)
                                        || repo.to_lowercase().contains(&query))
                                {
                                    self.repositories
                                        .insert(0, (registry.name.clone(), repo, 0));
                                }
                            }
                        }
                    }
                    vec![]
                }
            }
        };
        let cards = self
            .entries
            .iter()
            .map(|s| {
                let mut card = MarketplaceCard::new(
                    CardCore::new(s.key(), s.name.clone()).description(s.description.clone()),
                );
                card.publisher = Some(s.publisher.clone().into());
                let installed = s.installed || model.community.installed.contains_key(&s.key());
                card.installable = !installed
                    && !model.community.installing.contains(&s.key())
                    && !matches!(s.origin, Origin::Recommended);
                card.tags = s
                    .tags
                    .iter()
                    .filter_map(|tag| {
                        TAGS.iter()
                            .find(|(id, _)| id == tag)
                            .map(|(_, key)| t(*key))
                    })
                    .collect();
                if installed {
                    card.tags.push(t(k::installed));
                }
                card
            })
            .collect();
        self.list.update(cx, |l, cx| {
            l.set_cards(cards, cx);
            l.set_loading(loading && l.is_empty(), cx);
        });
        cx.notify();
    }
    fn choose(&mut self, repo: String, force: bool, cx: &mut Context<Self>) {
        self.repo = Some(repo.clone());
        self.shared
            .model
            .update(cx, |m, cx| m.browse(repo, force, cx));
        self.refresh(cx);
    }
    fn directory(&mut self, cx: &Context<Self>) -> Div {
        let sizes = self.rows.sizes(self.repositories.len());
        div().flex_1().min_h_0().px(spacing::PAGE).child(
            ui::virtual_list(cx.entity(), "publishers", sizes, |p, range, _, cx| {
                range
                    .filter_map(|i| {
                        let (publisher, repo, count) = p.repositories.get(i)?.clone();
                        let label = repo.clone();
                        let button = Button::new(("browse", i), t(k::browseRepoSkills))
                            .ghost()
                            .on_click(
                                cx.listener(move |p, _, _, cx| p.choose(repo.clone(), false, cx)),
                            );
                        Some(
                            row()
                                .h(size::LIST_ROW)
                                .border_b_1()
                                .border_color(theme::tokens(cx).divider)
                                .child(
                                    div()
                                        .w(size::SELECT_MIN_W)
                                        .truncate()
                                        .semibold()
                                        .child(publisher),
                                )
                                .child(div().flex_1().truncate().child(label))
                                .child(
                                    note(
                                        t_with(k::repoSkillCount, &[("count", &count.to_string())]),
                                        cx,
                                    )
                                    .flex_shrink_0(),
                                )
                                .child(
                                    div()
                                        .debug_selector(move || format!("market-repo-{i}"))
                                        .child(button),
                                ),
                        )
                    })
                    .collect()
            })
            .size_full(),
        )
    }
    fn toolbar(&self, cx: &Context<Self>) -> Div {
        let mut bar = row().mx(spacing::PAGE).mb(spacing::MD).flex_wrap();
        for (id, label, tab) in [
            ("market-recommended", labels::recommended, Tab::Recommended),
            ("market-official", labels::official, Tab::Official),
            ("market-community", labels::community, Tab::Community),
        ] {
            let b = Button::new(id, t(label)).on_click(cx.listener(move |p, _, _, cx| {
                p.tab = tab;
                p.repo = None;
                p.refresh(cx);
            }));
            bar = bar.child(tagged(
                id,
                if self.tab == tab {
                    b.primary()
                } else {
                    b.ghost()
                },
            ));
        }
        if let Some(repo) = &self.repo {
            let repo = repo.clone();
            return bar
                .child(tagged(
                    "market-back",
                    Button::new("back", t(k::backToPublishers)).on_click(cx.listener(
                        |p, _, _, cx| {
                            p.repo = None;
                            p.refresh(cx)
                        },
                    )),
                ))
                .child(div().flex_1().truncate().child(repo.clone()))
                .child(tagged(
                    "market-refresh",
                    Button::new("refresh", t(k::repoPreviewRefresh))
                        .disabled(self.shared.model.read(cx).directory.loading(&repo))
                        .on_click(cx.listener(move |p, _, _, cx| p.choose(repo.clone(), true, cx))),
                ));
        }
        if self.tab == Tab::Community {
            return bar
                .child(
                    tagged(
                        "market-community-query",
                        ui::search_input("market-sh", &self.query),
                    )
                    .min_w(size::SELECT_MIN_W)
                    .flex_1(),
                )
                .child(
                    Button::new("submit", t(k::skillsShSearchButton))
                        .on_click(cx.listener(|p, _, _, cx| p.search(cx))),
                );
        }
        if self.tab == Tab::Recommended {
            let p = cx.weak_entity();
            let select = ui::Select::new("categories", t(labels::category))
                .options(std::iter::once(t(labels::all)).chain(TAGS.iter().map(|(_, key)| t(*key))))
                .selected(Some(self.tag))
                .on_change(move |i, _, cx| {
                    let _ = p.update(cx, |p, cx| {
                        p.tag = i;
                        p.refresh(cx);
                    });
                });
            bar = bar.child(select);
        }
        let field = if self.tab == Tab::Recommended {
            &self.search
        } else {
            &self.publisher
        };
        bar.child(
            div()
                .min_w(size::SELECT_MIN_W)
                .flex_1()
                .child(ui::search_input("market-search", field)),
        )
    }
}
impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let intents = self.shared.intents.clone();
        let list = self.list.clone();
        let header = ui::PageHeader::new("market-header", t(k::title))
            .action(presentation_toggle(
                "market-display",
                list.read(cx).presentation(),
                move |mode, _, cx| list.update(cx, |l, cx| l.set_presentation(mode, cx)),
            ))
            .action(tagged(
                "market-import",
                Button::new("import", t(k::githubImportCta))
                    .icon(ui::IconName::Plus)
                    .on_click(move |_, _, cx| intents.update(cx, |m, cx| m.open_launcher(cx))),
            ));
        let mut root = div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(self.toolbar(cx));
        let m = self.shared.model.read(cx);
        if let Some(error) = self
            .repo
            .as_ref()
            .and_then(|repo| m.directory.errors.get(repo))
            .or(m.registry_error.as_ref())
        {
            root = root.child(
                row()
                    .mx(spacing::PAGE)
                    .child(format_backend_error(error))
                    .child(
                        Button::new("retry-market", t(keys::common::retry)).on_click(cx.listener(
                            |p, _, _, cx| {
                                if let Some(repo) = p.repo.clone() {
                                    p.choose(repo, true, cx)
                                } else {
                                    p.shared.model.update(cx, |m, cx| m.registries(cx));
                                }
                            },
                        )),
                    ),
            );
        }
        if let Some(id) = &m.community.latest {
            root = root.child(
                row()
                    .mx(spacing::PAGE)
                    .mb(spacing::MD)
                    .child(t(k::skillsShCentralImportSuccess))
                    .child(self.shared.setup(vec![id.clone()], cx)),
            );
        }
        if self.tab == Tab::Community && !m.community.loading && self.entries.is_empty() {
            let reason = match &m.community.results {
                None => t(k::skillsShSearchPrompt),
                Some(Ok(_)) => t(k::skillsShSearchEmpty),
                Some(Err(e)) => format_backend_error(e),
            };
            let mut empty = ui::EmptyState::new("community-empty", reason);
            if matches!(m.community.results, Some(Err(_))) {
                empty = empty.error(true).action(
                    Button::new("retry-community", t(keys::common::retry))
                        .on_click(cx.listener(|p, _, _, cx| p.search(cx))),
                );
            }
            return root.child(empty);
        }
        let directory = self.tab == Tab::Official && self.repo.is_none();
        if directory && m.loading_registries {
            return root.child(ui::Spinner::new());
        }
        if directory && !self.repositories.is_empty() {
            return root.child(self.directory(cx));
        }
        if self.tab == Tab::Community && m.community.loading {
            return root.child(ui::Spinner::new());
        }
        if self.entries.is_empty() && !self.repo.as_ref().is_some_and(|r| m.directory.loading(r)) {
            let reason = if directory {
                labels::none
            } else if self.repo.is_some() {
                k::repoPreviewEmpty
            } else {
                k::officialEmpty
            };
            return root.child(ui::EmptyState::new("market-empty", t(reason)).action(
                Button::new("reset-market", t(labels::clear)).on_click(cx.listener(
                    |p, _, w, cx| {
                        p.tag = 0;
                        p.repo = None;
                        for f in [&p.search, &p.publisher] {
                            f.update(cx, |f, cx| f.set_value(String::new(), w, cx));
                        }
                        p.refresh(cx);
                    },
                )),
            ));
        }
        root.child(
            div()
                .flex_1()
                .min_h_0()
                .px(spacing::PAGE)
                .child(self.list.clone()),
        )
    }
}
