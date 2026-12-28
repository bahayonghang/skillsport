//! `CentralModel`: the Central Skills list read through `OperationRunner`.
//!
//! Full active-target snapshots back the page and a stable summary index
//! backs the global palette. Both advance with the same generation.

pub mod clear;
pub mod progress;
pub(crate) mod tags;

pub mod library;
pub mod management;
pub(crate) mod transfer;
pub mod updates;

use std::collections::HashSet;
use std::future::Future;
use std::sync::Arc;

use gpui::{Context, Task};
use library::{Edit, Library};
use skillport_core::ipc_error::IpcError;

use super::core_future::{state_error, task_error, CoreFuture};
use crate::bridge::spawn_core;
use crate::core_state::CoreState;
use crate::views::central::InitialList;

/// What the list shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CentralListState {
    Loading,
    Loaded(Arc<[String]>),
    Failed(IpcError),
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

/// Build both read models together, outside the UI thread on production loads.
struct SummaryIndex {
    skills: Arc<[CentralSkillSummary]>,
    names: Arc<[String]>,
}

impl SummaryIndex {
    fn new(skills: Arc<[CentralSkillSummary]>) -> Self {
        let names = skills.iter().map(|skill| skill.name.clone()).collect();
        Self { skills, names }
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
        result: Result<Vec<CentralSkillSummary>, IpcError>,
    ) -> bool {
        if generation != self.generation {
            return false;
        }
        self.apply(result.map(|skills| SummaryIndex::new(skills.into())));
        true
    }

    fn apply(&mut self, result: Result<SummaryIndex, IpcError>) {
        self.state = match result {
            Ok(index) => {
                self.skills = Some(index.skills);
                CentralListState::Loaded(index.names)
            }
            Err(message) => CentralListState::Failed(message),
        };
    }
}

fn next_job_id(prefix: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQUENCE: AtomicU64 = AtomicU64::new(1);
    format!(
        "{prefix}-{}-{}",
        std::process::id(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    )
}

/// Produces the Central skills. Runs on the core runtime.
pub type CentralSource = Arc<dyn Fn() -> CoreFuture<Library> + Send + Sync>;

pub fn core_source(core: CoreState) -> CentralSource {
    Arc::new(move || {
        let core = core.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            Library::load(&state).await
        })
    })
}

/// Published only for a completed, current-generation readback.
pub struct LibraryLoaded(pub Arc<Library>);
impl gpui::EventEmitter<LibraryLoaded> for CentralModel {}

pub struct Edited(pub Result<(), skillport_core::ipc_error::IpcError>);
impl gpui::EventEmitter<Edited> for CentralModel {}

/// An update check or an AI tagging job has finished writing its results.
pub struct SummaryChanged;
impl gpui::EventEmitter<SummaryChanged> for CentralModel {}

/// The Central list entity.
pub struct CentralModel {
    pub(crate) tagging: tags::Batch,
    core: Option<CoreState>,
    library: Option<Arc<Library>>,
    initial: Option<InitialList>,
    installed_count: usize,
    editing: bool,
    mutating: bool,
    projecting: bool,
    toggling: HashSet<(String, String)>,
    reconciling: HashSet<(String, String)>,
    toggling_version: u64,
    target_epoch: u64,
    update_request: u64,
    update_kind: Option<updates::Kind>,
    progress: progress::Progress,
    events: Arc<dyn skillport_core::events::EventSink>,
    progress_pending: bool,
    list: CentralList,
    source: CentralSource,
    load_task: Option<Task<()>>,
}

impl CentralModel {
    /// Start only the first read before GPUI exists. The initializer owns the
    /// abort-on-drop handle; after attachment the usual generation owns it.
    pub(crate) fn preload(core: CoreState) -> impl FnOnce(&mut Context<Self>) -> Self {
        let pending = skillport_core::runtime::spawn({
            let core = core.clone();
            async move {
                let state = core.get().await.map_err(state_error)?;
                Library::prefetch(&state).await
            }
        });
        move |cx| {
            let mut model = Self::unloaded(core_source(core.clone()));
            model.core = Some(core.clone());
            let first = async move {
                let snapshot = pending.await.map_err(|_| task_error())??;
                let state = core.get().await.map_err(state_error)?;
                Library::attach(&state, snapshot).await
            };
            model.load(first, cx);
            model
        }
    }

    pub fn production(core: CoreState, cx: &mut Context<Self>) -> Self {
        let mut model = Self::new(core_source(core.clone()), cx);
        model.core = Some(core);
        model
    }

    pub fn library(&self) -> Option<&Arc<Library>> {
        self.library.as_ref()
    }

    pub(crate) fn take_initial(&mut self, library: &Arc<Library>) -> Option<InitialList> {
        if Arc::ptr_eq(self.library.as_ref()?, library) {
            self.initial.take()
        } else {
            None
        }
    }

    pub(crate) fn installed_count(&self) -> usize {
        self.installed_count
    }

    pub fn editing(&self) -> bool {
        self.editing
    }

    pub fn projecting(&self) -> bool {
        self.projecting
    }

    pub fn set_projecting(&mut self, projecting: bool, cx: &mut Context<Self>) {
        if self.projecting != projecting {
            self.projecting = projecting;
            cx.notify();
        }
    }

    pub fn toggling_version(&self) -> u64 {
        self.toggling_version
    }

    pub fn active_toggles(&self) -> HashSet<(String, String)> {
        self.toggling
            .iter()
            .chain(&self.reconciling)
            .cloned()
            .collect()
    }

    pub fn edit(&mut self, edit: Edit, target: String, cx: &mut Context<Self>) {
        if self.editing || self.library.as_ref().is_none_or(|lib| lib.target != target) {
            return;
        }
        let Some(core) = self.core.clone() else {
            return;
        };
        self.editing = true;
        cx.notify();
        let operation = spawn_core(cx, async move {
            let state = core.get().await.map_err(state_error)?;
            edit.apply(&state, &target).await
        });
        cx.spawn(async move |this, cx| {
            let result = operation.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |model, cx| {
                model.editing = false;
                if result.is_ok() {
                    model.reload(cx);
                }
                cx.emit(Edited(result));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn new(source: CentralSource, cx: &mut Context<Self>) -> Self {
        let mut model = Self::unloaded(source);
        model.reload(cx);
        model
    }

    fn unloaded(source: CentralSource) -> Self {
        Self {
            tagging: Default::default(),
            core: None,
            library: None,
            initial: None,
            installed_count: 0,
            editing: false,
            mutating: false,
            projecting: false,
            toggling: HashSet::new(),
            reconciling: HashSet::new(),
            toggling_version: 0,
            target_epoch: 0,
            update_request: 0,
            update_kind: None,
            progress: progress::Progress::default(),
            events: Arc::new(skillport_core::events::NoopEventSink),
            progress_pending: false,
            list: CentralList::default(),
            source,
            load_task: None,
        }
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

    pub fn active_job(&self) -> Option<(usize, usize)> {
        self.progress.active_job()
    }

    /// Multiple events in one frame update the same line. Only schedule a
    /// notification while a changed line is waiting to be drawn.
    pub fn on_progress(
        &mut self,
        event: &skillport_core::events::CoreEvent,
        cx: &mut Context<Self>,
    ) {
        use skillport_core::events::CoreEvent;
        use skillport_core::services::ai_tagging::AiTagProgressStatus;

        let previous = self.progress.clone();
        if let CoreEvent::AiTagProgress(p) = event {
            let job = self.progress.job(progress::Family::Ai);
            if job.id == p.job_id && job.status.active() {
                self.tagging.receive(p);
            }
        }
        self.progress.receive(event);
        if self.progress == previous
            && !matches!(event,CoreEvent::AiTagProgress(p) if self.progress.job(progress::Family::Ai).id==p.job_id)
        {
            return;
        }
        if matches!(event, CoreEvent::SkillUpdateProgress(p) if p.status=="completed")
            || matches!(event, CoreEvent::AiTagProgress(p) if p.status==AiTagProgressStatus::Completed)
        {
            cx.emit(SummaryChanged);
        }
        if self.progress_pending {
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

    /// A target change invalidates even the fallback rows of a failed refresh.
    pub fn reload_for_target(&mut self, cx: &mut Context<Self>) {
        self.target_epoch += 1;
        self.update_kind = None;
        self.tagging = Default::default();
        self.mutating = false;
        self.projecting = false;
        self.toggling.clear();
        self.reconciling.clear();
        self.toggling_version += 1;
        self.list.state = CentralListState::Loading;
        self.list.skills = None;
        self.library = None;
        self.installed_count = 0;
        self.progress = Default::default();
        self.reload(cx);
    }

    /// Start a load. Replacing the previous task aborts its core work.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let read = (self.source)();
        self.load(async move { Ok((read.await?, None)) }, cx);
    }

    fn load(
        &mut self,
        read: impl Future<Output = Result<(Library, Option<InitialList>), IpcError>> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.initial = None;
        let generation = self.list.begin_load();
        let load = spawn_core(cx, async move {
            let (library, initial) = read.await?;
            let mut installed = 0;
            let skills = library
                .rows
                .iter()
                .map(|row| {
                    installed += usize::from(!row.installed.is_empty());
                    CentralSkillSummary {
                        id: row.skill.id.clone(),
                        name: row.skill.name.clone(),
                        description: row.skill.description.clone(),
                    }
                })
                .collect();
            let index = SummaryIndex::new(skills);
            crate::perf::mark("central-index-ready");
            Ok((Arc::new(library), index, installed, initial))
        });
        self.load_task = Some(cx.spawn(async move |this, cx| {
            let result = load.await.unwrap_or_else(|_| Err(task_error()));
            let _ = this.update(cx, |model, cx| {
                if generation != model.list.generation {
                    return;
                }
                let summaries = result.map(|(library, index, installed, initial)| {
                    model.initial = initial;
                    model.installed_count = installed;
                    model.library = Some(library.clone());
                    cx.emit(LibraryLoaded(library));
                    index
                });
                if !model.reconciling.is_empty() {
                    model.reconciling.clear();
                    model.toggling_version += 1;
                }
                model.list.apply(summaries);
                crate::perf::mark("central-published");
                cx.notify();
            });
        }));
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
