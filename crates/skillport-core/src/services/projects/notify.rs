//! Project rescans that announce their result as `CoreEvent::ProjectScanned`.

use crate::db::DbPool;
use crate::events::{CoreEvent, EventSink};

use super::crud::rescan_project_impl;
use super::error::ProjectsError;
use super::types::ProjectScannedPayload;

/// Rescan one project; on success publish its skill count and return it.
pub async fn rescan_project_and_notify(
    pool: &DbPool,
    project_id: &str,
    events: &dyn EventSink,
) -> Result<usize, ProjectsError> {
    let skill_count = rescan_project_impl(pool, project_id).await?;
    events.emit(scanned(project_id, skill_count));
    Ok(skill_count)
}

/// Background rescan after `add_project`: always publishes `ProjectScanned`
/// so the UI can clear its scanning flag; a failed scan reports zero skills.
pub async fn background_rescan_project(pool: &DbPool, project_id: &str, events: &dyn EventSink) {
    let skill_count = match rescan_project_impl(pool, project_id).await {
        Ok(skill_count) => skill_count,
        Err(_) => {
            tracing::warn!(
                target: "skillport::project",
                code = "project.background_rescan_failed",
                phase = "filesystem",
                "Project background rescan failed"
            );
            0
        }
    };
    events.emit(scanned(project_id, skill_count));
}

fn scanned(project_id: &str, skill_count: usize) -> CoreEvent {
    CoreEvent::ProjectScanned(ProjectScannedPayload {
        project_id: project_id.to_string(),
        skill_count,
    })
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::events::RecordingEventSink;
    use crate::services::projects::add_project_impl;
    use crate::test_support::{mem_pool, write_skill_md};

    fn scanned_counts(sink: &RecordingEventSink) -> Vec<(String, usize)> {
        sink.events()
            .into_iter()
            .map(|event| match event {
                CoreEvent::ProjectScanned(payload) => (payload.project_id, payload.skill_count),
                other => panic!("unexpected event {other:?}"),
            })
            .collect()
    }

    #[tokio::test]
    async fn rescan_publishes_the_scanned_skill_count() {
        let tmp = TempDir::new().unwrap();
        let pool = mem_pool().await;
        write_skill_md(
            &tmp.path().join(".claude/skills/brainstorming"),
            "brainstorming",
            None,
        );
        let project = add_project_impl(&pool, tmp.path().to_str().unwrap())
            .await
            .unwrap();
        let sink = RecordingEventSink::default();

        let count = rescan_project_and_notify(&pool, &project.id, &sink)
            .await
            .unwrap();

        assert_eq!(count, 1);
        assert_eq!(scanned_counts(&sink), [(project.id, 1)]);
    }

    #[tokio::test]
    async fn a_failed_rescan_publishes_nothing_and_returns_the_error() {
        let pool = mem_pool().await;
        let sink = RecordingEventSink::default();

        let result = rescan_project_and_notify(&pool, "missing", &sink).await;

        assert!(matches!(result, Err(ProjectsError::ProjectNotFound(_))));
        assert!(sink.events().is_empty());
    }

    #[tokio::test]
    async fn background_rescan_publishes_the_count_on_success() {
        let tmp = TempDir::new().unwrap();
        let pool = mem_pool().await;
        write_skill_md(
            &tmp.path().join(".claude/skills/brainstorming"),
            "brainstorming",
            None,
        );
        let project = add_project_impl(&pool, tmp.path().to_str().unwrap())
            .await
            .unwrap();
        let sink = RecordingEventSink::default();

        background_rescan_project(&pool, &project.id, &sink).await;

        assert_eq!(scanned_counts(&sink), [(project.id, 1)]);
    }

    #[tokio::test]
    async fn background_rescan_publishes_zero_when_the_scan_fails() {
        let pool = mem_pool().await;
        let sink = RecordingEventSink::default();

        background_rescan_project(&pool, "missing", &sink).await;

        assert_eq!(scanned_counts(&sink), [("missing".to_string(), 0)]);
    }
}
