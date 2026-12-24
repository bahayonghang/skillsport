//! Local Projects and Discover share the sidebar model. Mount on first use.
use super::{app_shell::AppShell, route::Route};
use crate::{
    i18n::{
        self,
        keys::{self, projects as k},
        t, t_with,
    },
    models::{
        central::CentralModel,
        platforms::PlatformModel,
        projects::{ProjectsModel, ProjectsPhase},
        settings::{ListPage, SettingsModel},
    },
    perf::{self, PerfPage},
    theme::{
        self,
        tokens::{size, spacing},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{
        self,
        skill_card::{
            presentation_toggle, CardCore, CardList, CardListEvent, PlatformRef, ProjectAction,
            ProjectCard, ProjectOrigin,
        },
        Button, EmptyState, IconName, InputEvent, InputState, NavIcon, NavRow, PageHeader, Toast,
    },
    views::{
        platform_targets::monogram,
        project_order::{sort_projects, ProjectSort},
        projects::{groups, Group, OTHER},
    },
};
use gpui::{
    div, AnyElement, App, AppContext as _, Context, Div, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Task, WeakEntity, Window,
};
use skillport_core::services::projects::{ProjectDto, ProjectSkillDto};
use std::{collections::HashMap, sync::Arc};

mod install;
mod manage;
fn card_key(s: &ProjectSkillDto) -> String {
    format!("{}:{}:{}", s.agent_id.len(), s.agent_id, s.skill_id)
}

#[derive(Clone)]
struct Deps {
    shell: WeakEntity<AppShell>,
    model: Entity<ProjectsModel>,
    platforms: Entity<PlatformModel>,
    central: Entity<CentralModel>,
}

pub(super) struct Slot {
    deps: Deps,
    page: Option<Entity<Page>>,
}
impl Slot {
    pub fn new(
        shell: WeakEntity<AppShell>,
        model: Entity<ProjectsModel>,
        platforms: Entity<PlatformModel>,
        central: Entity<CentralModel>,
    ) -> Self {
        Self {
            deps: Deps {
                shell,
                model,
                platforms,
                central,
            },
            page: None,
        }
    }
    pub fn render(&mut self, route: &Route, w: &mut Window, cx: &mut App) -> AnyElement {
        let page = self
            .page
            .get_or_insert_with(|| cx.new(|cx| Page::new(self.deps.clone(), w, cx)));
        let id = match route {
            Route::Project(id) => Some(id.clone()),
            _ => None,
        };
        if page.read(cx).id != id {
            page.update(cx, |p, cx| {
                p.id = id;
                p.clear_cards(cx);
                if let Some(id) = &p.id {
                    p.deps.model.update(cx, |m, cx| m.load_skills(id, cx));
                }
                p.refresh(false, cx);
            });
        }
        page.clone().into_any_element()
    }
}
struct Page {
    deps: Deps,
    id: Option<SharedString>,
    search: Entity<InputState>,
    rows: Vec<ProjectDto>,
    sizes: ui::FixedRows,
    scroll: ui::VirtualListScrollHandle,
    task: Option<Task<()>>,
    list: Entity<CardList<ProjectCard>>,
    groups: Vec<Group>,
    selected: HashMap<String, String>,
    data: Option<Arc<[ProjectSkillDto]>>,
    cli_sizes: ui::FixedRows,
    cli_scroll: ui::VirtualListScrollHandle,
}

fn label(g: &Group) -> SharedString {
    g.name.clone().map(Into::into).unwrap_or_else(|| {
        t(if g.id == OTHER {
            k::otherPlatforms
        } else {
            keys::platformTargets::universalShortLabel
        })
    })
}
fn native(path: &str) -> String {
    if cfg!(windows) {
        path.replace('/', "\\")
    } else {
        path.to_owned()
    }
}
fn meta(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Meta)
        .text_color(theme::tokens(cx).muted)
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(text.into())
}
fn row() -> Div {
    div().flex().items_center().gap(spacing::SM).min_w_0()
}

impl Page {
    fn new(deps: Deps, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = SettingsModel::global(cx);
        let presentation = super::pages::presentation(PerfPage::Project, cx);
        let list = cx.new(|cx| {
            CardList::new("project-skills", presentation, cx)
                .perf_hooks(perf::measures(PerfPage::Project))
        });
        let search = ui::input_state(t(k::searchPlaceholder), w, cx);
        cx.subscribe(&search, |p, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                p.refresh(true, cx);
            }
        })
        .detach();
        cx.observe_in(&settings, w, |p, _, w, cx| {
            let view = super::pages::presentation(PerfPage::Project, cx);
            p.list
                .update(cx, |list, cx| list.show_presentation(view, cx));
            p.search.update(cx, |s, cx| {
                s.set_placeholder(t(k::searchPlaceholder), w, cx)
            });
            p.refresh(false, cx);
        })
        .detach();
        cx.subscribe_in(
            &list,
            w,
            |p, _, event: &CardListEvent<ProjectAction>, w, cx| {
                if let CardListEvent::Action {
                    key,
                    action: ProjectAction::Uninstall,
                } = event
                {
                    p.uninstall(key, w, cx);
                }
                if let CardListEvent::PresentationChanged(mode) = event {
                    SettingsModel::global(cx)
                        .update(cx, |m, cx| m.set_presentation(ListPage::Project, *mode, cx));
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe(
            &deps.model,
            |p, model, _: &crate::models::projects::Listed, cx| {
                if let Some(id) = &p.id {
                    model.update(cx, |m, cx| m.load_skills(id, cx));
                }
            },
        )
        .detach();
        cx.observe(&deps.model, |p, model, cx| {
            if !model.read(cx).local {
                p.rows.clear();
                p.selected.clear();
                p.clear_cards(cx);
            }
            p.refresh(false, cx);
        })
        .detach();
        cx.observe(&deps.platforms, |p, _, cx| p.refresh(false, cx))
            .detach();
        let mut page = Self {
            deps,
            id: None,
            search,
            rows: vec![],
            sizes: ui::FixedRows::new(size::LIST_ROW),
            scroll: ui::VirtualListScrollHandle::new(),
            task: None,
            list,
            groups: vec![],
            selected: HashMap::new(),
            data: None,
            cli_sizes: ui::FixedRows::new(size::LIST_ROW),
            cli_scroll: ui::VirtualListScrollHandle::new(),
        };
        page.refresh(false, cx);
        page
    }
    fn clear_cards(&mut self, cx: &mut Context<Self>) {
        self.groups.clear();
        self.data = None;
        self.list.update(cx, |list, cx| list.set_cards(vec![], cx));
    }
    fn refresh(&mut self, debounce: bool, cx: &mut Context<Self>) {
        self.task = None;
        cx.notify();
        let m = self.deps.model.read(cx);
        if !m.local {
            return;
        }
        if let Some(id) = &self.id {
            let Some(skills) = m.skills(id).cloned() else {
                return;
            };
            let platforms = self.deps.platforms.read(cx);
            let agents = platforms.agents().to_vec();
            let visibility = platforms.visibility();
            let work = cx.background_spawn(async move {
                let groups = groups(&agents, visibility, &skills);
                (skills, groups)
            });
            self.task = Some(cx.spawn(async move |this, cx| {
                let (skills, groups) = work.await;
                this.update(cx, |p, cx| {
                    p.data = Some(skills);
                    p.groups = groups;
                    p.show_cli(cx);
                })
                .ok();
            }));
        } else {
            let projects = m.projects().to_vec();
            let q = self.search.read(cx).value().trim().to_lowercase();
            let timer = debounce.then(|| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(25))
            });
            let work = cx.background_spawn(async move {
                if let Some(t) = timer {
                    t.await;
                }
                let mut rows = sort_projects(&projects, ProjectSort::Name);
                if !q.is_empty() {
                    rows.retain(|p| {
                        p.name.to_lowercase().contains(&q) || p.path.to_lowercase().contains(&q)
                    });
                }
                rows
            });
            self.task = Some(cx.spawn(async move |this, cx| {
                let rows = work.await;
                this.update(cx, |p, cx| {
                    p.rows = rows;
                    if debounce {
                        p.scroll = ui::VirtualListScrollHandle::new();
                    }
                    p.task = None;
                    cx.notify();
                })
                .ok();
            }));
        }
    }
    fn current(&self) -> Option<&Group> {
        let choice = self.selected.get(self.id.as_ref()?.as_ref());
        self.groups
            .iter()
            .find(|g| choice == Some(&g.id))
            .or(self.groups.first())
    }
    fn show_cli(&mut self, cx: &mut Context<Self>) {
        let Some(data) = self.data.clone() else {
            return;
        };
        let Some(group) = self.current() else {
            return;
        };
        let name = label(group);
        let id = group.id.clone();
        let indices = group.rows.clone();
        self.selected
            .insert(self.id.as_ref().unwrap().to_string(), id);
        let summaries = self
            .deps
            .model
            .read(cx)
            .summaries(self.id.as_ref().unwrap());
        let prepare = cx.background_spawn(async move {
            indices
                .iter()
                .map(|&i| {
                    let s = &data[i];
                    let mut card = CardCore::new(card_key(s), s.name.clone());
                    card.description = s.description.clone().map(Into::into);
                    if s.source_origin == "central" {
                        card.ai_summary = summaries.get(&s.skill_id).cloned().map(Into::into);
                    }
                    ProjectCard::new(
                        card,
                        PlatformRef::new(s.agent_id.clone(), name.clone()),
                        if s.source_origin == "central" {
                            ProjectOrigin::Central
                        } else {
                            ProjectOrigin::Project
                        },
                    )
                })
                .collect::<Vec<_>>()
        });
        self.task = Some(cx.spawn(async move |this, cx| {
            let cards = prepare.await;
            this.update(cx, |p, cx| {
                p.list.update(cx, |l, cx| l.set_cards(cards, cx));
                p.task = None;
                cx.notify();
            })
            .ok();
        }));
    }
    fn go(&self, route: Route, cx: &mut App) {
        self.deps
            .shell
            .update(cx, |shell, cx| shell.navigate(route, cx))
            .ok();
    }
    fn project_row(&self, index: usize, cx: &Context<Self>) -> AnyElement {
        let p = &self.rows[index];
        let m = self.deps.model.read(cx);
        let scanning = m.is_scanning(&p.id);
        let id = p.id.clone();
        let pin = id.clone();
        let pinned = p.pinned;
        let count = if scanning {
            t(k::scanning)
        } else {
            t_with(
                k::platformSkillCount,
                &[("count", &p.skill_count.to_string())],
            )
        };
        let open = format!("projects-open-{id}");
        let toggle = format!("projects-pin-{pin}");
        row()
            .w_full()
            .h(size::LIST_ROW)
            .px(spacing::LG)
            .border_b_1()
            .border_color(theme::tokens(cx).divider)
            .child(
                div()
                    .debug_selector(move || open.clone())
                    .w(size::MENU_MIN_W)
                    .min_w_0()
                    .child(
                        Button::new(("open-project", index), p.name.clone())
                            .icon(IconName::Folder)
                            .full_width()
                            .ghost()
                            .on_click(cx.listener(move |page, _, _, cx| {
                                page.go(Route::Project(id.clone().into()), cx)
                            })),
                    ),
            )
            .child(div().flex_1().min_w_0().child(ui::with_tooltip(
                ("project-path", index),
                native(&p.path).into(),
                meta(native(&p.path), cx),
            )))
            .child(meta(count, cx).flex_shrink_0())
            .child(
                div()
                    .debug_selector(move || toggle.clone())
                    .w(size::LIST_ROW * 2.)
                    .child(
                        Button::new(
                            ("pin", index),
                            t(if pinned { k::menuUnpin } else { k::menuPin }),
                        )
                        .ghost()
                        .disabled(m.pinning(&pin))
                        .full_width()
                        .on_click(cx.listener(move |page, _, _, cx| {
                            page.deps
                                .model
                                .update(cx, |m, cx| m.set_pinned(&pin, !pinned, cx))
                        })),
                    ),
            )
            .into_any_element()
    }
    fn overview(&mut self, cx: &Context<Self>) -> Div {
        let mut header = PageHeader::new("projects-title", t(k::title)).subtitle(t_with(
            k::foundSummary,
            &[("count", &self.rows.len().to_string())],
        ));
        if !self.deps.model.read(cx).projects().is_empty() {
            header = header.action(self.add_button(cx));
        }
        let root = div().size_full().flex().flex_col().child(header);
        let model = self.deps.model.read(cx);
        if model.projects().is_empty() {
            return root.child(
                EmptyState::new("projects-empty", t(k::emptyTitle))
                    .description(t(k::emptyHint))
                    .action(self.add_button(cx)),
            );
        }
        let root = root.child(row().px(spacing::PAGE).py(spacing::SM).child(
            div().w(size::DETAIL_ASIDE).child(
                ui::search_input("projects-query", &self.search).label(t(k::searchPlaceholder)),
            ),
        ));
        if self.rows.is_empty() {
            if self.task.is_some() {
                return root.child(ui::skeleton_rows("projects-search", 3, size::LIST_ROW));
            }
            return root.child(
                EmptyState::new(
                    "projects-no-results",
                    t_with(k::noMatch, &[("query", &self.search.read(cx).value())]),
                )
                .action(Button::new("clear", t(k::clearSearch)).on_click(
                    cx.listener(|p, _, w, cx| p.search.update(cx, |s, cx| s.set_value("", w, cx))),
                )),
            );
        }
        root.child(
            div().flex_1().min_h_0().child(
                ui::virtual_list(
                    cx.entity(),
                    "projects-list",
                    self.sizes.sizes(self.rows.len()),
                    |p, range, _, cx| range.map(|i| p.project_row(i, cx)).collect(),
                )
                .track_scroll(&self.scroll)
                .size_full(),
            ),
        )
    }
}

impl Page {
    fn cli(&self, i: usize, cx: &Context<Self>) -> AnyElement {
        let g = &self.groups[i];
        let name = label(g);
        let key = g.id.clone();
        let id = SharedString::from(format!("project-cli-{key}"));
        let selected = self.current().is_some_and(|current| current.id == key);
        div()
            .w_full()
            .h(size::LIST_ROW)
            .child(
                NavRow::new(
                    id.clone(),
                    name.clone(),
                    NavIcon::Monogram(monogram(&name).into()),
                )
                .automation_id(id)
                .count(Some(g.rows.len()))
                .selected(selected)
                .on_click(cx.listener(move |page, _, _, cx| {
                    if let Some(id) = &page.id {
                        page.selected.insert(id.to_string(), key.clone());
                        page.show_cli(cx);
                    }
                })),
            )
            .into_any_element()
    }
    fn detail(&mut self, id: &str, cx: &Context<Self>) -> Div {
        let model = self.deps.model.read(cx);
        let root = div().flex().flex_col().size_full();
        let back = || {
            div().debug_selector(|| "project-back".into()).child(
                Button::new("back", t(k::title))
                    .icon(IconName::ArrowLeft)
                    .ghost()
                    .on_click(cx.listener(|p, _, _, cx| p.go(Route::Projects, cx))),
            )
        };
        let Some(project) = model.projects().iter().find(|p| p.id == id) else {
            return root
                .child(EmptyState::new("project-missing", t(k::noSelection)).action(back()));
        };
        let scanning = model.is_scanning(id);
        let list = self.list.clone();
        let root = root.child(
            PageHeader::new("project-name", project.name.clone())
                .stacked_subtitle(native(&project.path))
                .action(back())
                .action(presentation_toggle(
                    "project-presentation",
                    list.read(cx).presentation(),
                    move |mode, _, cx| list.update(cx, |l, cx| l.set_presentation(mode, cx)),
                )),
        );
        let root = root.child(
            row()
                .px(spacing::LG)
                .h(size::COMMAND_BAR)
                .child(self.management(project, cx))
                .child(div().flex_1())
                .child(self.install_button(project, cx))
                .child(
                    div().debug_selector(|| "project-rescan".into()).child(
                        Button::new("rescan", t(if scanning { k::scanning } else { k::rescan }))
                            .icon(IconName::RefreshCw)
                            .disabled(scanning || model.busy())
                            .on_click(cx.listener(|p, _, _, cx| {
                                if let Some(id) = &p.id {
                                    p.deps.model.update(cx, |m, cx| m.rescan(id, cx));
                                }
                            })),
                    ),
                ),
        );
        if let Some(e) = model.read_errors.get(id) {
            return root.child(
                EmptyState::new("project-read-error", i18n::format_backend_error(e))
                    .error(true)
                    .action(
                        Button::new("retry", t(keys::common::refresh)).on_click(cx.listener(
                            |p, _, _, cx| {
                                if let Some(id) = &p.id {
                                    p.deps.model.update(cx, |m, cx| m.load_skills(id, cx));
                                }
                            },
                        )),
                    ),
            );
        }
        let Some(data) = &self.data else {
            return root.child(ui::skeleton_rows("project-loading", 5, size::LIST_ROW));
        };
        let sidebar = div()
            .w(size::SIDEBAR_MIN_W)
            .flex_shrink_0()
            .h_full()
            .px(spacing::SM)
            .py(spacing::XS)
            .border_r_1()
            .border_color(theme::tokens(cx).divider)
            .child(
                ui::virtual_list(
                    cx.entity(),
                    "project-clis",
                    self.cli_sizes.sizes(self.groups.len()),
                    |p, range, _, cx| range.map(|i| p.cli(i, cx)).collect(),
                )
                .track_scroll(&self.cli_scroll)
                .size_full(),
            );
        let mut content = div().flex_1().min_w_0().h_full();
        if self.current().is_none_or(|g| g.rows.is_empty()) {
            let reason = if scanning {
                t(k::scanning)
            } else if data.is_empty() {
                t(k::noSkills)
            } else {
                t_with(
                    k::noSkillsForCli,
                    &[(
                        "cli",
                        &self
                            .current()
                            .map(label)
                            .unwrap_or_else(|| t(k::otherPlatforms)),
                    )],
                )
            };
            content = content
                .child(EmptyState::new("project-empty", reason).description(t(k::noSkillsHint)));
        } else {
            content = content.child(self.list.clone());
        }
        root.child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(sidebar)
                .child(content),
        )
    }
}

impl Render for Page {
    fn render(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.deps.model.read(cx);
        if !m.local {
            return div()
                .size_full()
                .child(EmptyState::new("project-local", t(k::localOnly)));
        }
        match m.phase() {
            ProjectsPhase::Loading => {
                div().child(ui::skeleton_rows("project-list-loading", 6, size::LIST_ROW))
            }
            ProjectsPhase::Failed(e) => div().size_full().child(
                EmptyState::new("project-list-error", i18n::format_backend_error(e))
                    .error(true)
                    .action(Button::new("retry", t(keys::common::refresh)).on_click(
                        cx.listener(|p, _, _, cx| p.deps.model.update(cx, |m, cx| m.reload(cx))),
                    )),
            ),
            ProjectsPhase::Ready => match self.id.clone() {
                Some(id) => self.detail(&id, cx),
                None => self.overview(cx),
            },
        }
    }
}
