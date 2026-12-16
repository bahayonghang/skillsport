//! The one core `AppState` of the desktop process.
//!
//! The app creates it [`CoreState::pending`]: the start-up attempt
//! (`crate::startup`) opens, migrates and checks the database on the core
//! runtime and [`CoreState::install`]s the ready state; until then every
//! [`CoreState::get`] waits. While start-up needs recovery nothing is
//! installed and the models simply keep waiting (their skeletons stay up
//! behind the recovery view). Tests use [`CoreState::new`], which opens its
//! database lazily on first use.
//!
//! Every model shares the same pool, and reaches settings and other domains
//! only through `skillport_core::operations` (no SQL in the shell).

use std::path::PathBuf;
use std::sync::Arc;

use skillport_core::db;
use skillport_core::secrets::SystemSecretStore;
use skillport_core::AppState;
use tokio::sync::{watch, OnceCell};

/// Cheap to clone; every clone shares the same state.
#[derive(Clone)]
pub struct CoreState {
    inner: Arc<Inner>,
}

struct Inner {
    /// `Some`: open this database on first use (tests).
    lazy_path: Option<PathBuf>,
    state: OnceCell<Arc<AppState>>,
    /// Flips to `true` once `state` is set.
    installed: watch::Sender<bool>,
}

impl CoreState {
    /// Opens `db_path` itself the first time a model needs it (tests).
    pub fn new(db_path: PathBuf) -> Self {
        Self::with(Some(db_path))
    }

    /// Waits for [`CoreState::install`] (the start-up attempt).
    pub fn pending() -> Self {
        Self::with(None)
    }

    fn with(lazy_path: Option<PathBuf>) -> Self {
        Self {
            inner: Arc::new(Inner {
                lazy_path,
                state: OnceCell::new(),
                installed: watch::Sender::new(false),
            }),
        }
    }

    /// Install the ready state; `false` when one is already installed.
    pub fn install(&self, state: AppState) -> bool {
        let installed = self.inner.state.set(Arc::new(state)).is_ok();
        if installed {
            self.inner.installed.send_replace(true);
        }
        installed
    }

    /// The state: opened on first use, or waited for until installed. Must run
    /// on the core runtime.
    ///
    /// The lazy secret store is the production `SystemSecretStore`;
    /// constructing it touches no credential, and only domains that need a
    /// secret ever call it.
    pub async fn get(&self) -> Result<Arc<AppState>, String> {
        if let Some(state) = self.inner.state.get() {
            return Ok(state.clone());
        }
        let Some(db_path) = &self.inner.lazy_path else {
            let mut installed = self.inner.installed.subscribe();
            installed
                .wait_for(|installed| *installed)
                .await
                .map_err(|error| error.to_string())?;
            return self
                .inner
                .state
                .get()
                .cloned()
                .ok_or_else(|| "the app state was not installed".to_string());
        };
        self.inner
            .state
            .get_or_try_init(|| async {
                crate::perf::mark("db-open-start");
                let pool = db::open_database(db_path)
                    .await
                    .map_err(|error| error.to_string())?;
                crate::perf::mark("db-open-done");
                Ok(Arc::new(AppState::new(
                    pool,
                    Arc::new(SystemSecretStore::default()),
                )))
            })
            .await
            .cloned()
    }
}

#[cfg(test)]
mod tests;
