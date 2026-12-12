//! Operations scoped to the current Local selection.
mod source;
#[cfg(test)]
mod tests;

use crate::bridge::spawn_core;
use crate::models::core_future::{task_error, CoreFuture};
use crate::views::skills_cli::{Mutation, Selection};
use gpui::{Context, EventEmitter, Task};
use skillport_core::ipc_error::{IpcError, IpcResult};
use skillport_core::services::skills_cli::*;
pub use source::CoreSource;
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

pub trait Source: Send + Sync + 'static {
    fn call(&self, job: String, request: Request) -> CoreFuture<Reply>;
}

pub struct Inventory {
    pub snapshot: SkillsCliGlobalSnapshot,
    pub targets: Vec<SkillsCliInstallTarget>,
    pub doctor: IpcResult<SkillsCliDoctorReport>,
    pub recent: Option<Vec<String>>,
}

pub enum Request {
    Load,
    Preview(String),
    Document(String),
    Reveal(String),
    Export {
        path: String,
        inventory: Arc<Inventory>,
        selected: Option<HashSet<String>>,
    },
    Install(Selection),
    Plan(Vec<String>),
    Remove(String, bool),
    Placement(Mutation, Vec<SkillsCliPlacementBatchItem>, usize),
    Check,
    Verify(Vec<String>),
    Apply(String, Vec<SkillsCliApplySelection>),
    Recover(String),
    Cancel,
}

pub enum Reply {
    Loaded(Arc<Inventory>, IpcResult<SkillsCliUpdateInventory>),
    Preview(SkillsCliSourcePreview),
    Document(SkillsCliSkillDoc),
    Plans(Vec<SkillsCliRemovePlan>),
    Revealed,
    Exported(bool),
    Installed(SkillsCliAddResult, Option<IpcError>),
    Placed(Mutation, SkillsCliPlacementMutationOutcome, usize),
    Updated(SkillsCliUpdateInventory),
    Changed(Vec<String>),
    Cancelled,
}

#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Job {
    Load,
    Read,
    Preview,
    Plan,
    Install,
    Place,
    Remove,
    Check,
    Apply,
    Recover,
    Verify,
    Export,
}

impl Request {
    fn kind(&self) -> Job {
        match self {
            Self::Load => Job::Load,
            Self::Preview(_) => Job::Preview,
            Self::Document(_) | Self::Reveal(_) | Self::Cancel => Job::Read,
            Self::Plan(_) => Job::Plan,
            Self::Install(_) => Job::Install,
            Self::Placement(..) => Job::Place,
            Self::Remove(..) => Job::Remove,
            Self::Check => Job::Check,
            Self::Verify(_) => Job::Verify,
            Self::Apply(..) => Job::Apply,
            Self::Recover(_) => Job::Recover,
            Self::Export { .. } => Job::Export,
        }
    }
    fn names(&self) -> Vec<String> {
        match self {
            Self::Remove(name, _) => vec![name.clone()],
            Self::Apply(_, items) => items.iter().map(|i| i.skill_name.clone()).collect(),
            _ => vec![],
        }
    }
}

pub enum Outcome {
    Done(Reply),
    Batch {
        kind: Job,
        succeeded: usize,
        failed: Vec<(String, IpcError)>,
    },
    Failed(Job, IpcError),
}

struct Running {
    id: String,
    kind: Job,
    names: Vec<String>,
    _task: Task<()>,
}

#[derive(Default)]
struct Batch {
    queued: VecDeque<Request>,
    succeeded: usize,
    failed: Vec<(String, IpcError)>,
}

pub struct SkillsCliModel {
    source: Arc<dyn Source>,
    pub local: bool,
    pub data: Option<Arc<Inventory>>,
    pub updates: Option<Arc<SkillsCliUpdateInventory>>,
    pub load_error: Option<IpcError>,
    pub updates_error: Option<IpcError>,
    pub progress: Option<SkillsCliUpdateProgress>,
    pending_progress: Option<SkillsCliUpdateProgress>,
    running: Option<Running>,
    cancelling: Option<Task<()>>,
    batch: Batch,
}

impl EventEmitter<Outcome> for SkillsCliModel {}

impl SkillsCliModel {
    pub fn new(source: Arc<dyn Source>) -> Self {
        Self {
            source,
            local: false,
            data: None,
            updates: None,
            load_error: None,
            updates_error: None,
            progress: None,
            pending_progress: None,
            running: None,
            cancelling: None,
            batch: Batch::default(),
        }
    }

    pub fn set_local(&mut self, local: bool, cx: &mut Context<Self>) {
        if self.local == local {
            return;
        }
        if let Some(active) = self.running.take() {
            // Do not drop a mutation's guard while its blocking work is still running.
            // Its eventual completion cannot match a future job ID.
            if !matches!(
                active.kind,
                Job::Read | Job::Load | Job::Plan | Job::Preview
            ) {
                active._task.detach();
            }
        }
        *self = Self::new(self.source.clone());
        self.local = local;
        cx.notify();
    }

    pub fn job(&self) -> Option<Job> {
        self.running.as_ref().map(|r| r.kind)
    }
    pub fn job_id(&self) -> Option<&str> {
        self.running.as_ref().map(|r| r.id.as_str())
    }
    pub fn on_progress(&mut self, event: &SkillsCliUpdateProgress, cx: &mut Context<Self>) {
        if !self.local
            || self.job_id() != Some(&event.job_id)
            || !matches!(self.job(), Some(Job::Check | Job::Apply))
            || self
                .pending_progress
                .as_ref()
                .or(self.progress.as_ref())
                .is_some_and(|p| p.terminal_status.is_some())
        {
            return;
        }
        // Keep the last sample, including a terminal failure, until the next frame.
        if self.pending_progress.replace(event.clone()).is_some() {
            return;
        }
        let Some(window) = cx.windows().into_iter().next() else {
            self.flush_progress(cx);
            return;
        };
        let job = event.job_id.clone();
        let this = cx.entity().downgrade();
        cx.defer(move |cx| {
            let model = this.clone();
            if window
                .update(cx, |_, window, _| {
                    window.on_next_frame(move |_, cx| {
                        model
                            .update(cx, |m, cx| {
                                if m.job_id() == Some(job.as_str()) {
                                    m.flush_progress(cx);
                                }
                            })
                            .ok();
                    });
                })
                .is_err()
            {
                this.update(cx, |m, cx| m.flush_progress(cx)).ok();
            }
        });
    }

    fn flush_progress(&mut self, cx: &mut Context<Self>) {
        if let Some(event) = self.pending_progress.take() {
            self.progress = Some(event);
            cx.notify();
        }
    }

    pub fn dismiss_reads(&mut self, cx: &mut Context<Self>) {
        if matches!(self.job(), Some(Job::Read | Job::Plan | Job::Preview)) {
            self.running = None;
            cx.notify();
        }
    }

    pub fn run(&mut self, request: Request, cx: &mut Context<Self>) -> bool {
        self.run_all(vec![request], cx)
    }

    pub fn run_all(&mut self, requests: Vec<Request>, cx: &mut Context<Self>) -> bool {
        if !self.local || self.running.is_some() || requests.is_empty() {
            return false;
        }
        self.batch = Batch {
            queued: requests.into(),
            ..Default::default()
        };
        self.next(cx);
        true
    }

    fn next(&mut self, cx: &mut Context<Self>) {
        static SERIAL: AtomicU64 = AtomicU64::new(1);
        let Some(request) = self.batch.queued.pop_front() else {
            return;
        };
        let id = format!("desktop-skills-{}", SERIAL.fetch_add(1, Ordering::Relaxed));
        let kind = request.kind();
        let names = request.names();
        let future = spawn_core(cx, self.source.call(id.clone(), request));
        let current = id.clone();
        let task = cx.spawn(async move |this, cx| {
            let reply = future.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |m, cx| {
                if m.job_id() == Some(&current) {
                    m.finish(reply, cx);
                }
            })
            .ok();
        });
        self.running = Some(Running {
            id,
            kind,
            names,
            _task: task,
        });
        self.pending_progress = None;
        self.progress = None;
        cx.notify();
    }

    fn finish(&mut self, reply: IpcResult<Reply>, cx: &mut Context<Self>) {
        let Some(active) = self.running.take() else {
            return;
        };
        self.cancelling = None;
        self.pending_progress = None;
        self.progress = None;
        let kind = active.kind;
        if matches!(kind, Job::Apply | Job::Remove) {
            match reply {
                Ok(Reply::Changed(names)) => self.batch.succeeded += names.len(),
                Err(error) => self
                    .batch
                    .failed
                    .extend(active.names.into_iter().map(|name| (name, error.clone()))),
                _ => {}
            }
            if !self.batch.queued.is_empty() {
                self.next(cx);
                return;
            }
            let completed = std::mem::take(&mut self.batch);
            cx.emit(Outcome::Batch {
                kind,
                succeeded: completed.succeeded,
                failed: completed.failed,
            });
            self.run(Request::Load, cx);
            return;
        }
        match reply {
            Ok(Reply::Loaded(data, updates)) => {
                self.load_error = None;
                self.data = Some(data);
                self.set_updates(updates);
            }
            Ok(Reply::Updated(updates)) => self.set_updates(Ok(updates)),
            Ok(other) => {
                cx.emit(Outcome::Done(other));
                if matches!(kind, Job::Install | Job::Place | Job::Recover) {
                    self.run(Request::Load, cx);
                }
            }
            Err(error) => {
                if kind == Job::Load {
                    self.load_error = Some(error.clone());
                }
                cx.emit(Outcome::Failed(kind, error));
                if matches!(
                    kind,
                    Job::Check | Job::Verify | Job::Recover | Job::Place | Job::Install
                ) {
                    self.run(Request::Load, cx);
                }
            }
        }
        cx.notify();
    }

    fn set_updates(&mut self, updates: IpcResult<SkillsCliUpdateInventory>) {
        match updates {
            Ok(data) => {
                self.updates = Some(Arc::new(data));
                self.updates_error = None;
            }
            Err(error) => {
                self.updates = None;
                self.updates_error = Some(error);
            }
        }
    }

    pub fn cancelling(&self) -> bool {
        self.cancelling.is_some()
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.cancelling.is_some()
            || !matches!(
                self.job(),
                Some(Job::Check | Job::Apply | Job::Install | Job::Verify)
            )
        {
            return;
        }
        let Some(id) = self.job_id().map(String::from) else {
            return;
        };
        self.batch.queued.clear();
        let future = spawn_core(cx, self.source.call(id.clone(), Request::Cancel));
        self.cancelling = Some(cx.spawn(async move |this, cx| {
            let result = future.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |m, cx| {
                if m.job_id() != Some(&id) {
                    return;
                }
                if let Err(error) = result {
                    m.cancelling = None;
                    cx.notify();
                    cx.emit(Outcome::Failed(Job::Read, error));
                }
            })
            .ok();
        }));
        cx.notify();
    }
}
