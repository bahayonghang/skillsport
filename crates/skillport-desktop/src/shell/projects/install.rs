//! Installing Central skills into several platforms at once: one that is
//! picked in the dialog, or the ones selected on the page. Only the first can
//! replace what is there, and says so.
use super::batch::{Named, Run};
use super::*;
use crate::i18n::t_count;
use crate::models::central::{CentralListState, CentralSkillSummary};
use crate::views::projects::{Picked, Slot};
use gpui::{Role, StatefulInteractiveElement as _};
use k::batch as b;
use keys::{installDialog as method, projectInstall as i};
use skillport_core::services::projects::ProjectLinkType;
use std::{cell::Cell, collections::HashSet, rc::Rc};
use ui::{Checkbox, Dialog, Radio};

const KEY: &str = "project-install";

impl Page {
    /// “Install from Central”: one skill, picked in the dialog.
    pub(super) fn install(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.open_install(None, w, cx);
    }

    /// “Install to platforms” of the dock. Nothing is replaced, not even for
    /// a single skill.
    pub(super) fn install_selected(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let skills = self.chosen(cx).install;
        if !skills.is_empty() {
            self.open_install(Some(skills), w, cx);
        }
    }

    fn open_install(
        &mut self,
        skills: Option<Vec<Picked>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        let title = match &skills {
            Some(skills) => t_count(b::installTitle, skills.len(), &[]),
            None => t_with(i::title, &[("name", &project.name)]),
        };
        let many = skills.map(|skills| Many {
            taken: board.taken(&skills),
            skills,
            run: Run::new(deps.model.clone(), project.id.clone().into()),
        });
        let locked = many.as_ref().map(|many| many.run.locked.clone());
        let locked: Rc<Cell<bool>> = locked.unwrap_or_default();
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
            cx.subscribe_in(&deps.model, w, |p, model, event: &Finished, w, cx| {
                if let Some(many) = &mut p.many {
                    if let Some(done) = many.run.finished(event) {
                        done.close(KEY, b::installed, w, cx);
                    }
                    return cx.notify();
                }
                // Failed pins and scans arrive here too, while it still runs.
                if model.read(cx).busy() || !p.locked.replace(false) {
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
                many,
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
    /// The skills selected on the page, instead of one picked here.
    many: Option<Many>,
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

/// Several skills in one go.
struct Many {
    skills: Vec<Picked>,
    /// How many of them each target skips.
    taken: Vec<usize>,
    run: Run,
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
        if let Some(many) = &mut self.many {
            many.taken = board.taken(&many.skills);
        }
        self.board = board;
    }
    fn filter(&mut self, debounce: bool, cx: &mut Context<Self>) {
        self.work = None;
        cx.notify();
        if self.many.is_some() {
            return;
        }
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
        let many = self.many.as_ref();
        let skipped = many.map(|many| (many.taken[index], many.skills.len()));
        let skipped = skipped.filter(|(taken, _)| *taken > 0).map(|(taken, all)| {
            let counts = [taken, all].map(|n| n.to_string());
            t_with(b::willSkip, &[("count", &counts[0]), ("total", &counts[1])])
        });
        let replaced = existing.map(|location| {
            let kind = match location.link_type {
                ProjectLinkType::Symlink => "symlink",
                ProjectLinkType::Copy => "copy",
            };
            t_with(i::willReplace, &[("type", kind)])
        });
        let hint = skipped.or(replaced).unwrap_or_else(|| t(i::willCreate));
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
            .child(
                meta(hint.clone(), cx)
                    .id(("target-hint", index))
                    .role(Role::Label)
                    .aria_label(hint),
            )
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
    /// Every selected skill into every checked directory.
    fn steps(&self, many: &Many) -> Vec<Named> {
        let slots = self.board.slots().iter();
        let slots = slots.filter(|slot| self.checked.contains(&slot.writer));
        let slots: Vec<_> = slots.collect();
        let into = |skill: &Picked, slot: &Slot| {
            let step = Step::Install {
                skill: skill.id.to_string(),
                target: (*slot.dir).clone(),
            };
            let path = native(&format!("{}/{}", slot.path, skill.id));
            (step, format!("{} · {path}", skill.name).into())
        };
        let skills = many.skills.iter();
        skills
            .flat_map(|skill| slots.iter().map(move |slot| into(skill, slot)))
            .collect()
    }
    fn submit(&mut self, cx: &mut Context<Self>) {
        if let Some(mut many) = self.many.take() {
            many.run.start(self.steps(&many), self.symlink, cx);
            self.many = Some(many);
            return cx.notify();
        }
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

impl Install {
    /// The skills to pick one from.
    fn picker(&mut self, cx: &Context<Self>) -> Div {
        let central = self.deps.central.read(cx);
        let root = column()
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
                            .disabled(self.deps.model.read(cx).busy()),
                    ),
            );
        if let CentralListState::Failed(e) = central.state() {
            return root.child(i18n::format_backend_error(e)).child(
                Button::new("retry", t(keys::common::refresh)).on_click(
                    cx.listener(|p, _, _, cx| p.deps.central.update(cx, |m, cx| m.reload(cx))),
                ),
            );
        }
        if central.skills().is_none() {
            return root.child(ui::skeleton_rows("central-loading", 2, size::LIST_ROW));
        }
        if self.candidates.is_empty() {
            return root.child(t(i::noSkills));
        }
        let choice = |p: &mut Self, index, cx: &mut Context<Self>| p.candidate(index, cx);
        root.child(self.choices(self.candidates.len(), choice, cx))
    }

    /// The skills that were selected on the page.
    fn selected(&mut self, count: usize, cx: &Context<Self>) -> Div {
        let name = |p: &mut Self, index: usize, cx: &mut Context<Self>| {
            let skill = p.many.as_ref().and_then(|many| many.skills.get(index));
            let name = skill.map(|skill| meta(skill.name.clone(), cx));
            row().h(size::LIST_ROW).children(name).into_any_element()
        };
        column()
            .child(t(b::neverReplaces))
            .child(t(b::skills))
            .child(self.choices(count, name, cx))
    }

    fn choices(
        &mut self,
        count: usize,
        draw: impl Fn(&mut Self, usize, &mut Context<Self>) -> AnyElement + 'static,
        cx: &Context<Self>,
    ) -> Div {
        div().h(size::LIST_ROW * count.min(4) as f32).child(
            ui::virtual_list(
                cx.entity(),
                "choices",
                self.sizes.sizes(count),
                move |p, range, _, cx| range.map(|i| draw(p, i, cx)).collect(),
            )
            .track_scroll(&self.scroll)
            .size_full(),
        )
    }

    fn methods(&self, cx: &Context<Self>) -> [AnyElement; 2] {
        let methods = row()
            .child(self.method(true, cx))
            .child(self.method(false, cx));
        [
            t(method::installMethod).into_any_element(),
            methods.into_any_element(),
        ]
    }

    /// What failed of a batch, with nothing left to choose but the method.
    fn failures(&self, cx: &Context<Self>) -> Option<Div> {
        let run = &self.many.as_ref()?.run;
        let panel = cx.weak_entity();
        let retry = run.retry_row(KEY, cx, move |_, cx| {
            panel
                .update(cx, |p, cx| {
                    let symlink = p.symlink;
                    if let Some(many) = &mut p.many {
                        many.run.retry(symlink, cx);
                    }
                    cx.notify();
                })
                .ok();
        })?;
        Some(
            column()
                .children(run.failures(cx))
                .children(self.methods(cx))
                .child(retry),
        )
    }
}

fn column() -> Div {
    div().flex().flex_col().gap(spacing::SM)
}

impl Render for Install {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(failures) = self.failures(cx) {
            return failures;
        }
        let m = self.deps.model.read(cx);
        let picked = || {
            let skills = self.deps.central.read(cx).skills();
            let skill = self.skill.as_ref().zip(skills);
            skill.is_some_and(|(id, skills)| skills.iter().any(|s| &s.id == id))
        };
        let disabled = m.busy()
            || m.settling(&self.project.id)
            || self.checked.is_empty()
            || match &self.many {
                Some(many) => !many.run.writable(cx),
                None => !picked(),
            };
        let many = self.many.as_ref().map(|many| many.skills.len());
        let mut root = match many {
            Some(count) => self.selected(count, cx),
            None => self.picker(cx),
        };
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
        root.children(self.methods(cx))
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
