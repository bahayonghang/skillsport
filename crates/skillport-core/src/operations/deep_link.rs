use crate::events::EventSink;
use std::sync::Arc;

use crate::services::deep_link::{mark_import_intent_ready, ImportIntentState};

pub fn mark_import_intent_frontend_ready(
    events: Arc<dyn EventSink>,
    state: &ImportIntentState,
) -> crate::ipc_error::IpcResult<()> {
    crate::ipc_boundary!(
        "mark_import_intent_frontend_ready",
        mark_import_intent_ready(events.as_ref(), state).map_err(|error| error.to_string())
    )
}
