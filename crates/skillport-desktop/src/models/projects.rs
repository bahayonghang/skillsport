//! Local project inventory, per-project discovery jobs and detail caches.
mod batch;
mod preview;
mod source;
pub use batch::{Batch, Step};
use gpui::EventEmitter;
pub use preview::{Preview, PreviewModel};
pub use source::{Change, Changed, CoreProjectsSource, Details, ProjectsSource};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Entity, Task};
use skillport_core::events::EventSink;
use skillport_core::ipc_error::IpcError;

use skillport_core::services::projects::{
    ProjectDto, ProjectLinkType, ProjectScannedPayload, ProjectSkillLayout, SkillLocationId,
    SkillsDirId,
};

use super::core_future::{state_error, task_error, CoreFuture};
use crate::bridge::spawn_core;
use crate::core_state::CoreState;

pub struct Finished(pub Result<Changed, IpcError>);
impl EventEmitter<Finished> for ProjectsModel {}
/// Refresh the visible detail when the sidebar has caught up to a route,
/// a Central installation or an external data change.
pub struct Listed;
impl EventEmitter<Listed> for ProjectsModel {}

#[derive(Debug, Clone, PartialEq)]
pub enum ProjectsPhase {
    Loading,
    Ready,
    Failed(IpcError),
}

/// An installed location as the user saw it. Only a link goes without a
/// question, so a removal says what it was agreed to for: the core keeps files
/// that have taken the place of a link since.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Seen {
    pub location: SkillLocationId,
    pub link_type: ProjectLinkType,
}

/// A location being written to. It stays busy until the project was read back,
/// so that no control offers what the write has just done.
struct Pending {
    project: String,
    skill: String,
    dir: SkillsDirId,
    written: bool,
}

pub struct ProjectsModel {
    pub local: bool,
    pub epoch: u64,
    write: Option<Task<()>>,
    early_scans: Option<HashMap<String, u32>>,
    details: HashMap<String, Arc<ProjectSkillLayout>>,
    pending: Vec<Pending>,
    summaries: HashMap<String, Arc<HashMap<String, String>>>,
    reads: HashMap<String, Task<()>>,
    pub read_errors: HashMap<String, IpcError>,
    phase: ProjectsPhase,
    projects: Vec<ProjectDto>,
    scanning: HashSet<String>,
    /// Scanned, but not read back yet: what is shown can be out of date.
    unread: HashSet<String>,
    rescans: HashMap<String, Task<()>>,
    last_error: Option<IpcError>,
    source: Arc<dyn ProjectsSource>,
    generation: u64,
    load_task: Option<Task<()>>,
    pins: HashMap<String, (bool, Task<()>)>,
}

impl ProjectsModel {
    pub fn create(source: Arc<dyn ProjectsSource>, cx: &mut App) -> Entity<Self> {
        cx.new(|_| Self {
            local: false,
            epoch: 0,
            write: None,
            early_scans: None,
            details: HashMap::new(),
            pending: Vec::new(),
            summaries: HashMap::new(),
            reads: HashMap::new(),
            read_errors: HashMap::new(),
            phase: ProjectsPhase::Loading,
            projects: Vec::new(),
            scanning: HashSet::new(),
            unread: HashSet::new(),
            rescans: HashMap::new(),
            last_error: None,
            source,
            generation: 0,
            load_task: None,
            pins: HashMap::new(),
        })
    }

    pub fn phase(&self) -> &ProjectsPhase {
        &self.phase
    }

    pub fn projects(&self) -> &[ProjectDto] {
        &self.projects
    }

    pub fn is_scanning(&self, id: &str) -> bool {
        self.scanning.contains(id)
    }

    /// Whether a scan of project `id` runs, or its result is not read yet.
    pub fn settling(&self, id: &str) -> bool {
        self.is_scanning(id) || self.unread.contains(id)
    }

    /// The last failed pin / rescan, for a toast.
    pub fn last_error(&self) -> Option<&IpcError> {
        self.last_error.as_ref()
    }

    /// Target-specific project ids and outstanding updates are no longer valid.
    pub fn set_local(&mut self, local: bool, cx: &mut Context<Self>) {
        if self.local == local {
            return;
        }
        self.local = local;
        self.epoch += 1;
        self.reads.clear();
        self.details.clear();
        self.pending.clear();
        self.summaries.clear();
        self.read_errors.clear();
        self.early_scans = None;
        if let Some(task) = self.write.take() {
            task.detach();
        }
        self.generation += 1;
        self.load_task = None;
        self.projects.clear();
        self.scanning.clear();
        self.unread.clear();
        self.rescans.clear();
        self.pins.clear();
        self.last_error = None;
        self.phase = if local {
            ProjectsPhase::Loading
        } else {
            ProjectsPhase::Ready
        };
        self.reload(cx);
        cx.notify();
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        if !self.local {
            return;
        }
        self.generation += 1;
        let generation = self.generation;
        if self.phase != ProjectsPhase::Ready {
            self.phase = ProjectsPhase::Loading;
        }
        let list = spawn_core(cx, self.source.list());
        self.load_task = Some(cx.spawn(async move |this, cx| {
            let result = list.await.unwrap_or_else(|_| Err(task_error()));
            let _ = this.update(cx, |model, cx| {
                if generation != model.generation {
                    return;
                }
                model.load_task = None;
                match result {
                    Ok(mut projects) => {
                        for p in &mut projects {
                            if let Some((value, _)) = model.pins.get(&p.id) {
                                p.pinned = *value;
                            }
                        }
                        model.projects = projects;
                        model.phase = ProjectsPhase::Ready;
                        cx.emit(Listed);
                    }
                    Err(error) => model.phase = ProjectsPhase::Failed(error),
                }
                cx.notify();
            });
        }));
    }

    pub fn pinning(&self, id: &str) -> bool {
        self.pins.contains_key(id)
    }

    /// Optimistic, reverted on failure (1.x `setPinned`).
    pub fn set_pinned(&mut self, id: &str, pinned: bool, cx: &mut Context<Self>) {
        if self.pinning(id)
            || !self
                .projects
                .iter()
                .any(|p| p.id == id && p.pinned != pinned)
        {
            return;
        }
        self.update_project(id, |p| p.pinned = pinned);
        cx.notify();
        let work = spawn_core(cx, self.source.set_pinned(id.to_string(), pinned));
        let id = id.to_string();
        self.pins.insert(
            id.clone(),
            (
                pinned,
                cx.spawn(async move |this, cx| {
                    let result = work.await.unwrap_or_else(|_| Err(task_error()));
                    let _ = this.update(cx, |model, cx| {
                        model.pins.remove(&id);
                        if let Err(error) = result {
                            model.update_project(&id, |p| p.pinned = !pinned);
                            cx.emit(Finished(Err(error.clone())));
                            model.last_error = Some(error);
                        }
                        // A list requested before the write finished may still have the old flag.
                        if model.load_task.is_some() {
                            model.reload(cx);
                        }
                        cx.notify();
                    });
                }),
            ),
        );
    }

    pub fn rescan(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.busy()
            || !self.local
            || !self.projects.iter().any(|p| p.id == id)
            || !self.scanning.insert(id.to_string())
        {
            return;
        }
        cx.notify();
        let work = spawn_core(cx, self.source.rescan(id.to_string()));
        let id = id.to_string();
        self.rescans.insert(
            id.clone(),
            cx.spawn(async move |this, cx| {
                let result = work.await.unwrap_or_else(|_| Err(task_error()));
                let _ = this.update(cx, |model, cx| {
                    model.rescans.remove(&id);
                    match result {
                        Ok(count) => model.finish_scan(&id, count, cx),
                        Err(error) => {
                            model.scanning.remove(&id);
                            cx.emit(Finished(Err(error.clone())));
                            model.last_error = Some(error);
                        }
                    }
                    cx.notify();
                });
            }),
        );
    }

    /// `CoreEvent::ProjectScanned`.
    pub fn on_scanned(&mut self, payload: &ProjectScannedPayload, cx: &mut Context<Self>) {
        if !self.local {
            return;
        }
        let count = u32::try_from(payload.skill_count).unwrap_or(u32::MAX);
        self.rescans.remove(&payload.project_id);
        if let Some(early) = self.early_scans.as_mut() {
            early.insert(payload.project_id.clone(), count);
        }
        self.finish_scan(&payload.project_id, count, cx);
        cx.notify();
    }

    fn finish_scan(&mut self, id: &str, count: u32, cx: &mut Context<Self>) {
        self.scanning.remove(id);
        if self.update_project(id, |p| p.skill_count = count) {
            self.unread.insert(id.to_owned());
            self.invalidate_list();
            self.load_skills(id, cx);
        }
    }

    fn invalidate_list(&mut self) {
        self.generation += 1;
        self.load_task = None;
    }

    pub fn summaries(&self, id: &str) -> Arc<HashMap<String, String>> {
        self.summaries.get(id).cloned().unwrap_or_default()
    }

    /// The project's installed skills and install targets, once read.
    pub fn layout(&self, id: &str) -> Option<&Arc<ProjectSkillLayout>> {
        self.details.get(id)
    }

    /// The locations of project `id` being written to, by skill and directory.
    pub fn pending<'a>(&'a self, id: &'a str) -> impl Iterator<Item = (&'a str, &'a SkillsDirId)> {
        let own = self.pending.iter().filter(move |p| p.project == id);
        own.map(|p| (p.skill.as_str(), &p.dir))
    }

    /// Whether anything of project `id` can be written now.
    pub fn writable(&self, id: &str) -> bool {
        self.local && !self.writing(id) && !self.settling(id)
    }

    /// Whether a write runs, or its result in project `id` is not read yet.
    pub fn writing(&self, id: &str) -> bool {
        self.busy() || self.pending(id).next().is_some()
    }

    pub fn load_skills(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.projects.iter().any(|p| p.id == id) {
            self.pending.retain(|p| p.project != id);
            return;
        }
        self.read_errors.remove(id);
        let work = spawn_core(cx, self.source.details(id.to_owned()));
        let id = id.to_owned();
        self.reads.insert(
            id.clone(),
            cx.spawn(async move |this, cx| {
                let reply = work.await.unwrap_or_else(|_| Err(task_error()));
                this.update(cx, |m, cx| {
                    m.reads.remove(&id);
                    m.unread.remove(&id);
                    m.pending.retain(|p| p.project != id || !p.written);
                    match reply {
                        Ok(data) => {
                            if m.update_project(&id, |p| p.last_scanned_at = data.last_scanned_at) {
                                m.summaries.insert(id.clone(), Arc::new(data.summaries));
                                m.details.insert(id, Arc::new(data.layout));
                            }
                        }
                        Err(e) => {
                            m.read_errors.insert(id, e);
                        }
                    }
                    cx.notify();
                })
                .ok();
            }),
        );
        cx.notify();
    }

    pub fn busy(&self) -> bool {
        self.write.is_some()
    }
    pub fn add(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        self.change(Change::Add(path), cx)
    }
    pub fn rename(&mut self, id: &str, name: &str, cx: &mut Context<Self>) {
        let name = name.trim();
        if !name.is_empty() && self.projects.iter().any(|p| p.id == id && p.name != name) {
            self.change(Change::Rename(id.into(), name.into()), cx);
        }
    }
    pub fn remove(&mut self, id: &str, uninstall: bool, cx: &mut Context<Self>) {
        if !self.is_scanning(id) && self.projects.iter().any(|p| p.id == id) {
            self.change(Change::Remove(id.into(), uninstall), cx);
        }
    }

    pub fn install(
        &mut self,
        id: &str,
        skill: String,
        agents: Vec<String>,
        symlink: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.settling(id) && self.layout(id).is_some() && !agents.is_empty() {
            self.change(
                Change::Install {
                    id: id.into(),
                    skill,
                    agents,
                    symlink,
                },
                cx,
            );
        }
    }

    /// Link a Central skill into one directory of the project.
    pub fn install_at(
        &mut self,
        id: &str,
        skill: &str,
        target: &SkillsDirId,
        cx: &mut Context<Self>,
    ) {
        let known =
            |layout: &Arc<ProjectSkillLayout>| layout.targets.iter().any(|t| t.id == *target);
        if !self.writable(id) || !self.layout(id).is_some_and(known) {
            return;
        }
        self.begin(id, skill, [target.clone()]);
        let change = Change::InstallAt {
            id: id.into(),
            skill: skill.into(),
            target: target.clone(),
            symlink: true,
        };
        self.change(change, cx);
    }

    /// Remove a skill from these locations. Locations that are not on record
    /// any more are left out.
    pub fn remove_locations(
        &mut self,
        id: &str,
        skill: &str,
        seen: &[Seen],
        cx: &mut Context<Self>,
    ) {
        let Some(layout) = self.layout(id).filter(|_| self.writable(id)) else {
            return;
        };
        let cards = layout.installed.iter().filter(|s| s.skill_id == skill);
        let (seen, dirs): (Vec<_>, Vec<_>) = cards
            .flat_map(|card| &card.locations)
            .filter_map(|location| {
                let seen = seen.iter().find(|seen| seen.location == location.id)?;
                Some((seen.clone(), location.skills_dir.clone()))
            })
            .unzip();
        if seen.is_empty() {
            return;
        }
        self.begin(id, skill, dirs);
        let change = Change::RemoveLocations {
            id: id.into(),
            skill: skill.into(),
            seen,
        };
        self.change(change, cx);
    }

    fn begin(&mut self, id: &str, skill: &str, dirs: impl IntoIterator<Item = SkillsDirId>) {
        self.pending.extend(dirs.into_iter().map(|dir| Pending {
            project: id.into(),
            skill: skill.into(),
            dir,
            written: false,
        }));
    }

    fn change(&mut self, change: Change, cx: &mut Context<Self>) {
        if !self.local || self.busy() {
            return;
        }
        if matches!(change, Change::Add(_)) {
            self.early_scans = Some(HashMap::new());
        }
        let epoch = self.epoch;
        let work = spawn_core(cx, self.source.change(change));
        self.write = Some(cx.spawn(async move |this, cx| {
            let reply = work.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |m, cx| {
                if m.epoch != epoch {
                    return;
                }
                m.write = None;
                m.pending.iter_mut().for_each(|p| p.written = true);
                let early = m.early_scans.take();
                match &reply {
                    Ok(change) => {
                        m.invalidate_list();
                        match change {
                            Changed::Added(p) => {
                                let id = &p.id;
                                if !m.projects.iter().any(|row| row.id == *id) {
                                    m.projects.push(p.clone());
                                }
                                m.phase = ProjectsPhase::Ready;
                                if let Some(count) = early.and_then(|map| map.get(id).copied()) {
                                    m.finish_scan(id, count, cx);
                                } else {
                                    m.scanning.insert(id.clone());
                                }
                            }
                            Changed::Renamed(id, name) => {
                                m.update_project(id, |p| p.name = name.clone());
                            }
                            Changed::Installed { id, .. }
                            | Changed::InstalledAt { id, .. }
                            | Changed::RemovedLocations { id, .. } => {
                                m.load_skills(id, cx);
                                m.reload(cx);
                            }
                            // Reported by `run_batch` itself.
                            Changed::Batch(_) => {}
                            Changed::Removed(id) => {
                                m.projects.retain(|p| p.id != *id);
                                m.reads.remove(id);
                                m.details.remove(id);
                                m.summaries.remove(id);
                                m.read_errors.remove(id);
                                m.rescans.remove(id);
                                m.pins.remove(id);
                                m.scanning.remove(id);
                                m.unread.remove(id);
                                m.pending.retain(|p| p.project != *id);
                            }
                        }
                    }
                    Err(e) => {
                        m.last_error = Some(e.clone());
                        // The write may have got somewhere: show what is there.
                        if let Some(id) = m.pending.first().map(|p| p.project.clone()) {
                            m.load_skills(&id, cx);
                        }
                    }
                }
                cx.emit(Finished(reply));
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn update_project(&mut self, id: &str, change: impl FnOnce(&mut ProjectDto)) -> bool {
        match self.projects.iter_mut().find(|p| p.id == id) {
            Some(project) => {
                change(project);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests;
