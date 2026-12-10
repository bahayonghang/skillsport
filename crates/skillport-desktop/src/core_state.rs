//! The one core `AppState` of the desktop process, opened lazily on the core
//! runtime the first time a model needs it.
//!
//! Opening runs the database migrations and seeding exactly as 1.x does at
//! start-up. Every model shares the same pool, and reaches settings and other
//! domains only through `skillport_core::operations` (no SQL in the shell).

use std::path::PathBuf;
use std::sync::Arc;

use skillport_core::db;
use skillport_core::secrets::SystemSecretStore;
use skillport_core::AppState;
use tokio::sync::OnceCell;

/// Cheap to clone; every clone shares the same lazily opened state.
#[derive(Clone)]
pub struct CoreState {
    db_path: PathBuf,
    state: Arc<OnceCell<Arc<AppState>>>,
}

impl CoreState {
    pub fn new(db_path: PathBuf) -> Self {
        Self {
            db_path,
            state: Arc::new(OnceCell::new()),
        }
    }

    /// Open (once) and return the state. Must run on the core runtime.
    ///
    /// The secret store is the production `SystemSecretStore`; constructing it
    /// touches no credential, and only domains that need a secret ever call it.
    pub async fn get(&self) -> Result<Arc<AppState>, String> {
        self.state
            .get_or_try_init(|| async {
                crate::perf::mark("db-open-start");
                let pool = db::open_database(&self.db_path)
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
