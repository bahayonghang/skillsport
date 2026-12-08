//! Forwards core service events to the webview through the Tauri event bus.
//!
//! Core serializes each payload with `serde_json::to_string`, the same call
//! `Emitter::emit` makes, so `emit_str` delivers byte-identical payloads under
//! the same event names. W0-03 (#87) replaces this with a typed `EventSink`.

use skillport_core::event_emitter::{EmitError, EventEmitter};
use tauri::{AppHandle, Emitter};

/// Borrowed adapter: `Some(&TauriEvents(&app))` where a service takes
/// `Option<&dyn EventEmitter>`.
pub struct TauriEvents<'a>(pub &'a AppHandle);

impl EventEmitter for TauriEvents<'_> {
    fn emit_json(&self, event: &str, payload_json: String) -> Result<(), EmitError> {
        self.0
            .emit_str(event, payload_json)
            .map_err(|_| EmitError::Delivery)
    }
}
