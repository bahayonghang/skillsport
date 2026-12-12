//! `ProjectsModel`: the project list, pinning and the per-project scan state
//! (the sidebar part of 1.x `stores/projectsStore.ts`). The Projects page
//! (W2-09) extends it with add / rename / remove and project skills.
//!
//! A project is "scanning" from a `rescan` request until its result or the
//! `CoreEvent::ProjectScanned` event arrives (1.x `project:scanned`).

use std::collections::HashSet;
use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Entity, Task};
use skillport_core::events::EventSink;
use skillport_core::ipc_error::IpcError;
use skillport_core::operations;
use skillport_core::services::projects::{ProjectDto, ProjectScannedPayload};

use super::core_future::{state_error, task_error, CoreFuture};
use crate::bridge::spawn_core;
use crate::core_state::CoreState;

pub trait ProjectsSource: Send + Sync + 'static {
    fn list(&self) -> CoreFuture<Vec<ProjectDto>>;
    fn set_pinned(&self, id: String, pinned: bool) -> CoreFuture<()>;
    /// Returns the new skill count.
    fn rescan(&self, id: String) -> CoreFuture<u32>;
}

/// `operations::projects` on the shared core state.
pub struct CoreProjectsSource {
    core: CoreState,
    events: Arc<dyn EventSink>,
}

impl CoreProjectsSource {
    pub fn new(core: CoreState, events: Arc<dyn EventSink>) -> Self {
        Self { core, events }
    }
}

impl ProjectsSource for CoreProjectsSource {
    fn list(&self) -> CoreFuture<Vec<ProjectDto>> {
        let core = self.core.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            operations::projects::list_projects(&state).await
        })
    }

    fn set_pinned(&self, id: String, pinned: bool) -> CoreFuture<()> {
        let core = self.core.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            operations::projects::set_project_pinned(&state, id, pinned).await
        })
    }

    fn rescan(&self, id: String) -> CoreFuture<u32> {
        let core = self.core.clone();
        let events = self.events.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            operations::projects::rescan_project(&state, events, id).await
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ProjectsPhase {
    Loading,
    Ready,
    Failed(IpcError),
}

pub struct ProjectsModel {
    phase: ProjectsPhase,
    projects: Vec<ProjectDto>,
    scanning: HashSet<String>,
    last_error: Option<IpcError>,
    source: Arc<dyn ProjectsSource>,
    generation: u64,
    load_task: Option<Task<()>>,
    tasks: Vec<Task<()>>,
}

impl ProjectsModel {
    pub fn create(source: Arc<dyn ProjectsSource>, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let mut model = Self {
                phase: ProjectsPhase::Loading,
                projects: Vec::new(),
                scanning: HashSet::new(),
                last_error: None,
                source,
                generation: 0,
                load_task: None,
                tasks: Vec::new(),
            };
            model.reload(cx);
            model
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
    pub fn reload_for_target(&mut self, cx: &mut Context<Self>) {
        self.projects.clear();
        self.scanning.clear();
        self.tasks.clear();
        self.last_error = None;
        self.phase = ProjectsPhase::Loading;
        self.reload(cx);
        cx.notify();
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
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
                match result {
                    Ok(projects) => {
                        model.projects = projects;
                        model.phase = ProjectsPhase::Ready;
                    }
                    Err(error) => model.phase = ProjectsPhase::Failed(error),
                }
                cx.notify();
            });
        }));
    }

    /// Optimistic, reverted on failure (1.x `setPinned`).
    pub fn set_pinned(&mut self, id: &str, pinned: bool, cx: &mut Context<Self>) {
        if !self.update_project(id, |p| p.pinned = pinned) {
            return;
        }
        cx.notify();
        let work = spawn_core(cx, self.source.set_pinned(id.to_string(), pinned));
        let id = id.to_string();
        self.tasks.push(cx.spawn(async move |this, cx| {
            let result = work.await.unwrap_or_else(|_| Err(task_error()));
            let _ = this.update(cx, |model, cx| {
                if let Err(error) = result {
                    model.update_project(&id, |p| p.pinned = !pinned);
                    model.last_error = Some(error);
                    cx.notify();
                }
            });
        }));
    }

    pub fn rescan(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.scanning.insert(id.to_string()) {
            return;
        }
        cx.notify();
        let work = spawn_core(cx, self.source.rescan(id.to_string()));
        let id = id.to_string();
        self.tasks.push(cx.spawn(async move |this, cx| {
            let result = work.await.unwrap_or_else(|_| Err(task_error()));
            let _ = this.update(cx, |model, cx| {
                match result {
                    Ok(count) => model.finish_scan(&id, count),
                    Err(error) => {
                        model.scanning.remove(&id);
                        model.last_error = Some(error);
                    }
                }
                cx.notify();
            });
        }));
    }

    /// `CoreEvent::ProjectScanned`.
    pub fn on_scanned(&mut self, payload: &ProjectScannedPayload, cx: &mut Context<Self>) {
        let count = u32::try_from(payload.skill_count).unwrap_or(u32::MAX);
        self.finish_scan(&payload.project_id, count);
        cx.notify();
    }

    fn finish_scan(&mut self, id: &str, count: u32) {
        self.scanning.remove(id);
        self.update_project(id, |p| p.skill_count = count);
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
