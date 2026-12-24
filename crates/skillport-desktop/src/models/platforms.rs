//! `PlatformModel`: agents, per-platform skill counts, the Collections count
//! and the background scan (the sidebar part of 1.x `stores/platformStore.ts`:
//! `hydrateShell` + `refreshScanInBackground`).
//!
//! First load reads the bootstrap snapshot (cached counts, shown at once);
//! then a full scan runs in the background and a second snapshot replaces the
//! counts. During the first load the sidebar shows skeleton rows; during the
//! background scan only a small spinner on the section title (`DESIGN.md`
//! "Sidebar" 加载).

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Entity, Task};
use skillport_core::ipc_error::IpcError;
use skillport_core::operations;
use skillport_core::services::agents::AgentWithStatus;
use skillport_core::services::dashboard::ScanState;

use super::core_future::{state_error, task_error, CoreFuture};
use crate::bridge::spawn_core;
use crate::core_state::CoreState;
use crate::views::platform_targets::CategoryVisibility;

pub mod catalog;

/// The setting 1.x stores the category filter under.
pub use skillport_core::services::agents::visibility::CATEGORY_VISIBILITY_KEY;
const CENTRAL_ID: &str = "central";

/// What the sidebar needs from one bootstrap snapshot.
#[derive(Debug, Clone, Default)]
pub struct PlatformSnapshot {
    pub agents: Vec<AgentWithStatus>,
    pub counts: HashMap<String, usize>,
    pub collection_count: usize,
    pub last_scan_at: Option<String>,
    pub scan_state: Option<ScanState>,
    /// Raw `platform_category_visibility`.
    pub visibility: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlatformPhase {
    /// First load: nothing to show yet.
    Loading,
    Ready,
    /// The first snapshot failed (a later scan failure keeps the old data).
    Failed(IpcError),
}

/// Where the data comes from. Futures run on the core runtime.
pub trait PlatformSource: Send + Sync + 'static {
    fn snapshot(&self) -> CoreFuture<PlatformSnapshot>;
    /// Scan every platform directory of the active target into the database.
    fn scan(&self) -> CoreFuture<()>;
}

/// `operations::bootstrap` / `settings` / `scanner` on the shared core state.
pub struct CorePlatformSource {
    core: CoreState,
}

impl CorePlatformSource {
    pub fn new(core: CoreState) -> Self {
        Self { core }
    }
}

impl PlatformSource for CorePlatformSource {
    fn snapshot(&self) -> CoreFuture<PlatformSnapshot> {
        let core = self.core.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            let snapshot = operations::bootstrap::get_bootstrap_snapshot(&state).await?;
            let visibility =
                operations::settings::get_setting(&state, CATEGORY_VISIBILITY_KEY.to_string())
                    .await
                    .unwrap_or(None);
            Ok(PlatformSnapshot {
                agents: snapshot.agents,
                counts: snapshot.cached_skill_counts,
                collection_count: snapshot.collection_count,
                last_scan_at: snapshot.last_scan_at,
                scan_state: Some(snapshot.scan_state),
                visibility,
            })
        })
    }

    fn scan(&self) -> CoreFuture<()> {
        let core = self.core.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            operations::scanner::scan_all_skills(&state)
                .await
                .map(|_| ())
        })
    }
}

async fn scan_and_reload(
    source: &dyn PlatformSource,
    target: Option<&str>,
) -> Result<PlatformSnapshot, IpcError> {
    let refresh = async {
        source.scan().await?;
        source.snapshot().await
    };
    match target {
        Some(id) => skillport_core::AppState::for_target(id, refresh).await,
        None => refresh.await,
    }
}

/// An accepted post-scan snapshot, not the initial cached counts.
pub struct Scanned;
impl gpui::EventEmitter<Scanned> for PlatformModel {}

pub struct PlatformModel {
    phase: PlatformPhase,
    snapshot: PlatformSnapshot,
    visibility: CategoryVisibility,
    refreshing: bool,
    source: Arc<dyn PlatformSource>,
    generation: u64,
    task: Option<Task<()>>,
}

impl PlatformModel {
    /// Create the entity and start the first load plus background scan.
    pub fn create(source: Arc<dyn PlatformSource>, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let mut model = Self {
                phase: PlatformPhase::Loading,
                snapshot: PlatformSnapshot::default(),
                visibility: CategoryVisibility::default(),
                refreshing: false,
                source,
                generation: 0,
                task: None,
            };
            model.reload(cx);
            model
        })
    }

    pub fn phase(&self) -> &PlatformPhase {
        &self.phase
    }

    pub fn agents(&self) -> &[AgentWithStatus] {
        &self.snapshot.agents
    }

    pub fn counts(&self) -> &HashMap<String, usize> {
        &self.snapshot.counts
    }

    pub fn visibility(&self) -> CategoryVisibility {
        self.visibility
    }

    pub fn last_scan_at(&self) -> Option<&str> {
        self.snapshot.last_scan_at.as_deref()
    }

    pub fn scan_state(&self) -> ScanState {
        self.snapshot.scan_state.unwrap_or(ScanState::Idle)
    }

    /// Central Skills count (`None` before the first snapshot).
    pub fn central_count(&self) -> Option<usize> {
        (self.phase == PlatformPhase::Ready)
            .then(|| self.snapshot.counts.get(CENTRAL_ID).copied().unwrap_or(0))
    }

    pub fn collection_count(&self) -> Option<usize> {
        (self.phase == PlatformPhase::Ready).then_some(self.snapshot.collection_count)
    }

    /// A background scan is running (data stays on screen).
    pub fn is_refreshing(&self) -> bool {
        self.refreshing
    }

    /// Load from scratch (start-up, target switch): snapshot, then scan.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        self.phase = PlatformPhase::Loading;
        self.snapshot = PlatformSnapshot::default();
        self.refreshing = false;
        self.run(true, None, cx);
        cx.notify();
    }

    /// Scan again and refresh the counts, keeping what is shown.
    pub fn rescan(&mut self, cx: &mut Context<Self>) {
        let _ = self.rescan_for(None, cx);
    }

    pub(crate) fn rescan_for(&mut self, target: Option<String>, cx: &mut Context<Self>) -> bool {
        if self.refreshing || self.phase == PlatformPhase::Loading {
            return false;
        }
        self.generation += 1;
        self.run(false, target, cx);
        cx.notify();
        true
    }

    fn run(&mut self, first: bool, target: Option<String>, cx: &mut Context<Self>) {
        let generation = self.generation;
        let source = self.source.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            if first {
                let snapshot = cx.update(|cx| spawn_core(cx, source.snapshot()));
                let result = snapshot.await.unwrap_or_else(|_| Err(task_error()));
                let ok = this
                    .update(cx, |model, cx| model.apply(generation, result, true, cx))
                    .unwrap_or(false);
                if !ok {
                    return;
                }
            }
            let refresh = cx.update(|cx| {
                spawn_core(cx, async move {
                    scan_and_reload(source.as_ref(), target.as_deref()).await
                })
            });
            let result = refresh.await.unwrap_or_else(|_| Err(task_error()));
            let _ = this.update(cx, |model, cx| model.apply(generation, result, false, cx));
        }));
        if !first {
            self.refreshing = true;
        }
    }

    /// Apply a snapshot; returns whether the next step should run.
    fn apply(
        &mut self,
        generation: u64,
        result: Result<PlatformSnapshot, IpcError>,
        first: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if generation != self.generation {
            return false;
        }
        let ok = match result {
            Ok(snapshot) => {
                self.visibility =
                    CategoryVisibility::resolve(snapshot.visibility.as_deref(), &snapshot.agents);
                self.snapshot = snapshot;
                self.phase = PlatformPhase::Ready;
                true
            }
            Err(error) => {
                self.snapshot.scan_state = Some(ScanState::Error);
                tracing::warn!(code = %error.code, "Platform snapshot or scan failed");
                if self.phase == PlatformPhase::Loading {
                    self.phase = PlatformPhase::Failed(error);
                }
                false
            }
        };
        // After the first snapshot the scan runs in the background.
        self.refreshing = first && ok;
        if !first && ok {
            cx.emit(Scanned);
        }
        cx.notify();
        ok
    }
}

#[cfg(test)]
mod tests;
