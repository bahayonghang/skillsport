//! `CentralModel`: the Central Skills list read through `OperationRunner`.
//!
//! W0 keeps only names. The state machine ([`CentralList`]) is pure so it can
//! be tested without GPUI; the entity wires it to the bridge.

pub mod progress;

pub mod library;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use gpui::{Context, Task};
use skillport_core::services::central_skills;
use skillport_core::OperationRunner;

use crate::bridge::spawn_core;
use crate::core_state::CoreState;

/// What the list shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CentralListState {
    Loading,
    Loaded(Arc<[String]>),
    Failed(String),
}

/// What global search needs of one Central skill (W1-08).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CentralSkillSummary {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
}

impl CentralSkillSummary {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        description: Option<impl Into<String>>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            description: description.map(Into::into),
        }
    }
}

/// Load bookkeeping: every load gets a generation, and only the result of the
/// newest load is applied, so a slow stale load can never overwrite a newer one.
#[derive(Debug)]
pub struct CentralList {
    state: CentralListState,
    skills: Option<Arc<[CentralSkillSummary]>>,
    generation: u64,
}

impl Default for CentralList {
    fn default() -> Self {
        Self {
            state: CentralListState::Loading,
            skills: None,
            generation: 0,
        }
    }
}

impl CentralList {
    pub fn state(&self) -> &CentralListState {
        &self.state
    }

    /// The loaded skills (the same `Arc` until the next successful load).
    pub fn skills(&self) -> Option<&Arc<[CentralSkillSummary]>> {
        self.skills.as_ref()
    }

    /// Start a load and return its generation. A refresh keeps the rows that
    /// are already shown (DESIGN.md: background refresh does not clear lists).
    pub fn begin_load(&mut self) -> u64 {
        self.generation += 1;
        if !matches!(self.state, CentralListState::Loaded(_)) {
            self.state = CentralListState::Loading;
        }
        self.generation
    }

    /// Apply a finished load. Returns `false` (and changes nothing) for a stale
    /// generation.
    pub fn finish_load(
        &mut self,
        generation: u64,
        result: Result<Vec<CentralSkillSummary>, String>,
    ) -> bool {
        if generation != self.generation {
            return false;
        }
        self.state = match result {
            Ok(skills) => {
                let names: Arc<[String]> = skills.iter().map(|skill| skill.name.clone()).collect();
                self.skills = Some(skills.into());
                CentralListState::Loaded(names)
            }
            Err(message) => CentralListState::Failed(message),
        };
        true
    }
}

type LoadFuture = Pin<Box<dyn Future<Output = Result<Vec<CentralSkillSummary>, String>> + Send>>;

/// Produces the Central skills. Runs on the core runtime.
pub type CentralSource = Arc<dyn Fn() -> LoadFuture + Send + Sync>;

/// The real source: the shared [`CoreState`] (opened once, migrations and
/// seeding exactly as 1.x does at startup); reads the list through the
/// `get_central_skills` runtime boundary of `OperationRunner`.
pub fn core_source(core: CoreState) -> CentralSource {
    Arc::new(move || {
        let core = core.clone();
        Box::pin(async move {
            let state = core.get().await?;
            let skills = OperationRunner::boundary("get_central_skills", None, async {
                central_skills::get_central_skills_impl(&state.db)
                    .await
                    .map_err(|error| error.to_string())
            })
            .await
            .map_err(|error| error.message)?;
            Ok(skills
                .into_iter()
                .map(|skill| CentralSkillSummary {
                    id: skill.id,
                    name: skill.name,
                    description: skill.description,
                })
                .collect())
        })
    })
}

/// The Central list entity.
pub struct CentralModel {
    progress: progress::Progress,
    progress_pending: bool,
    list: CentralList,
    source: CentralSource,
    load_task: Option<Task<()>>,
}

impl CentralModel {
    pub fn new(source: CentralSource, cx: &mut Context<Self>) -> Self {
        let mut model = Self {
            progress: progress::Progress::default(),
            progress_pending: false,
            list: CentralList::default(),
            source,
            load_task: None,
        };
        model.reload(cx);
        model
    }

    pub fn state(&self) -> &CentralListState {
        self.list.state()
    }

    /// The loaded skills for global search; `None` before the first load.
    pub fn skills(&self) -> Option<&Arc<[CentralSkillSummary]>> {
        self.list.skills()
    }

    pub fn progress(&self) -> Option<(f32, bool)> {
        self.progress.line()
    }

    /// Multiple events in one frame update the same line. Only schedule a
    /// notification while a changed line is waiting to be drawn.
    pub fn on_progress(
        &mut self,
        event: &skillport_core::events::CoreEvent,
        cx: &mut Context<Self>,
    ) {
        let previous = self.progress();
        self.progress.receive(event);
        if self.progress_pending || self.progress() == previous {
            return;
        }
        let Some(window) = cx.windows().into_iter().next() else {
            return;
        };
        let model = cx.entity().downgrade();
        self.progress_pending = window
            .update(cx, |_, window, _| {
                window.on_next_frame(move |_, cx| {
                    model
                        .update(cx, |this, cx| {
                            this.progress_pending = false;
                            cx.notify();
                        })
                        .ok();
                });
            })
            .is_ok();
    }

    /// Start a load. Replacing the previous task aborts its core work.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let generation = self.list.begin_load();
        let load = spawn_core(cx, (self.source)());
        self.load_task = Some(cx.spawn(async move |this, cx| {
            let result = match load.await {
                Ok(result) => result,
                Err(error) => Err(error.to_string()),
            };
            let _ = this.update(cx, |model, cx| {
                if model.list.finish_load(generation, result) {
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
