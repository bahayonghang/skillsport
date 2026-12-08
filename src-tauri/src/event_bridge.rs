//! `TauriEventSink`: forwards core events to the webview under their 1.x
//! event names and JSON payloads.
//!
//! The name table lives only here; core services publish typed
//! [`CoreEvent`]s and never see a webview event name. Payloads are serialized
//! with `serde_json::to_string`, the call `Emitter::emit` makes, and sent with
//! `emit_str`, so the webview receives the same bytes as 1.x.

use std::sync::Arc;

use skillport_core::events::{CoreEvent, EventDeliveryError, EventSink};
use tauri::{AppHandle, Emitter};

/// A core event as the 1.x webview receives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TauriEvent {
    pub name: &'static str,
    pub payload_json: String,
}

/// Maps a core event to its 1.x webview event name and serialized payload.
pub fn tauri_event(event: &CoreEvent) -> serde_json::Result<TauriEvent> {
    use serde_json::to_string;

    let (name, payload_json) = match event {
        CoreEvent::MigrationProgress(payload) => {
            ("system://migration-progress", to_string(payload)?)
        }
        CoreEvent::ProjectScanned(payload) => ("project:scanned", to_string(payload)?),
        CoreEvent::CentralClearProgress(payload) => {
            ("central://clear-progress", to_string(payload)?)
        }
        CoreEvent::AiTagProgress(payload) => ("central://ai-tag-progress", to_string(payload)?),
        CoreEvent::SkillUpdateProgress(payload) => {
            ("central://skill-update-progress", to_string(payload)?)
        }
        CoreEvent::UpdateCenterJobProgress(payload) => {
            ("central://update-center-job-progress", to_string(payload)?)
        }
        CoreEvent::UpdateInventoryProgress(payload) => (
            "central://skill-update-inventory-progress",
            to_string(payload)?,
        ),
        CoreEvent::PortableBundleProgress(payload) => {
            ("central://portable-bundle-progress", to_string(payload)?)
        }
        CoreEvent::SkillsCliUpdateProgress(payload) => {
            ("skills-cli://update-progress", to_string(payload)?)
        }
        CoreEvent::GithubImportProgress(payload) => ("github-import:progress", to_string(payload)?),
        CoreEvent::ImportIntent(payload) => ("skillport://import-intent", to_string(payload)?),
        CoreEvent::ExplanationChunk(payload) => ("skill:explanation:chunk", to_string(payload)?),
        CoreEvent::ExplanationComplete(payload) => {
            ("skill:explanation:complete", to_string(payload)?)
        }
        // 1.x built this payload with `serde_json::json!`, whose maps sorted
        // keys at every level. Sort explicitly: a workspace build that also
        // compiles gpui-pre unifies serde_json's `preserve_order` feature, and
        // then `Value` keeps insertion order instead.
        CoreEvent::ExplanationError(payload) => {
            let mut value = serde_json::to_value(payload)?;
            value.sort_all_objects();
            ("skill:explanation:error", to_string(&value)?)
        }
        CoreEvent::UsageScanCompleted { target_id } => {
            ("usage://scan-completed", to_string(target_id)?)
        }
        CoreEvent::UsageTargetChanged { target_id } => {
            ("usage://target-changed", to_string(target_id)?)
        }
    };
    Ok(TauriEvent { name, payload_json })
}

/// [`EventSink`] that emits on the Tauri event bus of one app.
#[derive(Clone)]
pub struct TauriEventSink {
    app: AppHandle,
}

impl TauriEventSink {
    pub fn new(app: &AppHandle) -> Self {
        Self { app: app.clone() }
    }

    pub fn shared(app: &AppHandle) -> Arc<dyn EventSink> {
        Arc::new(Self::new(app))
    }
}

impl EventSink for TauriEventSink {
    fn emit(&self, event: CoreEvent) {
        let _ = self.try_emit(event);
    }

    fn try_emit(&self, event: CoreEvent) -> Result<(), EventDeliveryError> {
        let TauriEvent { name, payload_json } =
            tauri_event(&event).map_err(|_| EventDeliveryError)?;
        self.app
            .emit_str(name, payload_json)
            .map_err(|_| EventDeliveryError)
    }
}

#[cfg(test)]
mod tests;
