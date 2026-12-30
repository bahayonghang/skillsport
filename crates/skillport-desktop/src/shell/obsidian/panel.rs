use super::*;
use crate::views::platform_targets::install_destinations;
use skillport_core::{ipc_error::IpcResult, services::obsidian::ObsidianSkill};
use std::{cell::Cell, collections::HashSet, rc::Rc};

const READ: &str = "vault-document";
const INSTALL: &str = "vault-install";

impl Page {
    pub(super) fn document(&self, skill: ObsidianSkill, w: &mut Window, cx: &mut Context<Self>) {
        let title = skill.name.clone();
        let model = self.deps.model.clone();
        let epoch = model.read(cx).epoch;
        let reader = cx.new(|cx: &mut Context<Document>| {
            cx.observe_in(&model, w, move |_, m, w, cx| {
                if epoch != m.read(cx).epoch {
                    ui::close_dialog(READ, w, cx);
                }
            })
            .detach();
            let mut doc = Document {
                skill,
                model,
                reader: Default::default(),
                content: None,
                task: None,
            };
            doc.load(cx);
            doc
        });
        Dialog::new(READ, title)
            .fixed_height()
            .dismiss_on_backdrop()
            .width(size::DETAIL_DIALOG_W)
            .max_height(size::DETAIL_DIALOG_H)
            .body(reader)
            .open(w, cx);
    }
    pub(super) fn install(&self, skill: ObsidianSkill, w: &mut Window, cx: &mut Context<Self>) {
        let locked = Rc::new(Cell::new(false));
        let model = self.deps.model.clone();
        let epoch = model.read(cx).epoch;
        let platforms = self.deps.platforms.clone();
        let list = self.list.clone();
        let panel = cx.new(|cx: &mut Context<Install>| {
            cx.observe_in(&model, w, move |p, m, w, cx| {
                if epoch != m.read(cx).epoch {
                    p.locked.set(false);
                    ui::close_dialog(INSTALL, w, cx);
                }
            })
            .detach();
            cx.subscribe_in(&model, w, |p, _, event: &Finished, w, cx| {
                if event.key != p.skill.id || !p.locked.replace(false) {
                    return;
                }
                if event.failures.is_empty() {
                    ui::close_dialog(INSTALL, w, cx);
                } else {
                    p.checked
                        .retain(|id| event.failures.iter().any(|(agent, _)| agent == id));
                    let errors = event
                        .failures
                        .iter()
                        .map(|(agent, e)| format!("{} · {}", agent, i18n::format_backend_error(e)))
                        .collect::<Vec<_>>()
                        .join("\n");
                    p.error = Some(t_with(
                        k::partial,
                        &[("count", &event.succeeded.to_string()), ("failed", &errors)],
                    ));
                    cx.notify();
                }
            })
            .detach();
            cx.observe(&platforms, |p, _, cx| p.refresh(cx)).detach();
            let mut panel = Install {
                model,
                platforms,
                list,
                skill,
                locked: locked.clone(),
                targets: vec![],
                checked: HashSet::new(),
                symlink: true,
                error: None,
                sizes: ui::FixedRows::new(size::LIST_ROW),
                scroll: ui::VirtualListScrollHandle::new(),
            };
            panel.refresh(cx);
            panel
        });
        Dialog::new(INSTALL, t(keys::common::installToPlatform))
            .closable()
            .dismiss_on_backdrop()
            .body(panel)
            .lock_while(locked)
            .open(w, cx);
    }
}

struct Document {
    model: Entity<ObsidianModel>,
    skill: ObsidianSkill,
    reader: ui::DocumentReader,
    content: Option<IpcResult<String>>,
    task: Option<Task<()>>,
}

impl Document {
    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(task) = self
            .model
            .update(cx, |m, cx| m.read_document(&self.skill.id, cx))
        else {
            return;
        };
        self.content = None;
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |d, cx| {
                d.content = Some(result);
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}

impl Render for Document {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let hairline = tokens.surface_hairline(tokens.dialog_ground());
        let summary = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(spacing::SM)
            .child(self.skill.project_name.clone())
            .children(self.skill.description.clone())
            .child(ui::with_tooltip(
                "document-path",
                self.skill.file_path.clone().into(),
                path(self.skill.file_path.clone(), cx),
            ));
        let content = match &self.content {
            Some(Ok(text)) => div()
                .debug_selector(|| "vault-reader-card".into())
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .w_full()
                .bg(tokens.modal_card_surface())
                .border_1()
                .border_color(hairline)
                .rounded(theme::tokens::radius::CARD)
                .p(spacing::XL)
                .overflow_hidden()
                .child(
                    div()
                        .debug_selector(|| "vault-markdown".into())
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .child(self.reader.preview(text, cx)),
                )
                .into_any_element(),
            Some(Err(e)) => div()
                .debug_selector(|| "vault-read-error".into())
                .child(
                    EmptyState::new("vault-read-error", i18n::format_backend_error(e))
                        .error(true)
                        .action(
                            div().debug_selector(|| "vault-read-retry".into()).child(
                                Button::new("retry", t(keys::common::retry))
                                    .on_click(cx.listener(|p, _, _, cx| p.load(cx))),
                            ),
                        ),
                )
                .into_any_element(),
            None => ui::skeleton_rows("vault-read", 4, size::LIST_ROW).into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .p(spacing::XL)
            .gap(spacing::MD)
            .child(summary)
            .child(content)
    }
}

struct Install {
    model: Entity<ObsidianModel>,
    platforms: Entity<PlatformModel>,
    list: Entity<CardList<VaultCard>>,
    skill: ObsidianSkill,
    targets: Vec<(String, SharedString)>,
    checked: HashSet<String>,
    locked: Rc<Cell<bool>>,
    symlink: bool,
    error: Option<SharedString>,
    sizes: ui::FixedRows,
    scroll: ui::VirtualListScrollHandle,
}
impl Install {
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let platforms = self.platforms.read(cx);
        self.targets = install_destinations(platforms.agents(), platforms.visibility(), &[])
            .into_iter()
            .map(|(id, name)| {
                (
                    id.to_owned(),
                    name.map(|n| n.to_owned().into())
                        .unwrap_or_else(|| t(keys::platformTargets::universalShortLabel)),
                )
            })
            .collect();
        self.checked
            .retain(|id| self.targets.iter().any(|(agent, _)| id == agent));
        cx.notify();
    }
    fn platform(&self, index: usize, cx: &Context<Self>) -> Div {
        let (id, name) = self.targets[index].clone();
        let label = format!("vault-platform-{id}");
        let handle = cx.entity();
        row().h(size::LIST_ROW).child(
            div()
                .debug_selector(move || label.clone())
                .truncate()
                .child(
                    ui::Checkbox::new(("target", index), self.checked.contains(&id))
                        .label(name)
                        .disabled(self.locked.get())
                        .on_change(move |checked, _, cx| {
                            handle.update(cx, |p, cx| {
                                if checked {
                                    p.checked.insert(id.clone());
                                } else {
                                    p.checked.remove(&id);
                                }
                                cx.notify();
                            })
                        }),
                ),
        )
    }
    fn method(&self, symlink: bool, cx: &Context<Self>) -> Div {
        let id = if symlink { "vault-link" } else { "vault-copy" };
        let label = if symlink {
            keys::installDialog::symlink
        } else {
            keys::installDialog::copy
        };
        let handle = cx.entity();
        div().debug_selector(move || id.into()).child(
            ui::Radio::new(id, self.symlink == symlink)
                .label(t(label))
                .disabled(self.locked.get())
                .on_change(move |_, _, cx| {
                    handle.update(cx, |p, cx| {
                        p.symlink = symlink;
                        cx.notify();
                    })
                }),
        )
    }
    fn submit(&mut self, cx: &mut Context<Self>) {
        let destinations = self
            .targets
            .iter()
            .filter(|(id, _)| self.checked.contains(id))
            .map(|(id, _)| Destination::Platform {
                agent: id.clone(),
                symlink: self.symlink,
            })
            .collect();
        let id = &self.skill.id;
        if self
            .model
            .update(cx, |m, cx| m.import(id, destinations, cx))
        {
            self.locked.set(true);
            self.list
                .update(cx, |l, cx| l.set_busy(id.clone().into(), true, cx));
            self.error = None;
            cx.notify();
        }
    }
}

impl Render for Install {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = div()
            .flex()
            .flex_col()
            .gap(spacing::SM)
            .child(t_with(k::fromSource, &[("name", &self.skill.name)]))
            .child(ui::with_tooltip(
                "install-path",
                self.skill.dir_path.clone().into(),
                path(self.skill.dir_path.clone(), cx),
            ));
        if self.targets.is_empty() {
            return body.child(t(keys::projectInstall::noEligibleAgents));
        }
        body.child(
            div()
                .h(size::LIST_ROW * self.targets.len().min(5) as f32)
                .child(
                    ui::virtual_list(
                        cx.entity(),
                        "targets",
                        self.sizes.sizes(self.targets.len()),
                        |p, range, _, cx| range.map(|i| p.platform(i, cx)).collect(),
                    )
                    .track_scroll(&self.scroll)
                    .size_full(),
                ),
        )
        .child(t(keys::installDialog::installMethod))
        .child(
            row()
                .child(self.method(true, cx))
                .child(self.method(false, cx)),
        )
        .children(self.error.clone())
        .child(
            div().debug_selector(|| "vault-install".into()).child(
                Button::new(
                    "confirm",
                    t_with(
                        keys::projectInstall::confirm,
                        &[("count", &self.checked.len().to_string())],
                    ),
                )
                .primary()
                .disabled(self.checked.is_empty() || self.locked.get())
                .loading(self.locked.get())
                .on_click(cx.listener(|p, _, _, cx| p.submit(cx))),
            ),
        )
    }
}
