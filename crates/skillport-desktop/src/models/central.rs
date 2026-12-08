//! `CentralModel`: the Central Skills list read through `OperationRunner`.
//!
//! W0 keeps only names. The state machine ([`CentralList`]) is pure so it can
//! be tested without GPUI; the entity wires it to the bridge.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

use gpui::{Context, Task};
use skillport_core::db::{self, DbPool};
use skillport_core::services::central_skills;
use skillport_core::OperationRunner;
use tokio::sync::OnceCell;

use crate::bridge::spawn_core;

/// What the list shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CentralListState {
    Loading,
    Loaded(Arc<[String]>),
    Failed(String),
}

/// Load bookkeeping: every load gets a generation, and only the result of the
/// newest load is applied, so a slow stale load can never overwrite a newer one.
#[derive(Debug)]
pub struct CentralList {
    state: CentralListState,
    generation: u64,
}

impl Default for CentralList {
    fn default() -> Self {
        Self {
            state: CentralListState::Loading,
            generation: 0,
        }
    }
}

impl CentralList {
    pub fn state(&self) -> &CentralListState {
        &self.state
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
    pub fn finish_load(&mut self, generation: u64, result: Result<Vec<String>, String>) -> bool {
        if generation != self.generation {
            return false;
        }
        self.state = match result {
            Ok(names) => CentralListState::Loaded(names.into()),
            Err(message) => CentralListState::Failed(message),
        };
        true
    }
}

type LoadFuture = Pin<Box<dyn Future<Output = Result<Vec<String>, String>> + Send>>;

/// Produces Central skill names. Runs on the core runtime.
pub type CentralSource = Arc<dyn Fn() -> LoadFuture + Send + Sync>;

/// The real source: opens the SQLite database once (migrations and seeding
/// exactly as 1.x does at startup) and reads the list through the
/// `get_central_skills` runtime boundary of `OperationRunner`.
pub fn core_source(db_path: PathBuf) -> CentralSource {
    let pool: Arc<OnceCell<DbPool>> = Arc::new(OnceCell::new());
    Arc::new(move || {
        let pool = pool.clone();
        let db_path = db_path.clone();
        Box::pin(async move {
            let pool = pool
                .get_or_try_init(|| db::open_database(&db_path))
                .await
                .map_err(|error| error.to_string())?;
            let skills = OperationRunner::boundary("get_central_skills", None, async {
                central_skills::get_central_skills_impl(pool)
                    .await
                    .map_err(|error| error.to_string())
            })
            .await
            .map_err(|error| error.message)?;
            Ok(skills.into_iter().map(|skill| skill.name).collect())
        })
    })
}

/// The Central list entity.
pub struct CentralModel {
    list: CentralList,
    source: CentralSource,
    load_task: Option<Task<()>>,
}

impl CentralModel {
    pub fn new(source: CentralSource, cx: &mut Context<Self>) -> Self {
        let mut model = Self {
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
