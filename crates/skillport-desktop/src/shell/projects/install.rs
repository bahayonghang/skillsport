//! Installing a Central skill into several platforms at once.
use super::*;
use crate::models::central::{CentralListState, CentralSkillSummary};
use crate::views::projects::Slot;
use keys::{installDialog as method, projectInstall as i};
use skillport_core::services::projects::ProjectLinkType;
use std::{cell::Cell, collections::HashSet, rc::Rc};
use ui::{Checkbox, Dialog, Radio};

const KEY: &str = "project-install";

impl Page {
    pub(super) fn install(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let deps = self.deps.clone();
        let model = deps.model.read(cx);
        let project = model
            .projects()
            .iter()
            .find(|p| self.id.as_ref().is_some_and(|id| id == p.id.as_str()));
        let Some(project) = project.cloned() else {
            return;
        };
        let Some(board) = board(model, &project.id) else {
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
                p.follow(cx);
            })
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
            let checked = writers(&board);
            let mut panel = Install {
                deps,
                project,
                board,
                locked: locked.clone(),
                input,
                skill: None,
                checked,
                symlink: true,
                candidates: vec![],
                work: None,
                error: None,
                sizes: ui::FixedRows::new(size::LIST_ROW),
                scroll: ui::VirtualListScrollHandle::new(),
                target_sizes: ui::FixedRows::new(size::LIST_ROW),
                target_scroll: ui::VirtualListScrollHandle::new(),
            };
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
    board: Switchboard,
    locked: Rc<Cell<bool>>,
    input: Entity<InputState>,
    skill: Option<String>,
    checked: HashSet<String>,
    symlink: bool,
    candidates: Vec<CentralSkillSummary>,
    work: Option<Task<()>>,
    error: Option<SharedString>,
    sizes: ui::FixedRows,
    scroll: ui::VirtualListScrollHandle,
    target_sizes: ui::FixedRows,
    target_scroll: ui::VirtualListScrollHandle,
}

/// The platforms an install is recorded for, one per location.
fn writers(board: &Switchboard) -> HashSet<String> {
    let slots = board.slots().iter();
    slots.map(|slot| slot.writer.clone()).collect()
}

impl Install {
    /// Take over a new layout; another set of targets starts all checked.
    fn follow(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let Some(board) = board(self.deps.model.read(cx), &self.project.id) else {
            return;
        };
        let targets = writers(&board);
        if targets != writers(&self.board) {
            self.checked = targets;
        }
        self.board = board;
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
        let slot: &Slot = &self.board.slots()[index];
        let agent = slot.writer.clone();
        let handle = cx.entity();
        let mut skills = self.board.layout().installed.iter();
        let existing = skills.find_map(|skill| {
            let mut locations = skill.locations.iter();
            let here = locations.find(|location| location.skills_dir == *slot.dir);
            here.filter(|_| self.skill.as_ref() == Some(&skill.skill_id))
        });
        let hint = existing
            .map(|location| {
                let kind = match location.link_type {
                    ProjectLinkType::Symlink => "symlink",
                    ProjectLinkType::Copy => "copy",
                };
                t_with(i::willReplace, &[("type", kind)])
            })
            .unwrap_or_else(|| t(i::willCreate));
        let tag = format!("project-target-{}", slot.id);
        row()
            .h(size::LIST_ROW)
            .child(
                div().debug_selector(move || tag.clone()).child(
                    Checkbox::new(("target", index), self.checked.contains(&agent))
                        .label(slot.name.clone())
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
            .board
            .slots()
            .iter()
            .map(|slot| &slot.writer)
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
        if self.board.slots().is_empty() {
            root = root.child(t(i::noEligibleAgents));
        } else {
            root = root.child(
                div()
                    .h(size::LIST_ROW * self.board.slots().len().min(5) as f32)
                    .child(
                        ui::virtual_list(
                            cx.entity(),
                            "targets",
                            self.target_sizes.sizes(self.board.slots().len()),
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
