//! One live platform route. Dropping it cancels pending reads. Operations
//! use the observed target even if the active target changes in transit.
use super::{spawn_core, state_error, task_error, App, Context, CoreState, Entity, IpcError, Task};
use crate::views::platform::Rows;
use gpui::AppContext as _;
use skillport_core::{
    ipc_error::IpcResult,
    operations::{skills, targets, usage},
    AppState,
};
use skillport_core::{
    operations::skill_update_inventory as inventory,
    services::central_updates::inventory::{DeletedPlatformCopyGroup, PlatformDuplicateGroup},
};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ScanKind {
    Duplicates,
    Removed,
}

#[derive(Clone)]
pub enum Scan {
    Duplicates(Vec<PlatformDuplicateGroup>),
    Removed(Vec<DeletedPlatformCopyGroup>),
}

pub struct Scanned(pub IpcResult<Scan>);
impl gpui::EventEmitter<Scanned> for Catalog {}

pub struct Refreshed;
impl gpui::EventEmitter<Refreshed> for Catalog {}

pub struct Catalog {
    core: CoreState,
    pub target: String,
    pub agent: String,
    pub rows: Option<Arc<Rows>>,
    pub error: Option<IpcError>,
    load: Option<Task<()>>,
    generation: u64,
    scan: Option<Task<()>>,
    pub scanning: Option<ScanKind>,
}

impl Catalog {
    pub fn create(core: CoreState, target: String, agent: String, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let mut model = Self {
                core,
                target,
                agent,
                rows: None,
                error: None,
                load: None,
                generation: 0,
                scan: None,
                scanning: None,
            };
            model.reload(cx);
            model
        })
    }
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.scan = None;
        self.scanning = None;
        self.generation += 1;
        let generation = self.generation;
        self.error = None;
        let task = spawn_core(
            cx,
            read(self.core.clone(), self.target.clone(), self.agent.clone()),
        );
        self.load = Some(cx.spawn(async move |this, cx| {
            let result = task.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                match result {
                    Ok(rows) => {
                        this.rows = Some(Arc::new(rows));
                        cx.emit(Refreshed);
                    }
                    Err(e) => {
                        this.rows = None;
                        this.error = Some(e);
                    }
                }
                this.load = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}

impl Catalog {
    pub fn scan(&mut self, kind: ScanKind, cx: &mut Context<Self>) {
        if self.scan.is_some() || self.load.is_some() {
            return;
        }
        let generation = self.generation;
        let (core, target, agent) = (self.core.clone(), self.target.clone(), self.agent.clone());
        let work = spawn_core(cx, async move {
            let state = core.get().await.map_err(state_error)?;
            AppState::for_target(&target, async {
                let scope = Some(vec![agent]);
                match kind {
                    ScanKind::Duplicates => {
                        inventory::scan_platform_duplicate_skills(&state, scope)
                            .await
                            .map(Scan::Duplicates)
                    }
                    ScanKind::Removed => inventory::scan_deleted_platform_copies(&state, scope)
                        .await
                        .map(Scan::Removed),
                }
            })
            .await
        });
        self.scanning = Some(kind);
        self.scan = Some(cx.spawn(async move |this, cx| {
            let result = work.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |model, cx| {
                if generation == model.generation {
                    model.scanning = None;
                    model.scan = None;
                    cx.emit(Scanned(result));
                    cx.notify();
                }
            })
            .ok();
        }));
        cx.notify();
    }

    pub fn busy(&self) -> bool {
        self.load.is_some() || self.scan.is_some()
    }
}

async fn read(core: CoreState, target: String, agent: String) -> IpcResult<Rows> {
    let state = core.get().await.map_err(state_error)?;
    AppState::for_target(&target, async {
        let skills = skills::get_skills_by_agent(&state, agent).await?;
        let mut names: Vec<_> = skills.iter().map(|s| s.name.clone()).collect();
        names.sort_unstable();
        names.dedup();
        let recent = usage::usage_get_skill_counts(&state, names.clone(), 30)
            .await
            .unwrap_or_default();
        let history = usage::usage_get_skill_usage_stats(&state, names, None)
            .await
            .ok();
        if targets::get_active_target(&state).await?.id != target {
            return Err(task_error());
        }
        let mut rows = Rows::new(skills);
        rows.recent = recent;
        rows.history = history;
        Ok(rows)
    })
    .await
}
