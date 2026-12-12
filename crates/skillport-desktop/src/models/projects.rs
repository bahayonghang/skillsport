//! Local project inventory, per-project discovery jobs and detail caches.
mod source;
use gpui::EventEmitter;
use skillport_core::services::projects::ProjectSkillDto;
pub use source::{Change, Changed, CoreProjectsSource, Details, ProjectsSource};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Entity, Task};
use skillport_core::events::EventSink;
use skillport_core::ipc_error::IpcError;

use skillport_core::services::projects::{ProjectDto, ProjectScannedPayload};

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

pub struct ProjectsModel {
    pub local: bool,
    pub epoch: u64,
    write: Option<Task<()>>,
    early_scans: Option<HashMap<String, u32>>,
    details: HashMap<String, Arc<[ProjectSkillDto]>>,
    summaries: HashMap<String, Arc<HashMap<String, String>>>,
    reads: HashMap<String, Task<()>>,
    pub read_errors: HashMap<String, IpcError>,
    phase: ProjectsPhase,
    projects: Vec<ProjectDto>,
    scanning: HashSet<String>,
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
            summaries: HashMap::new(),
            reads: HashMap::new(),
            read_errors: HashMap::new(),
            phase: ProjectsPhase::Loading,
            projects: Vec::new(),
            scanning: HashSet::new(),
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
    pub fn skills(&self, id: &str) -> Option<&Arc<[ProjectSkillDto]>> {
        self.details.get(id)
    }

    pub fn load_skills(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.projects.iter().any(|p| p.id == id) {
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
                    match reply {
                        Ok(data) => {
                            if m.update_project(&id, |p| p.last_scanned_at = data.last_scanned_at) {
                                m.summaries.insert(id.clone(), Arc::new(data.summaries));
                                m.details.insert(id, data.skills.into());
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
        if !self.is_scanning(id) && self.skills(id).is_some() && !agents.is_empty() {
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
    pub fn uninstall(&mut self, id: &str, skill: &str, agent: &str, cx: &mut Context<Self>) {
        if !self.is_scanning(id)
            && self.skills(id).is_some_and(|rows| {
                rows.iter()
                    .any(|row| row.skill_id == skill && row.agent_id == agent)
            })
        {
            self.change(Change::Uninstall(id.into(), skill.into(), agent.into()), cx);
        }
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
                            Changed::Installed { id, .. } | Changed::Uninstalled(id, ..) => {
                                m.load_skills(id, cx);
                                m.reload(cx);
                            }
                            Changed::Removed(id) => {
                                m.projects.retain(|p| p.id != *id);
                                m.reads.remove(id);
                                m.details.remove(id);
                                m.summaries.remove(id);
                                m.read_errors.remove(id);
                                m.rescans.remove(id);
                                m.pins.remove(id);
                                m.scanning.remove(id);
                            }
                        }
                    }
                    Err(e) => m.last_error = Some(e.clone()),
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
