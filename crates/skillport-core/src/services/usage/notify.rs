//! Background local usage rescan that announces completion as
//! `CoreEvent::UsageScanCompleted`.

use crate::db::DbPool;
use crate::events::{CoreEvent, EventSink};

use super::{providers, refresh_with_providers, Scope, UsageProvider};

/// Force-refresh the local usage cache, then publish `UsageScanCompleted`
/// for `target_id` whether or not the scan succeeded, so a cache-first page
/// refetches silently.
pub async fn refresh_local_and_notify(pool: &DbPool, target_id: String, events: &dyn EventSink) {
    refresh_local_and_notify_with(pool, target_id, events, providers::all_providers()).await;
}

async fn refresh_local_and_notify_with(
    pool: &DbPool,
    target_id: String,
    events: &dyn EventSink,
    providers: Vec<Box<dyn UsageProvider>>,
) {
    if refresh_with_providers(pool, &Scope::Local, true, providers)
        .await
        .is_err()
    {
        tracing::warn!("background usage rescan failed");
    }
    events.emit(CoreEvent::UsageScanCompleted { target_id });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::RecordingEventSink;
    use crate::test_support::mem_pool;

    fn completed_targets(sink: &RecordingEventSink) -> Vec<String> {
        sink.events()
            .into_iter()
            .map(|event| match event {
                CoreEvent::UsageScanCompleted { target_id } => target_id,
                other => panic!("unexpected event {other:?}"),
            })
            .collect()
    }

    #[tokio::test]
    async fn publishes_scan_completed_after_a_successful_refresh() {
        let pool = mem_pool().await;
        let sink = RecordingEventSink::default();

        refresh_local_and_notify_with(&pool, "local".to_string(), &sink, Vec::new()).await;

        assert_eq!(completed_targets(&sink), ["local"]);
    }

    #[tokio::test]
    async fn publishes_scan_completed_even_when_the_refresh_fails() {
        let pool = mem_pool().await;
        pool.close().await;
        let sink = RecordingEventSink::default();

        refresh_local_and_notify_with(&pool, "local".to_string(), &sink, Vec::new()).await;

        assert_eq!(completed_targets(&sink), ["local"]);
    }
}
