//! Typed progress and notification events published by core services.
//!
//! [`EventSink`] is the only outlet for progress and notifications. Services
//! build a [`CoreEvent`] and hand it to the sink the shell injected; they never
//! name a transport channel. Each shell owns its own mapping: the 1.x Tauri
//! shell turns a variant into its historical webview event name and JSON
//! payload, and the 2.0 desktop routes variants to models.

use serde::Serialize;

use crate::services::ai_provider::{
    ExplanationChunkPayload, ExplanationCompletePayload, ExplanationErrorPayload,
};
use crate::services::ai_tagging::AiTagProgressPayload;
use crate::services::central_skills::ClearCentralProgress;
use crate::services::central_updates::inventory::{
    SkillUpdateInventoryProgressPayload, UpdateCenterJobProgressPayload,
};
use crate::services::central_updates::CentralSkillUpdateProgressPayload;
use crate::services::deep_link::ImportIntent;
use crate::services::github_import::GitHubImportProgressPayload;
use crate::services::portable_bundle::PortableBundleProgressPayload;
use crate::services::projects::ProjectScannedPayload;
use crate::services::skills_cli::updates::SkillsCliUpdateProgress;

/// Progress of the one-shot legacy Central store migration run at startup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub enum MigrationProgress {
    Started,
    Completed {
        copied: usize,
        skipped: usize,
        failed: usize,
    },
    Failed {
        error: String,
    },
}

/// Every progress or notification event core services publish.
#[derive(Debug, Clone)]
pub enum CoreEvent {
    MigrationProgress(MigrationProgress),
    ProjectScanned(ProjectScannedPayload),
    CentralClearProgress(ClearCentralProgress),
    AiTagProgress(AiTagProgressPayload),
    SkillUpdateProgress(CentralSkillUpdateProgressPayload),
    UpdateCenterJobProgress(UpdateCenterJobProgressPayload),
    UpdateInventoryProgress(SkillUpdateInventoryProgressPayload),
    PortableBundleProgress(PortableBundleProgressPayload),
    SkillsCliUpdateProgress(SkillsCliUpdateProgress),
    GithubImportProgress(GitHubImportProgressPayload),
    ImportIntent(ImportIntent),
    ExplanationChunk(ExplanationChunkPayload),
    ExplanationComplete(ExplanationCompletePayload),
    ExplanationError(ExplanationErrorPayload),
    UsageScanCompleted { target_id: String },
    UsageTargetChanged { target_id: String },
}

/// The sink could not deliver an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("event could not be delivered")]
pub struct EventDeliveryError;

/// Receives events published by core services. Delivery is best effort.
pub trait EventSink: Send + Sync {
    fn emit(&self, event: CoreEvent);

    /// Deliver `event` and report whether the sink accepted it. Only callers
    /// whose contract surfaces delivery failure (the import-intent queue) use
    /// this; sinks that cannot fail keep the default.
    fn try_emit(&self, event: CoreEvent) -> Result<(), EventDeliveryError> {
        self.emit(event);
        Ok(())
    }
}

/// Discards every event.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopEventSink;

impl EventSink for NoopEventSink {
    fn emit(&self, _event: CoreEvent) {}
}

/// Keeps every event in order, for tests of services and shells.
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, Default)]
pub struct RecordingEventSink {
    events: std::sync::Mutex<Vec<CoreEvent>>,
}

#[cfg(any(test, feature = "test-support"))]
impl RecordingEventSink {
    pub fn events(&self) -> Vec<CoreEvent> {
        self.events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

#[cfg(any(test, feature = "test-support"))]
impl EventSink for RecordingEventSink {
    fn emit(&self, event: CoreEvent) {
        self.events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(event);
    }
}
