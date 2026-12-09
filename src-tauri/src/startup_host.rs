//! The 1.x shell's [`StartupHost`]: state goes into Tauri managed state,
//! migration progress goes out as Tauri events, credentials use the OS store.

use std::sync::Arc;

use skillport_core::events::EventSink;
use skillport_core::secrets::{SecretStore, SystemSecretStore};
use skillport_core::services::startup::StartupHost;
use skillport_core::AppState;
use tauri::{AppHandle, Manager};

use crate::event_bridge::TauriEventSink;

pub struct TauriStartupHost {
    app: AppHandle,
}

impl TauriStartupHost {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl StartupHost for TauriStartupHost {
    fn install_state(&self, state: AppState) -> bool {
        self.app.manage(state)
    }

    fn secrets(&self) -> Arc<dyn SecretStore> {
        Arc::new(SystemSecretStore::default())
    }

    fn events(&self) -> Arc<dyn EventSink> {
        TauriEventSink::shared(&self.app)
    }
}
