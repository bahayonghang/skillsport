//! “Install from Central”: one skill, picked in the dialog, into several
//! platforms. It can replace what is there, and says so.
use super::targets::{column, Installs, Rows, Targets, KEY};
use super::*;
use crate::models::central::{CentralListState, CentralSkillSummary};
use crate::ui::{Dialog, Radio};
use keys::projectInstall as i;
use skillport_core::services::projects::ProjectLinkType;

impl Page {
    pub(super) fn install(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let deps = self.deps.clone();
        let mut projects = deps.model.read(cx).projects().iter();
        let project = projects.find(|p| self.id.as_ref().is_some_and(|id| id == p.id.as_str()));
        let Some(project) = project.cloned() else {
            return;
        };
        let locked: Rc<Cell<bool>> = Rc::default();
        let id = project.id.clone().into();
        let Some(targets) = Targets::new(deps.model.clone(), id, locked.clone(), cx) else {
            return;
        };
        let title = t_with(i::title, &[("name", &project.name)]);
        let input = ui::input_state(t(i::searchSkills), w, cx);
        let panel = cx.new(|cx: &mut Context<Install>| {
            close_with_target(&deps.model, KEY, locked.clone(), w, cx);
            cx.observe(&deps.model, |p, _, cx| p.targets.follow(cx))
                .detach();
            cx.subscribe_in(&deps.model, w, |p, model, event: &Finished, w, cx| {
                // Failed pins and scans arrive here too, while it still runs.
                if model.read(cx).busy() || !p.targets.locked.replace(false) {
                    return;
                }
                p.finished(event, w, cx);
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
                targets,
                input,
                skill: None,
                candidates: vec![],
                work: None,
                error: None,
                rows: Rows::new(),
            };
            panel.filter(false, cx);
            panel
        });
        Dialog::new(KEY, title)
            .closable()
            .dismiss_on_backdrop()
            .body(panel)
            .lock_while(locked)
            .open(w, cx);
    }
}

struct Install {
    deps: Deps,
    project: ProjectDto,
    targets: Targets,
    input: Entity<InputState>,
    skill: Option<String>,
    candidates: Vec<CentralSkillSummary>,
    work: Option<Task<()>>,
    error: Option<SharedString>,
    rows: Rows,
}

impl Installs for Install {
    fn targets(&self) -> &Targets {
        &self.targets
    }

    fn targets_mut(&mut self) -> &mut Targets {
        &mut self.targets
    }

    fn hint(&self, index: usize) -> Option<SharedString> {
        let board = &self.targets.board;
        let dir = &board.slots()[index].dir;
        let mut skills = board.layout().installed.iter();
        let existing = skills.find_map(|skill| {
            let mut locations = skill.locations.iter();
            let here = locations.find(|location| location.skills_dir == **dir);
            here.filter(|_| self.skill.as_ref() == Some(&skill.skill_id))
        });
        let kind = match existing?.link_type {
            ProjectLinkType::Symlink => "symlink",
            ProjectLinkType::Copy => "copy",
        };
        Some(t_with(i::willReplace, &[("type", kind)]))
    }
}

impl Install {
    /// Its own install is over.
    fn finished(&mut self, event: &Finished, w: &mut Window, cx: &mut Context<Self>) {
        let Ok(Changed::Installed {
            skill,
            installed,
            failed,
            ..
        }) = &event.0
        else {
            return;
        };
        if failed.is_empty() {
            ui::close_dialog(KEY, w, cx);
            let args = [("skill", skill.as_str()), ("count", &installed.to_string())];
            Toast::success(t_with(i::installedSummary, &args)).push(w, cx);
            return;
        }
        let errors = failed
            .iter()
            .map(|(agent, e)| format!("{} · {}", agent, i18n::format_backend_error(e)))
            .collect::<Vec<_>>()
            .join("\n");
        self.error = Some(t_with(i::installedPartial, &[("failed", &errors)]));
        let checked = &mut self.targets.checked;
        checked.retain(|id| failed.iter().any(|(agent, _)| id == agent));
    }

    fn filter(&mut self, debounce: bool, cx: &mut Context<Self>) {
        self.work = None;
        cx.notify();
        let Some(skills) = self.deps.central.read(cx).skills().cloned() else {
            return;
        };
        let query = self.input.read(cx).value().trim().to_lowercase();
        let timer = debounce.then(|| cx.background_executor().timer(SEARCH_DEBOUNCE));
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
                p.rows.scroll = ui::VirtualListScrollHandle::new();
                cx.notify();
            })
            .ok();
        }));
    }

    fn candidate(&self, index: usize, cx: &Context<Self>) -> Div {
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
                    .disabled(self.targets.locked.get())
                    .on_change(move |_, _, cx| {
                        handle.update(cx, |p, cx| {
                            p.skill = Some(id.clone());
                            p.error = None;
                            cx.notify();
                        })
                    }),
            )
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let Some(skill) = self.skill.clone() else {
            return;
        };
        let targets = &self.targets;
        let agents = targets.chosen().map(|slot| slot.writer.clone()).collect();
        self.deps.model.update(cx, |m, cx| {
            m.install(&self.project.id, skill, agents, targets.symlink, cx);
            targets.locked.set(m.busy());
        });
        cx.notify();
    }

    /// The skills to pick one from.
    fn picker(&mut self, cx: &Context<Self>) -> Div {
        let central = self.deps.central.read(cx);
        let search = ui::search_input("search", &self.input)
            .label(t(i::searchSkills))
            .disabled(self.deps.model.read(cx).busy());
        let path = native(&self.project.path);
        let root = column()
            .child(t_with(i::description, &[("path", &path)]))
            .child(t(i::pickSkill))
            .child(crate::shell::tagged("project-install-search", search));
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
        let count = self.candidates.len();
        root.child(self.rows.draw("choices", count, 4, Self::candidate, cx))
    }
}

impl Render for Install {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let skills = self.deps.central.read(cx).skills();
        let picked = self.skill.as_ref().zip(skills);
        let picked = picked.is_some_and(|(id, skills)| skills.iter().any(|s| &s.id == id));
        let error = self.error.clone();
        self.picker(cx)
            .child(self.targets.form(picked, error, Self::submit, cx))
    }
}
