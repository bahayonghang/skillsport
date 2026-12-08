//! Transitional event bridge between domain services and a desktop shell.
//!
//! Services publish progress and notification events by name with a
//! serializable payload. The payload is serialized here with
//! `serde_json::to_string`, which is exactly what `tauri::Emitter::emit` does,
//! and the 1.x shell forwards the string unchanged through `Emitter::emit_str`.
//! The webview therefore receives the same event names and payload bytes as
//! before the crate split.
//!
//! W0-03 (#87) replaces this stringly-typed bridge with the typed
//! `EventSink` / `CoreEvent` boundary.

use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum EmitError {
    #[error("event payload could not be serialized")]
    Serialize(#[from] serde_json::Error),
    #[error("event could not be delivered")]
    Delivery,
}

/// Receives events published by core services.
pub trait EventEmitter: Send + Sync {
    /// Deliver `payload_json`, one serialized JSON value, under `event`.
    fn emit_json(&self, event: &str, payload_json: String) -> Result<(), EmitError>;
}

/// `emit(event, payload)` for any [`EventEmitter`], matching the call shape of
/// `tauri::Emitter::emit` that services used before the split.
pub trait EmitExt {
    fn emit<S: Serialize>(&self, event: &str, payload: S) -> Result<(), EmitError>;
}

impl<T: EventEmitter + ?Sized> EmitExt for T {
    fn emit<S: Serialize>(&self, event: &str, payload: S) -> Result<(), EmitError> {
        let payload_json = serde_json::to_string(&payload)?;
        self.emit_json(event, payload_json)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde::ser::Error as _;

    use super::*;

    #[derive(Default)]
    struct Recorder(Mutex<Vec<(String, String)>>);

    impl EventEmitter for Recorder {
        fn emit_json(&self, event: &str, payload_json: String) -> Result<(), EmitError> {
            self.0
                .lock()
                .unwrap()
                .push((event.to_string(), payload_json));
            Ok(())
        }
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Progress {
        job_id: &'static str,
        completed: usize,
        current_item: Option<&'static str>,
    }

    #[test]
    fn emits_the_payload_as_compact_json_under_the_event_name() {
        let recorder = Recorder::default();
        let emitter: &dyn EventEmitter = &recorder;

        emitter
            .emit(
                "central://portable-bundle-progress",
                Progress {
                    job_id: "job-1",
                    completed: 2,
                    current_item: None,
                },
            )
            .unwrap();

        assert_eq!(
            recorder.0.into_inner().unwrap(),
            vec![(
                "central://portable-bundle-progress".to_string(),
                r#"{"jobId":"job-1","completed":2,"currentItem":null}"#.to_string(),
            )]
        );
    }

    struct Unserializable;

    impl Serialize for Unserializable {
        fn serialize<S: serde::Serializer>(&self, _serializer: S) -> Result<S::Ok, S::Error> {
            Err(S::Error::custom("not serializable"))
        }
    }

    #[test]
    fn a_payload_that_cannot_serialize_is_an_error_and_is_not_delivered() {
        let recorder = Recorder::default();

        let result = recorder.emit("skill:explanation:chunk", Unserializable);

        assert!(matches!(result, Err(EmitError::Serialize(_))));
        assert!(recorder.0.into_inner().unwrap().is_empty());
    }
}
