//! `DataWatchModel`: reloads the lists when another process changed the
//! database (the 2.0 counterpart of 1.x `stores/externalChangeWatcher.ts`).
//!
//! The first read records the baseline and reloads nothing. Each window
//! activation schedules a read after [`DEBOUNCE`]; when the marker moved, the
//! model emits [`DataChanged`] and the shell reloads Central and the
//! projects. A failed read keeps the last marker and the current lists.

use std::sync::Arc;
use std::time::Duration;

use gpui::{App, AppContext as _, Context, Entity, EventEmitter, Task};
use skillport_core::operations;

use super::core_future::{state_error, CoreFuture};
use crate::bridge::spawn_core;
use crate::core_state::CoreState;

/// Same as 1.x `DEBOUNCE_MS`.
pub const DEBOUNCE: Duration = Duration::from_millis(300);

/// Reads the data change marker. Futures run on the core runtime.
pub trait MarkerSource: Send + Sync + 'static {
    fn marker(&self) -> CoreFuture<i64>;
}

/// `operations::logs::get_data_change_marker` on the shared core state.
pub struct CoreMarkerSource {
    core: CoreState,
}

impl CoreMarkerSource {
    pub fn new(core: CoreState) -> Self {
        Self { core }
    }
}

impl MarkerSource for CoreMarkerSource {
    fn marker(&self) -> CoreFuture<i64> {
        let core = self.core.clone();
        Box::pin(async move {
            let state = core.get().await.map_err(state_error)?;
            operations::logs::get_data_change_marker(&state)
                .await
                .map(|marker| marker.0)
        })
    }
}

/// The last marker seen (pure).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MarkerBaseline {
    last: Option<i64>,
}

impl MarkerBaseline {
    /// Record `marker`; `true` when a refreshing read saw it move.
    pub fn observe(&mut self, marker: i64, refresh_if_changed: bool) -> bool {
        let previous = self.last.replace(marker);
        refresh_if_changed && previous.is_some_and(|previous| previous != marker)
    }

    pub fn last(&self) -> Option<i64> {
        self.last
    }
}

/// Another process changed the data: reload the lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataChanged;

pub struct DataWatchModel {
    baseline: MarkerBaseline,
    source: Arc<dyn MarkerSource>,
    debounce: Option<Task<()>>,
    read: Option<Task<()>>,
}

impl EventEmitter<DataChanged> for DataWatchModel {}

impl DataWatchModel {
    /// Create the model and read the baseline.
    pub fn create(source: Arc<dyn MarkerSource>, cx: &mut App) -> Entity<Self> {
        cx.new(|cx: &mut Context<Self>| {
            let mut model = Self {
                baseline: MarkerBaseline::default(),
                source,
                debounce: None,
                read: None,
            };
            model.read(false, cx);
            model
        })
    }

    pub fn baseline(&self) -> MarkerBaseline {
        self.baseline
    }

    /// The window became active: read the marker after [`DEBOUNCE`]. A newer
    /// call restarts the wait.
    pub fn schedule(&mut self, cx: &mut Context<Self>) {
        self.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            let _ = this.update(cx, |model: &mut Self, cx| model.read(true, cx));
        }));
    }

    fn read(&mut self, refresh_if_changed: bool, cx: &mut Context<Self>) {
        let marker = spawn_core(cx, self.source.marker());
        self.read = Some(cx.spawn(async move |this, cx| {
            let Ok(Ok(marker)) = marker.await else {
                return;
            };
            let _ = this.update(cx, |model: &mut Self, cx| {
                if model.baseline.observe(marker, refresh_if_changed) {
                    cx.emit(DataChanged);
                }
            });
        }));
    }
}

#[cfg(test)]
mod tests;
