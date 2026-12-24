//! Many installs or removals as one write. The unit is one skill in one
//! location: each goes to the core on its own, so that one failure does not
//! keep the others back and a retry can take exactly what failed.
use super::*;
use skillport_core::services::projects::LocationInstall;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Step {
    /// Never replaces anything.
    Install { skill: String, target: SkillsDirId },
    Remove {
        skill: String,
        location: SkillLocationId,
    },
}

#[derive(Debug, Clone, Default)]
pub struct Batch {
    pub id: String,
    pub succeeded: usize,
    /// Already as wanted: installed there, or not on record any more. Or
    /// something else is in the way of an install.
    pub skipped: usize,
    pub failed: Vec<(Step, IpcError)>,
}

impl Batch {
    fn add(&mut self, step: Step, reply: Result<Changed, IpcError>) {
        let error = match reply {
            Ok(Changed::InstalledAt {
                outcome: LocationInstall::AlreadyInstalled { .. } | LocationInstall::Occupied { .. },
                ..
            }) => {
                self.skipped += 1;
                return;
            }
            Ok(Changed::RemovedLocations { failed, .. }) => {
                failed.into_iter().next().map(|(_, error)| error)
            }
            Ok(_) => None,
            Err(error) => Some(error),
        };
        match error {
            None => self.succeeded += 1,
            Some(error) => self.failed.push((step, error)),
        }
    }
}

impl Step {
    fn change(&self, id: &str, symlink: bool) -> Change {
        let id = id.to_owned();
        match self.clone() {
            Self::Install { skill, target } => Change::InstallAt {
                id,
                skill,
                target,
                symlink,
            },
            Self::Remove { skill, location } => Change::RemoveLocations {
                id,
                skill,
                locations: vec![location],
            },
        }
    }
}

impl ProjectsModel {
    /// Run `steps` one after the other; [`Changed::Batch`] tells how it went.
    /// Leaving the local target ends it before the next step.
    pub fn run_batch(&mut self, id: &str, steps: Vec<Step>, symlink: bool, cx: &mut Context<Self>) {
        let Some(layout) = self.layout(id).cloned().filter(|_| self.writable(id)) else {
            return;
        };
        if steps.is_empty() {
            return;
        }
        let cards = layout.installed.iter();
        let dirs: HashMap<_, _> = cards
            .flat_map(|card| &card.locations)
            .map(|location| (&location.id, &location.skills_dir))
            .collect();
        let mut batch = Batch {
            id: id.to_owned(),
            ..Batch::default()
        };
        let all = steps.len();
        let steps: Vec<_> = steps
            .into_iter()
            .filter(|step| match step {
                Step::Install { .. } => true,
                Step::Remove { location, .. } => dirs.contains_key(location),
            })
            .collect();
        batch.skipped = all - steps.len();
        for step in &steps {
            let (skill, dir) = match step {
                Step::Install { skill, target } => (skill, target.clone()),
                Step::Remove { skill, location } => (skill, dirs[location].clone()),
            };
            self.begin(id, skill, [dir]);
        }
        let (id, epoch) = (id.to_owned(), self.epoch);
        self.write = Some(cx.spawn(async move |this, cx| {
            for step in steps {
                let work = this.update(cx, |m, cx| {
                    let change = step.change(&id, symlink);
                    (m.epoch == epoch).then(|| spawn_core(cx, m.source.change(change)))
                });
                let Ok(Some(work)) = work else {
                    return;
                };
                let reply = work.await.unwrap_or_else(|_| Err(task_error()));
                batch.add(step, reply);
            }
            this.update(cx, |m, cx| {
                if m.epoch != epoch {
                    return;
                }
                m.write = None;
                m.pending.iter_mut().for_each(|p| p.written = true);
                m.invalidate_list();
                m.load_skills(&id, cx);
                m.reload(cx);
                cx.emit(Finished(Ok(Changed::Batch(batch))));
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}
