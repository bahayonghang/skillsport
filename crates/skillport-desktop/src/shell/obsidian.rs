//! Local vault browser. Nothing touches the registry until first navigation.
use super::{app_shell::AppShell, route::Route};
use crate::{
    i18n::{
        self,
        keys::{self, obsidian as k},
        t, t_with,
    },
    models::{
        central::CentralModel,
        detail::SkillKey,
        obsidian::{Destination, Finished, ObsidianModel, RevealFailed, Skills},
        platforms::PlatformModel,
        settings::{ListPage, SettingsModel},
        target::TargetModel,
    },
    theme::{
        self,
        tokens::{size, spacing},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{
        self,
        skill_card::{presentation_toggle, CardList, CardListEvent, VaultAction, VaultCard},
        Button, Dialog, EmptyState, IconButton, IconName, InputEvent, InputState, NavIcon, NavRow,
        PageHeader, Toast,
    },
    views::obsidian as view,
};
use gpui::{
    div, AnyElement, App, AppContext as _, Context, Div, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Task, WeakEntity, Window,
};
use std::sync::Arc;
mod panel;

#[derive(Clone)]
struct Deps {
    shell: WeakEntity<AppShell>,
    model: Entity<ObsidianModel>,
    target: Entity<TargetModel>,
    central: Entity<CentralModel>,
    platforms: Entity<PlatformModel>,
}

pub(super) struct Slot {
    deps: Deps,
    page: Option<Entity<Page>>,
}
impl Slot {
    pub fn new(
        shell: WeakEntity<AppShell>,
        model: Entity<ObsidianModel>,
        target: Entity<TargetModel>,
        central: Entity<CentralModel>,
        platforms: Entity<PlatformModel>,
    ) -> Self {
        Self {
            deps: Deps {
                shell,
                model,
                target,
                central,
                platforms,
            },
            page: None,
        }
    }
    pub fn render(&mut self, route: &Route, w: &mut Window, cx: &mut App) -> AnyElement {
        let page = self
            .page
            .get_or_insert_with(|| cx.new(|cx| Page::new(self.deps.clone(), w, cx)));
        let id = match route {
            Route::Vault(id) => Some(id.to_string()),
            _ => None,
        };
        self.deps.model.update(cx, |m, cx| m.select(id, cx));
        page.clone().into_any_element()
    }
}

struct Page {
    focus: gpui::FocusHandle,
    deps: Deps,
    input: Entity<InputState>,
    list: Entity<CardList<VaultCard>>,
    data: Option<Arc<Skills>>,
    index: Arc<std::sync::OnceLock<view::SearchIndex>>,
    work: Option<Task<()>>,
    sizes: ui::FixedRows,
    scroll: ui::VirtualListScrollHandle,
}

fn row() -> Div {
    div().flex().items_center().min_w_0().gap(spacing::SM)
}
fn path(text: String, cx: &App) -> Div {
    div()
        .text_role(TextRole::Code)
        .text_color(theme::tokens(cx).muted)
        .truncate()
        .child(text)
}

impl Page {
    fn new(deps: Deps, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = SettingsModel::global(cx);
        let presentation = settings.read(cx).presentation(ListPage::Obsidian);
        let list = cx.new(|cx| CardList::new("vault-skills", presentation, cx));
        let input = ui::input_state(t(k::searchPlaceholder), w, cx);
        cx.subscribe(&input, |p, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                p.project(true, cx)
            }
        })
        .detach();
        cx.observe_in(&settings, w, |p, settings, w, cx| {
            let view = settings.read(cx).presentation(ListPage::Obsidian);
            p.list
                .update(cx, |list, cx| list.show_presentation(view, cx));
            p.input.update(cx, |s, cx| {
                s.set_placeholder(t(k::searchPlaceholder), w, cx)
            });
            cx.notify();
        })
        .detach();
        cx.observe_in(&deps.target, w, |p, _, w, cx| p.sync_target(w, cx))
            .detach();
        cx.observe(&deps.model, |p, m, cx| {
            let data = m.read(cx).skills().cloned();
            if !matches!((&p.data,&data),(Some(a),Some(b)) if Arc::ptr_eq(a,b)) {
                p.data = data;
                p.index = Default::default();
                p.project(false, cx);
            }
            cx.notify();
        })
        .detach();
        cx.subscribe_in(
            &list,
            w,
            |p, _, event: &CardListEvent<VaultAction>, w, cx| match event {
                CardListEvent::Action { key, action } => p.action(key, *action, w, cx),
                CardListEvent::PresentationChanged(mode) => {
                    SettingsModel::global(cx).update(cx, |m, cx| {
                        m.set_presentation(ListPage::Obsidian, *mode, cx)
                    });
                    cx.notify();
                }
                _ => {}
            },
        )
        .detach();
        cx.subscribe_in(&deps.model, w, |_, _, event: &RevealFailed, w, cx| {
            let message = i18n::format_backend_error(&event.0);
            Toast::error(t_with(k::openPathError, &[("error", &message)])).push(w, cx)
        })
        .detach();
        cx.subscribe_in(&deps.model, w, |p, _, event: &Finished, w, cx| {
            p.list
                .update(cx, |l, cx| l.set_busy(event.key.clone().into(), false, cx));
            if event.succeeded > 0 {
                p.deps.platforms.update(cx, |m, cx| m.reload(cx));
                p.deps.central.update(cx, |m, cx| m.reload(cx));
            }
            if event.failures.is_empty() {
                Toast::success(t(k::importSuccess)).push(w, cx);
            } else if event.central {
                let error = i18n::format_backend_error(&event.failures[0].1);
                Toast::error(t_with(k::importError, &[("error", &error)])).push(w, cx);
            }
        })
        .detach();
        let mut page = Self {
            focus: cx.focus_handle(),
            deps,
            input,
            list,
            data: None,
            index: Default::default(),
            work: None,
            sizes: ui::FixedRows::new(size::NAV_ROW),
            scroll: ui::VirtualListScrollHandle::new(),
        };
        page.sync_target(w, cx);
        page
    }
    fn sync_target(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let state = self.deps.target.read(cx).state();
        let local = state.is_resolved()
            && state.switching().is_none()
            && state.active().kind == skillport_core::targets::TargetKind::Local
            && state.active().id == "local";
        if self.deps.model.read(cx).local == local {
            return;
        }
        self.input.update(cx, |s, cx| s.set_value("", w, cx));
        self.scroll = ui::VirtualListScrollHandle::new();
        // Finished events from the previous target are deliberately dropped.
        self.deps.model.update(cx, |m, cx| {
            self.list.update(cx, |list, cx| {
                for key in m.importing() {
                    list.set_busy(key.clone().into(), false, cx);
                }
            });
            m.set_local(local, cx);
        });
        cx.notify();
    }
    fn project(&mut self, debounce: bool, cx: &mut Context<Self>) {
        self.work = None;
        if !debounce {
            self.list.update(cx, |l, cx| l.set_cards(vec![], cx));
        }
        let Some(data) = self.data.clone() else {
            return;
        };
        let index = self.index.clone();
        let query = self.input.read(cx).value().to_string();
        let generation = debounce.then(crate::perf::search_input);
        let delay = debounce.then(|| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(5))
        });
        let task = cx.background_spawn(async move {
            if let Some(delay) = delay {
                delay.await;
            }
            index
                .get_or_init(|| view::SearchIndex::new(&data.rows, &data.summaries))
                .search(&query)
        });
        self.work = Some(cx.spawn(async move |this, cx| {
            let cards = task.await;
            this.update(cx, |p, cx| {
                p.work = None;
                p.list.update(cx, |l, cx| l.set_cards(cards, cx));
                if let Some(g) = generation {
                    crate::perf::search_results_applied(g);
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
    fn action(&mut self, key: &str, action: VaultAction, w: &mut Window, cx: &mut Context<Self>) {
        let model = self.deps.model.read(cx);
        let Some(skill) = model.row(key) else {
            return;
        };
        let busy = model.busy(key);
        match action {
            VaultAction::Detail => {
                if let Some(id) = view::central_id(skill) {
                    crate::views::detail::open_drawer(SkillKey::central(id), w, cx);
                } else {
                    self.document(skill.clone(), w, cx);
                }
            }
            VaultAction::Central if !busy => {
                // The successful import removes this action. Keep history keys
                // routed while its row is replaced by the refreshed catalog.
                self.focus.focus(w, cx);
                if self
                    .deps
                    .model
                    .update(cx, |m, cx| m.import(key, vec![Destination::Central], cx))
                {
                    self.list
                        .update(cx, |l, cx| l.set_busy(key.to_owned().into(), true, cx));
                }
            }
            VaultAction::Platform if !busy => self.install(skill.clone(), w, cx),
            VaultAction::Central | VaultAction::Platform => {}
        }
    }
    fn vault(&self, index: usize, cx: &Context<Self>) -> AnyElement {
        let model = self.deps.model.read(cx);
        let vault = &model.vaults[index];
        let shell = self.deps.shell.clone();
        let id = SharedString::from(vault.id.clone());
        let label = format!("vault-{id}");
        let entry = NavRow::new(
            ("vault-entry", index),
            vault.name.clone(),
            NavIcon::Glyph(IconName::Folder.into()),
        )
        .count(Some(vault.skill_count))
        .selected(model.selected().is_some_and(|v| v.id == vault.id))
        .on_click(move |_, _, cx| {
            shell
                .update(cx, |s, cx| s.navigate(Route::Vault(id.clone()), cx))
                .ok();
        });
        div()
            .debug_selector(move || label.clone())
            .child(ui::with_tooltip(
                ("vault-tip", index),
                vault.path.clone().into(),
                entry,
            ))
            .into_any_element()
    }
    fn refresh(&self, cx: &Context<Self>) -> Button {
        Button::new("vault-refresh", t(keys::common::refresh))
            .icon(IconName::RefreshCw)
            .disabled(self.deps.model.read(cx).loading())
            .on_click(cx.listener(|p, _, _, cx| p.deps.model.update(cx, |m, cx| m.reload(cx))))
    }
    fn content(&self, cx: &Context<Self>) -> Div {
        let model = self.deps.model.read(cx);
        let mut body = div().flex().flex_col().flex_1().min_w_0().min_h_0();
        if let Some(v) = model.selected() {
            let label = if cfg!(windows) {
                v.path.replace('/', "\\")
            } else {
                v.path.clone()
            };
            body =
                body.child(
                    row()
                        .h(size::COMMAND_BAR)
                        .px(spacing::MD)
                        .child(div().flex_1().min_w_0().child(ui::with_tooltip(
                            "vault-path",
                            label.clone().into(),
                            path(label, cx),
                        )))
                        .child(
                            IconButton::new(
                                "vault-reveal",
                                IconName::FolderOpen,
                                t(k::openInFileManager),
                            )
                            .on_click(cx.listener(|p, _, _, cx| {
                                p.deps.model.update(cx, |m, cx| m.reveal(cx))
                            })),
                        ),
                );
        }
        if let Some(error) = model.error() {
            return body.child(
                EmptyState::new("vault-error", i18n::format_backend_error(error))
                    .error(true)
                    .action(self.refresh(cx)),
            );
        }
        if model.loading() || self.work.is_some() && self.list.read(cx).is_empty() {
            return body.child(ui::skeleton_rows("vault-loading", 6, size::LIST_ROW));
        }
        if model.selected().is_none() {
            return body.child(
                EmptyState::new("vault-missing", t(k::missingVault)).action(self.refresh(cx)),
            );
        }
        if self.list.read(cx).is_empty() {
            let query = self.input.read(cx).value();
            if query.trim().is_empty() {
                return body.child(
                    EmptyState::new("vault-empty-skills", t(k::emptySkills))
                        .action(self.refresh(cx)),
                );
            }
            return body.child(
                EmptyState::new("vault-no-match", t_with(k::noMatch, &[("query", &query)])).action(
                    div().debug_selector(|| "vault-clear".into()).child(
                        Button::new("clear", t(k::clearSearch)).on_click(cx.listener(
                            |p, _, w, cx| {
                                p.input.update(cx, |s, cx| s.set_value("", w, cx));
                                p.project(false, cx);
                            },
                        )),
                    ),
                ),
            );
        }
        body.child(div().flex_1().min_h_0().child(self.list.clone()))
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = self.deps.model.read(cx);
        let root = div()
            .id("obsidian-page")
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .size_full();
        let header = PageHeader::new("vault-title", t(k::title));
        if !model.local {
            return root
                .child(header)
                .child(EmptyState::new("vault-local-only", t(k::localOnly)));
        }
        if model.vaults.is_empty() {
            let root = root.child(header);
            if model.loading() {
                return root.child(ui::skeleton_rows("vault-scan", 4, size::NAV_ROW));
            }
            if let Some(error) = model.error() {
                return root.child(
                    EmptyState::new("vault-scan-error", i18n::format_backend_error(error))
                        .error(true)
                        .action(self.refresh(cx)),
                );
            }
            return root.child(
                EmptyState::new("vault-empty", t(k::empty))
                    .description(t(k::desc))
                    .action(self.refresh(cx)),
            );
        }
        let list = self.list.clone();
        let header = header
            .action(
                div()
                    .debug_selector(|| "vault-search".into())
                    .w(size::MENU_MIN_W + size::CONTROL_H)
                    .child(
                        ui::search_input("vault-query", &self.input).label(t(k::searchPlaceholder)),
                    ),
            )
            .action(presentation_toggle(
                "vault-mode",
                list.read(cx).presentation(),
                move |mode, _, cx| list.update(cx, |l, cx| l.set_presentation(mode, cx)),
            ))
            .action(self.refresh(cx));
        let rail = div()
            .w(size::MENU_MIN_W + size::CONTROL_H)
            .flex_shrink_0()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(theme::tokens(cx).divider)
            .px(spacing::SM)
            .child(
                row()
                    .h(size::COMMAND_BAR)
                    .px(spacing::SM)
                    .text_role(TextRole::Body)
                    .child(t(k::vaults))
                    .child(ui::Badge::count(model.vaults.len())),
            )
            .child(
                div().flex_1().min_h_0().child(
                    ui::virtual_list(
                        cx.entity(),
                        "vault-list",
                        self.sizes.sizes(model.vaults.len()),
                        |p, range, _, cx| range.map(|i| p.vault(i, cx)).collect(),
                    )
                    .track_scroll(&self.scroll)
                    .size_full(),
                ),
            );
        root.child(header).child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(rail)
                .child(self.content(cx)),
        )
    }
}
