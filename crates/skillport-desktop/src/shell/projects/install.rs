use super::*;
use crate::models::{
    central::{CentralListState, CentralSkillSummary},
    projects::{Changed, Finished},
};
use keys::{installDialog as method, projectInstall as i};
use std::{cell::Cell, collections::HashSet, rc::Rc};
use ui::{Checkbox, Dialog, Radio};

const KEY: &str = "project-install";

impl Page {
    pub(super) fn install_button(
        &self,
        project: &ProjectDto,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let p = project.clone();
        let m = self.deps.model.read(cx);
        let disabled = m.busy() || m.is_scanning(&p.id) || self.data.is_none();
        div().debug_selector(|| "project-install".into()).child(
            Button::new("install", t(k::installFromCentral))
                .primary()
                .disabled(disabled)
                .on_click(cx.listener(move |page, _, w, cx| page.install(p.clone(), w, cx))),
        )
    }

    fn install(&self, project: ProjectDto, w: &mut Window, cx: &mut Context<Self>) {
        let deps = self.deps.clone();
        let Some(data) = deps.model.read(cx).skills(&project.id).cloned() else {
            return;
        };
        let epoch = deps.model.read(cx).epoch;
        let title = t_with(i::title, &[("name", &project.name)]);
        let locked = Rc::new(Cell::new(false));
        let input = ui::input_state(t(i::searchSkills), w, cx);
        let panel = cx.new(|cx: &mut Context<Install>| {
            cx.observe_in(&deps.model, w, move |p, m, w, cx| {
                if m.read(cx).epoch != epoch {
                    p.locked.set(false);
                    ui::close_dialog(KEY, w, cx);
                }
                cx.notify();
            })
            .detach();
            cx.observe(&deps.platforms, |p, _, cx| p.targets(cx))
                .detach();
            cx.subscribe_in(&deps.model, w, |p, _, event: &Finished, w, cx| {
                if !p.locked.replace(false) {
                    return;
                }
                if let Ok(Changed::Installed {
                    skill,
                    installed,
                    failed,
                    ..
                }) = &event.0
                {
                    if failed.is_empty() {
                        ui::close_dialog(KEY, w, cx);
                        Toast::success(t_with(
                            i::installedSummary,
                            &[("skill", skill), ("count", &installed.to_string())],
                        ))
                        .push(w, cx);
                    } else {
                        let errors = failed
                            .iter()
                            .map(|(agent, e)| {
                                format!("{} · {}", agent, i18n::format_backend_error(e))
                            })
                            .collect::<Vec<_>>()
                            .join("\n");
                        p.error = Some(t_with(i::installedPartial, &[("failed", &errors)]));
                        p.checked
                            .retain(|id| failed.iter().any(|(agent, _)| id == agent));
                    }
                }
                cx.notify();
            })
            .detach();
            cx.subscribe(&input, |p, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    p.filter(true, cx)
                }
            })
            .detach();
            cx.observe(&deps.central, |p, _, cx| p.filter(false, cx))
                .detach();
            let mut panel = Install {
                deps,
                project,
                data,
                locked: locked.clone(),
                input,
                skill: None,
                checked: HashSet::new(),
                symlink: true,
                candidates: vec![],
                groups: vec![],
                work: None,
                error: None,
                sizes: ui::FixedRows::new(size::LIST_ROW),
                scroll: ui::VirtualListScrollHandle::new(),
                target_sizes: ui::FixedRows::new(size::LIST_ROW),
                target_scroll: ui::VirtualListScrollHandle::new(),
            };
            panel.targets(cx);
            panel.filter(false, cx);
            panel
        });
        Dialog::sheet(KEY, title)
            .body(panel)
            .lock_while(locked)
            .open(w, cx);
    }
}

struct Install {
    deps: Deps,
    project: ProjectDto,
    data: Arc<[ProjectSkillDto]>,
    locked: Rc<Cell<bool>>,
    input: Entity<InputState>,
    skill: Option<String>,
    checked: HashSet<String>,
    symlink: bool,
    candidates: Vec<CentralSkillSummary>,
    groups: Vec<Group>,
    work: Option<Task<()>>,
    error: Option<SharedString>,
    sizes: ui::FixedRows,
    scroll: ui::VirtualListScrollHandle,
    target_sizes: ui::FixedRows,
    target_scroll: ui::VirtualListScrollHandle,
}

impl Install {
    fn targets(&mut self, cx: &mut Context<Self>) {
        let a = self.deps.platforms.read(cx);
        self.groups = groups(a.agents(), a.visibility(), &self.data)
            .into_iter()
            .filter(|g| g.install.is_some())
            .collect();
        self.checked = self
            .groups
            .iter()
            .filter_map(|g| g.install.clone())
            .collect();
        cx.notify();
    }
    fn filter(&mut self, debounce: bool, cx: &mut Context<Self>) {
        self.work = None;
        cx.notify();
        let Some(skills) = self.deps.central.read(cx).skills().cloned() else {
            return;
        };
        let query = self.input.read(cx).value().trim().to_lowercase();
        let timer = debounce.then(|| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(25))
        });
        let work = cx.background_spawn(async move {
            if let Some(t) = timer {
                t.await;
            }
            skills
                .iter()
                .filter(|s| {
                    query.is_empty()
                        || s.name.to_lowercase().contains(&query)
                        || s.description
                            .as_deref()
                            .unwrap_or_default()
                            .to_lowercase()
                            .contains(&query)
                })
                .cloned()
                .collect()
        });
        self.work = Some(cx.spawn(async move |this, cx| {
            let candidates = work.await;
            this.update(cx, |p, cx| {
                p.candidates = candidates;
                p.scroll = ui::VirtualListScrollHandle::new();
                cx.notify();
            })
            .ok();
        }));
    }
    fn candidate(&self, index: usize, cx: &Context<Self>) -> AnyElement {
        let skill = &self.candidates[index];
        let id = skill.id.clone();
        let selected = self.skill.as_ref() == Some(&id);
        let handle = cx.entity();
        let tag = format!("project-pick-{id}");
        div()
            .h(size::LIST_ROW)
            .debug_selector(move || tag.clone())
            .child(
                Radio::new(("candidate", index), selected)
                    .label(skill.name.clone())
                    .disabled(self.locked.get())
                    .on_change(move |_, _, cx| {
                        handle.update(cx, |p, cx| {
                            p.skill = Some(id.clone());
                            p.error = None;
                            cx.notify();
                        })
                    }),
            )
            .into_any_element()
    }
    fn target(&self, index: usize, cx: &Context<Self>) -> AnyElement {
        let g = &self.groups[index];
        let agent = g.install.clone().expect("eligible target");
        let handle = cx.entity();
        let existing = g
            .rows
            .iter()
            .map(|&i| &self.data[i])
            .find(|s| self.skill.as_ref() == Some(&s.skill_id));
        let hint = existing
            .map(|s| t_with(i::willReplace, &[("type", &s.link_type)]))
            .unwrap_or_else(|| t(i::willCreate));
        let tag = format!("project-target-{}", g.id);
        row()
            .h(size::LIST_ROW)
            .child(
                div().debug_selector(move || tag.clone()).child(
                    Checkbox::new(("target", index), self.checked.contains(&agent))
                        .label(label(g))
                        .disabled(self.locked.get())
                        .on_change(move |yes, _, cx| {
                            handle.update(cx, |p, cx| {
                                if yes {
                                    p.checked.insert(agent.clone());
                                } else {
                                    p.checked.remove(&agent);
                                }
                                cx.notify();
                            })
                        }),
                ),
            )
            .child(meta(hint, cx))
            .into_any_element()
    }
    fn method(&self, link: bool, cx: &Context<Self>) -> impl IntoElement {
        let id = if link { "project-link" } else { "project-copy" };
        let handle = cx.entity();
        div().debug_selector(move || id.into()).child(
            Radio::new(id, self.symlink == link)
                .label(t(if link { method::symlink } else { method::copy }))
                .disabled(self.locked.get())
                .on_change(move |_, _, cx| {
                    handle.update(cx, |p, cx| {
                        p.symlink = link;
                        cx.notify();
                    })
                }),
        )
    }
    fn submit(&mut self, cx: &mut Context<Self>) {
        let Some(skill) = self.skill.clone() else {
            return;
        };
        let agents = self
            .groups
            .iter()
            .filter_map(|g| g.install.as_ref())
            .filter(|a| self.checked.contains(*a))
            .cloned()
            .collect();
        self.deps.model.update(cx, |m, cx| {
            m.install(&self.project.id, skill, agents, self.symlink, cx);
            self.locked.set(m.busy());
        });
        cx.notify();
    }
}

impl Render for Install {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = self.deps.model.read(cx);
        let central = self.deps.central.read(cx);
        let disabled = m.busy()
            || m.is_scanning(&self.project.id)
            || self.checked.is_empty()
            || !self.skill.as_ref().is_some_and(|id| {
                central
                    .skills()
                    .is_some_and(|skills| skills.iter().any(|s| &s.id == id))
            });
        let mut root = div()
            .flex()
            .flex_col()
            .gap(spacing::SM)
            .child(t_with(
                i::description,
                &[("path", &native(&self.project.path))],
            ))
            .child(t(i::pickSkill))
            .child(
                div()
                    .debug_selector(|| "project-install-search".into())
                    .child(
                        ui::search_input("search", &self.input)
                            .label(t(i::searchSkills))
                            .disabled(m.busy()),
                    ),
            );
        if let CentralListState::Failed(e) = central.state() {
            root = root.child(i18n::format_backend_error(e)).child(
                Button::new("retry", t(keys::common::refresh)).on_click(
                    cx.listener(|p, _, _, cx| p.deps.central.update(cx, |m, cx| m.reload(cx))),
                ),
            );
        } else if central.skills().is_none() {
            root = root.child(ui::skeleton_rows("central-loading", 2, size::LIST_ROW));
        } else if self.candidates.is_empty() {
            root = root.child(t(i::noSkills));
        } else {
            root = root.child(
                div()
                    .h(size::LIST_ROW * self.candidates.len().min(4) as f32)
                    .child(
                        ui::virtual_list(
                            cx.entity(),
                            "choices",
                            self.sizes.sizes(self.candidates.len()),
                            |p, range, _, cx| range.map(|i| p.candidate(i, cx)).collect(),
                        )
                        .track_scroll(&self.scroll)
                        .size_full(),
                    ),
            );
        }
        root = root.child(t(i::pickAgents));
        if self.groups.is_empty() {
            root = root.child(t(i::noEligibleAgents));
        } else {
            root = root.child(
                div()
                    .h(size::LIST_ROW * self.groups.len().min(5) as f32)
                    .child(
                        ui::virtual_list(
                            cx.entity(),
                            "targets",
                            self.target_sizes.sizes(self.groups.len()),
                            |p, range, _, cx| range.map(|i| p.target(i, cx)).collect(),
                        )
                        .track_scroll(&self.target_scroll)
                        .size_full(),
                    ),
            );
        }
        root.child(t(method::installMethod))
            .child(
                row()
                    .child(self.method(true, cx))
                    .child(self.method(false, cx)),
            )
            .children(self.error.clone())
            .child(
                div()
                    .debug_selector(|| "project-install-confirm".into())
                    .child(
                        Button::new(
                            "install-confirm",
                            t_with(i::confirm, &[("count", &self.checked.len().to_string())]),
                        )
                        .primary()
                        .disabled(disabled)
                        .loading(self.locked.get())
                        .on_click(cx.listener(|p, _, _, cx| p.submit(cx))),
                    ),
            )
    }
}
