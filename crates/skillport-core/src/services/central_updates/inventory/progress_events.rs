//! Adapters from Update Center progress callbacks to [`EventSink`].
//!
//! Inventory refresh/retry reports per-repository snapshot progress and
//! Update Center jobs report throttled job progress; both reach shells only as
//! [`CoreEvent`]s.

use std::sync::Arc;

use serde::Serialize;

use super::progress::UpdateCenterProgressSink;
use crate::events::{CoreEvent, EventSink};
use crate::services::central_updates::{
    SnapshotProgressEvent, SnapshotProgressReporter, SnapshotProgressStatus,
};

/// One inventory refresh/retry progress step, scoped to `operation_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillUpdateInventoryProgressPayload {
    pub operation_id: String,
    pub status: &'static str,
    pub total: usize,
    pub completed: usize,
    pub repository_key: Option<String>,
    pub repository_name: Option<String>,
}

/// Snapshot reporter that publishes `UpdateInventoryProgress` for one
/// refresh/retry operation.
pub(crate) fn inventory_progress_reporter(
    events: Arc<dyn EventSink>,
    operation_id: String,
) -> SnapshotProgressReporter {
    Arc::new(move |event: SnapshotProgressEvent| {
        events.emit(CoreEvent::UpdateInventoryProgress(
            SkillUpdateInventoryProgressPayload {
                operation_id: operation_id.clone(),
                status: match event.status {
                    SnapshotProgressStatus::Started => "started",
                    SnapshotProgressStatus::RepositoryStarted => "repository_started",
                    SnapshotProgressStatus::RepositoryCompleted => "repository_completed",
                    SnapshotProgressStatus::RepositoryFailed => "repository_failed",
                    SnapshotProgressStatus::Finalizing => "finalizing",
                },
                total: event.total,
                completed: event.completed,
                repository_key: event.repository_key,
                repository_name: event.repository_name,
            },
        ));
    })
}

/// Job progress sink that publishes `UpdateCenterJobProgress`.
pub fn update_center_progress_sink(events: Arc<dyn EventSink>) -> UpdateCenterProgressSink {
    Arc::new(move |payload| events.emit(CoreEvent::UpdateCenterJobProgress(payload)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::RecordingEventSink;

    fn snapshot_event(status: SnapshotProgressStatus) -> SnapshotProgressEvent {
        SnapshotProgressEvent {
            status,
            total: 3,
            completed: 1,
            repository_key: Some("github.com/o/r".to_string()),
            repository_name: Some("o/r".to_string()),
        }
    }

    #[test]
    fn inventory_reporter_publishes_each_snapshot_status_for_its_operation() {
        let sink = Arc::new(RecordingEventSink::default());
        let reporter = inventory_progress_reporter(sink.clone(), "op-1".to_string());

        for status in [
            SnapshotProgressStatus::Started,
            SnapshotProgressStatus::RepositoryStarted,
            SnapshotProgressStatus::RepositoryCompleted,
            SnapshotProgressStatus::RepositoryFailed,
            SnapshotProgressStatus::Finalizing,
        ] {
            reporter(snapshot_event(status));
        }

        let statuses: Vec<_> = sink
            .events()
            .into_iter()
            .map(|event| match event {
                CoreEvent::UpdateInventoryProgress(payload) => {
                    assert_eq!(payload.operation_id, "op-1");
                    assert_eq!((payload.total, payload.completed), (3, 1));
                    assert_eq!(payload.repository_key.as_deref(), Some("github.com/o/r"));
                    assert_eq!(payload.repository_name.as_deref(), Some("o/r"));
                    payload.status
                }
                other => panic!("unexpected event {other:?}"),
            })
            .collect();
        assert_eq!(
            statuses,
            [
                "started",
                "repository_started",
                "repository_completed",
                "repository_failed",
                "finalizing"
            ]
        );
    }
}
