//! “Install to platforms” of the dock: every selected skill into every checked
//! location. Nothing is replaced, not even for a single skill.
use super::batch::{Named, Run};
use super::targets::{column, Installs, Rows, Targets, KEY};
use super::*;
use crate::i18n::t_count;
use crate::ui::Dialog;
use crate::views::projects::{Picked, Slot};
use k::batch as b;

impl Page {
    pub(super) fn install_selected(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let skills = self.chosen.install.clone();
        let Some(project) = self.id.clone().filter(|_| !skills.is_empty()) else {
            return;
        };
        let model = self.deps.model.clone();
        let run = Run::new(model.clone(), project.clone());
        let locked = run.locked.clone();
        let Some(targets) = Targets::new(model.clone(), project, locked.clone(), cx) else {
            return;
        };
        let title = t_count(b::installTitle, skills.len(), &[]);
        let body = cx.new(|cx: &mut Context<InstallMany>| {
            close_with_target(&model, KEY, run.locked.clone(), w, cx);
            cx.observe(&model, |view, _, cx| {
                view.targets.follow(cx);
                view.taken = view.targets.board.taken(&view.skills);
            })
            .detach();
            cx.subscribe_in(&model, w, |view, _, event: &Finished, w, cx| {
                if let Some(done) = view.run.finished(event) {
                    done.close(KEY, b::installed, w, cx);
                }
                cx.notify();
            })
            .detach();
            InstallMany {
                taken: targets.board.taken(&skills),
                targets,
                skills,
                run,
                rows: Rows::new(),
            }
        });
        Dialog::new(KEY, title)
            .closable()
            .dismiss_on_backdrop()
            .body(body)
            .lock_while(locked)
            .open(w, cx);
    }
}

struct InstallMany {
    targets: Targets,
    skills: Vec<Picked>,
    /// How many of them each target skips.
    taken: Vec<usize>,
    run: Run,
    rows: Rows,
}

impl Installs for InstallMany {
    fn targets(&self) -> &Targets {
        &self.targets
    }

    fn targets_mut(&mut self) -> &mut Targets {
        &mut self.targets
    }

    fn hint(&self, index: usize) -> Option<SharedString> {
        let taken = Some(self.taken[index]).filter(|taken| *taken > 0)?;
        let counts = [taken, self.skills.len()].map(|n| n.to_string());
        let args = [("count", counts[0].as_str()), ("total", &counts[1])];
        Some(t_with(b::willSkip, &args))
    }
}

impl InstallMany {
    fn steps(&self) -> Vec<Named> {
        let into = |skill: &Picked, slot: &Slot| {
            let step = Step::Install {
                skill: skill.id.to_string(),
                target: (*slot.dir).clone(),
            };
            let path = native(&format!("{}/{}", slot.path, skill.id));
            (step, format!("{} · {path}", skill.name).into())
        };
        let skills = self.skills.iter();
        skills
            .flat_map(|skill| self.targets.chosen().map(move |slot| into(skill, slot)))
            .collect()
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        self.run.start(self.steps(), self.targets.symlink, cx);
        cx.notify();
    }

    fn name(&self, index: usize, cx: &Context<Self>) -> Div {
        let name = self.skills.get(index);
        let name = name.map(|skill| meta(skill.name.clone(), cx).truncate());
        row().h(size::LIST_ROW).children(name)
    }
}

impl Render for InstallMany {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let retry = self.run.retry_row(KEY, cx, move |_, cx| {
            view.update(cx, |view, cx| {
                view.run.retry(view.targets.symlink, cx);
                cx.notify();
            })
            .ok();
        });
        // What failed, with nothing left to choose but the method.
        if let Some(retry) = retry {
            return column()
                .children(self.run.failures(cx))
                .child(self.targets.methods(cx))
                .child(retry);
        }
        let count = self.skills.len();
        column()
            .child(t(b::neverReplaces))
            .child(t(b::skills))
            .child(self.rows.draw("choices", count, 4, Self::name, cx))
            .child(self.targets.form(true, None, Self::submit, cx))
    }
}
