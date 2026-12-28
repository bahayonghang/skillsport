//! Throttled, correlation-scoped progress tracking for Update Center jobs.
//!
//! Services take an [`UpdateCenterProgressSink`] closure so unit tests can
//! collect payloads directly; shells build one from their event sink with
//! `update_center_progress_sink`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use super::super::snapshots::{
    SnapshotProgressEvent, SnapshotProgressReporter, SnapshotProgressStatus,
};

const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
const PROGRESS_ITEM_STEP: usize = 25;
const SMALL_BATCH_IMMEDIATE_THRESHOLD: usize = 25;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateCenterJobKind {
    Apply,
    CleanupLeftovers,
    ForceUpdate,
    ForceMirror,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateCenterJobStatus {
    Started,
    Running,
    Completed,
    Partial,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateCenterJobPhase {
    Preparing,
    KeepMissing,
    DeleteMissing,
    SkipAdditions,
    UnskipAdditions,
    ImportAdditions,
    DownloadingSnapshots,
    UpdatingSkills,
    StagingUpdates,
    CommittingUpdates,
    RefreshingCopies,
    RemovingDuplicates,
    RemovingLeftovers,
    PruningInventory,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCenterJobProgressPayload {
    pub job_id: String,
    pub kind: UpdateCenterJobKind,
    pub status: UpdateCenterJobStatus,
    pub phase: UpdateCenterJobPhase,
    pub step_index: usize,
    pub step_total: usize,
    pub completed: usize,
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub skipped: usize,
    pub unstarted: usize,
    pub batch_failed: bool,
    pub current_item: Option<String>,
    pub batch_index: Option<usize>,
    pub batch_total: Option<usize>,
    pub sub_completed: Option<usize>,
    pub sub_total: Option<usize>,
}

pub type UpdateCenterProgressSink =
    Arc<dyn Fn(UpdateCenterJobProgressPayload) + Send + Sync + 'static>;

struct TrackerState {
    job_id: String,
    kind: UpdateCenterJobKind,
    phase: UpdateCenterJobPhase,
    step_index: usize,
    step_total: usize,
    completed: usize,
    total: usize,
    succeeded: usize,
    failed: usize,
    skipped: usize,
    batch_failed: bool,
    unstarted: usize,
    current_item: Option<String>,
    batch_index: Option<usize>,
    batch_total: Option<usize>,
    sub_completed: Option<usize>,
    sub_total: Option<usize>,
    last_emit: Instant,
    since_emit: usize,
    sink: Option<UpdateCenterProgressSink>,
}

impl TrackerState {
    fn snapshot(&self, status: UpdateCenterJobStatus) -> UpdateCenterJobProgressPayload {
        UpdateCenterJobProgressPayload {
            job_id: self.job_id.clone(),
            kind: self.kind,
            status,
            phase: self.phase,
            step_index: self.step_index,
            step_total: self.step_total,
            completed: self.completed,
            total: self.total,
            succeeded: self.succeeded,
            failed: self.failed,
            skipped: self.skipped,
            unstarted: if status == UpdateCenterJobStatus::Cancelled {
                self.total.saturating_sub(self.completed)
            } else {
                self.unstarted
            },
            batch_failed: self.batch_failed,
            current_item: self.current_item.clone(),
            batch_index: self.batch_index,
            batch_total: self.batch_total,
            sub_completed: self.sub_completed,
            sub_total: self.sub_total,
        }
    }

    fn emit_now(&mut self, status: UpdateCenterJobStatus) {
        self.last_emit = Instant::now();
        self.since_emit = 0;
        if let Some(sink) = &self.sink {
            sink(self.snapshot(status));
        }
    }
}

/// Cloneable handle for reporting throttled, monotonic Update Center progress
/// across sequential phases, snapshot fetchers, and batched FS observers.
#[derive(Clone)]
pub struct UpdateCenterProgressTracker {
    state: Arc<Mutex<TrackerState>>,
}

impl UpdateCenterProgressTracker {
    pub(crate) fn new(
        job_id: impl Into<String>,
        kind: UpdateCenterJobKind,
        step_total: usize,
        total: usize,
        sink: Option<UpdateCenterProgressSink>,
    ) -> Self {
        Self {
            state: Arc::new(Mutex::new(TrackerState {
                job_id: job_id.into(),
                kind,
                phase: UpdateCenterJobPhase::Preparing,
                step_index: 0,
                step_total,
                completed: 0,
                total,
                succeeded: 0,
                failed: 0,
                skipped: 0,
                batch_failed: false,
                unstarted: 0,
                current_item: None,
                batch_index: None,
                batch_total: None,
                sub_completed: None,
                sub_total: None,
                last_emit: Instant::now() - PROGRESS_INTERVAL,
                since_emit: 0,
                sink,
            })),
        }
    }

    pub(crate) fn emit_started(&self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.phase = UpdateCenterJobPhase::Preparing;
            guard.step_index = 0;
            guard.current_item = None;
            guard.batch_index = None;
            guard.batch_total = None;
            guard.sub_completed = None;
            guard.sub_total = None;
            guard.emit_now(UpdateCenterJobStatus::Started);
        }
    }

    pub(crate) fn set_total(&self, total: usize) {
        if let Ok(mut guard) = self.state.lock() {
            let next = total.max(guard.completed);
            if next != guard.total {
                guard.total = next;
                guard.emit_now(UpdateCenterJobStatus::Running);
            }
        }
    }

    pub(crate) fn set_step_total(&self, step_total: usize) {
        if let Ok(mut guard) = self.state.lock() {
            guard.step_total = step_total.max(guard.step_index);
        }
    }

    /// Begin the next top-level step. Always emits immediately.
    pub(crate) fn start_step(&self, phase: UpdateCenterJobPhase, current_item: Option<&str>) {
        if let Ok(mut guard) = self.state.lock() {
            guard.phase = phase;
            guard.step_index = guard.step_index.saturating_add(1);
            if guard.step_total < guard.step_index {
                guard.step_total = guard.step_index;
            }
            guard.current_item = current_item.and_then(sanitize_progress_item);
            guard.batch_index = None;
            guard.batch_total = None;
            guard.sub_completed = None;
            guard.sub_total = None;
            guard.emit_now(UpdateCenterJobStatus::Running);
        }
    }

    /// Transition or update a sub-phase within the current step without
    /// advancing `step_index`. Phase or batch transitions always emit
    /// immediately; pure counter refreshes obey the 100ms throttle unless
    /// `sub_completed == sub_total`.
    pub(crate) fn set_subphase(
        &self,
        phase: UpdateCenterJobPhase,
        current_item: Option<&str>,
        batch: Option<(usize, usize)>,
        sub: Option<(usize, usize)>,
    ) {
        if let Ok(mut guard) = self.state.lock() {
            let sanitized_item = current_item.and_then(sanitize_progress_item);
            let next_batch_index = batch.map(|(index, _)| index);
            let next_batch_total = batch.map(|(_, total)| total);
            let next_sub_completed = sub.map(|(completed, _)| completed);
            let next_sub_total = sub.map(|(_, total)| total);

            let phase_or_batch_changed = guard.phase != phase
                || guard.batch_index != next_batch_index
                || guard.batch_total != next_batch_total;
            let sub_finished =
                matches!(sub, Some((completed, total)) if total > 0 && completed >= total);
            let item_changed = guard.current_item != sanitized_item;

            guard.phase = phase;
            guard.current_item = sanitized_item;
            guard.batch_index = next_batch_index;
            guard.batch_total = next_batch_total;
            guard.sub_completed = next_sub_completed;
            guard.sub_total = next_sub_total;

            if phase_or_batch_changed
                || sub_finished
                || (item_changed && guard.last_emit.elapsed() >= PROGRESS_INTERVAL)
                || guard.last_emit.elapsed() >= PROGRESS_INTERVAL
            {
                guard.emit_now(UpdateCenterJobStatus::Running);
            }
        }
    }

    /// Update the active logical target inside the current phase.
    pub(crate) fn set_current_item(&self, item: Option<&str>) {
        if let Ok(mut guard) = self.state.lock() {
            let sanitized = item.and_then(sanitize_progress_item);
            if guard.current_item == sanitized {
                return;
            }
            guard.current_item = sanitized;
            if guard.total <= SMALL_BATCH_IMMEDIATE_THRESHOLD
                || guard.last_emit.elapsed() >= PROGRESS_INTERVAL
            {
                guard.emit_now(UpdateCenterJobStatus::Running);
            }
        }
    }

    /// Record settled work items monotonically.
    pub(crate) fn record_outcome(
        &self,
        succeeded_delta: usize,
        failed_delta: usize,
        skipped_delta: usize,
        current_item: Option<&str>,
    ) {
        let delta = succeeded_delta
            .saturating_add(failed_delta)
            .saturating_add(skipped_delta);
        if delta == 0 {
            return;
        }
        if let Ok(mut guard) = self.state.lock() {
            guard.succeeded = guard.succeeded.saturating_add(succeeded_delta);
            guard.failed = guard.failed.saturating_add(failed_delta);
            guard.skipped = guard.skipped.saturating_add(skipped_delta);
            let next_completed = guard.completed.saturating_add(delta);
            guard.completed = if guard.total > 0 {
                next_completed.min(guard.total)
            } else {
                next_completed
            };
            if let Some(item) = current_item {
                guard.current_item = sanitize_progress_item(item);
            }
            guard.since_emit = guard.since_emit.saturating_add(delta);

            let finished_all = guard.total > 0 && guard.completed >= guard.total;
            if finished_all
                || guard.total <= SMALL_BATCH_IMMEDIATE_THRESHOLD
                || guard.since_emit >= PROGRESS_ITEM_STEP
                || guard.last_emit.elapsed() >= PROGRESS_INTERVAL
            {
                guard.emit_now(UpdateCenterJobStatus::Running);
            }
        }
    }

    /// Bridge `prepare_snapshots_for_repo_refs_with_policy_and_progress` into
    /// the `DownloadingSnapshots` sub-phase with safe `owner/repo` labels.
    pub(crate) fn snapshot_reporter(&self) -> SnapshotProgressReporter {
        let tracker = self.clone();
        Arc::new(move |event: SnapshotProgressEvent| {
            let item = event.repository_name.as_deref();
            match event.status {
                SnapshotProgressStatus::Started => {
                    if event.total > 0 {
                        tracker.set_subphase(
                            UpdateCenterJobPhase::DownloadingSnapshots,
                            None,
                            None,
                            Some((event.completed, event.total)),
                        );
                    }
                }
                SnapshotProgressStatus::RepositoryStarted
                | SnapshotProgressStatus::RepositoryCompleted
                | SnapshotProgressStatus::RepositoryFailed => {
                    tracker.set_subphase(
                        UpdateCenterJobPhase::DownloadingSnapshots,
                        item,
                        None,
                        Some((event.completed, event.total)),
                    );
                }
                SnapshotProgressStatus::Finalizing => {
                    if event.total > 0 {
                        tracker.set_subphase(
                            UpdateCenterJobPhase::DownloadingSnapshots,
                            None,
                            None,
                            Some((event.completed, event.total)),
                        );
                    }
                }
            }
        })
    }

    pub(super) fn settle(
        &self,
        mut summary: super::WriteSummary,
        remainder: &mut super::WriteRemainder,
    ) {
        if let Ok(mut guard) = self.state.lock() {
            guard.succeeded = summary.succeeded;
            guard.failed = summary.failed;
            guard.skipped = summary.skipped;
            guard.completed = summary.completed();
            guard.batch_failed = summary.batch_failed;
            if summary.cancelled {
                remainder.unstarted = guard.total.saturating_sub(guard.completed);
                summary.unstarted = remainder.unstarted;
            }
            guard.unstarted = summary.unstarted;
            guard.total = guard.completed + summary.unstarted;
        }
        self.finish(summary.status());
    }

    /// Emit a terminal status. Terminal events always emit immediately.
    pub(crate) fn finish(&self, status: UpdateCenterJobStatus) {
        if let Ok(mut guard) = self.state.lock() {
            guard.current_item = None;
            guard.batch_index = None;
            guard.batch_total = None;
            guard.sub_completed = None;
            guard.sub_total = None;
            guard.emit_now(status);
        }
    }
}

/// Sanitize a logical target label (`skill_id`, `owner/repo`, or
/// `agent_id::skill_id`) so URLs, absolute filesystem paths, credentials, and
/// control characters can never cross the progress event boundary.
pub(crate) fn sanitize_progress_item(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 160 {
        return None;
    }
    if trimmed.contains("://")
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || trimmed.starts_with('/')
        || trimmed.ends_with('/')
        || trimmed.contains('=')
    {
        return None;
    }
    let slash_count = trimmed.bytes().filter(|byte| *byte == b'/').count();
    if slash_count > 1 {
        return None;
    }
    let is_safe = trimmed.bytes().all(|byte| {
        byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b':' | b'/')
    });
    is_safe.then(|| trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recorder() -> (
        UpdateCenterProgressSink,
        Arc<Mutex<Vec<UpdateCenterJobProgressPayload>>>,
    ) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let captured = Arc::clone(&events);
        let sink: UpdateCenterProgressSink = Arc::new(move |payload| {
            captured.lock().unwrap().push(payload);
        });
        (sink, events)
    }

    #[test]
    fn sanitize_progress_item_keeps_safe_logical_ids_and_drops_paths_or_urls() {
        assert_eq!(
            sanitize_progress_item("claude-context-improver").as_deref(),
            Some("claude-context-improver")
        );
        assert_eq!(
            sanitize_progress_item("owner/repo-name").as_deref(),
            Some("owner/repo-name")
        );
        assert_eq!(
            sanitize_progress_item("claude-code::my-skill").as_deref(),
            Some("claude-code::my-skill")
        );

        for rejected in [
            "",
            "   ",
            "https://github.com/owner/repo",
            "C:\\Users\\alice\\.skillsmanage\\skill",
            "/home/alice/.skillsmanage/skill",
            "../escape",
            "token=secret",
            "a/b/c",
            "bad\nline",
        ] {
            assert_eq!(
                sanitize_progress_item(rejected),
                None,
                "expected rejection for {rejected:?}"
            );
        }
    }

    #[test]
    fn tracker_emits_monotonic_progress_and_supports_indeterminate_to_determinate() {
        let (sink, events) = recorder();
        let tracker = UpdateCenterProgressTracker::new(
            "job-1",
            UpdateCenterJobKind::ForceMirror,
            3,
            0,
            Some(sink),
        );
        tracker.emit_started();
        tracker.start_step(
            UpdateCenterJobPhase::DownloadingSnapshots,
            Some("owner/repo"),
        );
        tracker.set_total(5);
        tracker.start_step(UpdateCenterJobPhase::UpdatingSkills, Some("skill-a"));
        tracker.record_outcome(1, 0, 0, Some("skill-a"));
        tracker.record_outcome(0, 1, 0, Some("skill-b"));
        tracker.record_outcome(10, 0, 0, Some("skill-c"));
        tracker.finish(UpdateCenterJobStatus::Partial);

        let recorded = events.lock().unwrap();
        assert_eq!(
            recorded.first().unwrap().status,
            UpdateCenterJobStatus::Started
        );
        assert_eq!(recorded.first().unwrap().total, 0);
        assert_eq!(
            recorded.last().unwrap().status,
            UpdateCenterJobStatus::Partial
        );
        assert_eq!(recorded.last().unwrap().completed, 5);
        assert_eq!(recorded.last().unwrap().total, 5);
        assert!(recorded
            .windows(2)
            .all(|pair| pair[0].completed <= pair[1].completed));
    }

    #[test]
    fn tracker_throttles_large_batches_while_always_flushing_terminal() {
        let (sink, events) = recorder();
        let tracker = UpdateCenterProgressTracker::new(
            "job-bulk",
            UpdateCenterJobKind::CleanupLeftovers,
            2,
            1_000,
            Some(sink),
        );
        tracker.start_step(UpdateCenterJobPhase::RemovingLeftovers, None);
        for index in 0..1_000 {
            tracker.record_outcome(1, 0, 0, Some(&format!("agent::skill-{index}")));
        }
        tracker.finish(UpdateCenterJobStatus::Completed);

        let recorded = events.lock().unwrap();
        assert!(recorded.len() <= 50, "too many events: {}", recorded.len());
        assert_eq!(recorded.last().unwrap().completed, 1_000);
        assert_eq!(recorded.last().unwrap().succeeded, 1_000);
    }
}
