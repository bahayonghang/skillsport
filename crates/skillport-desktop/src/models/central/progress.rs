//! Per-family counts for the Central task center and progress line. Keep
//! reviewed counters, never raw errors, skill names or filesystem paths.
use skillport_core::events::CoreEvent;
use skillport_core::services::ai_tagging::AiTagProgressStatus;
use skillport_core::services::central_skills::{ClearCentralPhase, ClearCentralProgressStatus};
use skillport_core::services::central_updates::inventory::{
    UpdateCenterJobPhase, UpdateCenterJobProgressPayload, UpdateCenterJobStatus,
};
use skillport_core::services::portable_bundle::{PortableBundleJobStatus, PortableBundlePhase};

const MAX_UPDATE_ACTIVITY: usize = 50;

/// One observed step/item transition emitted by the active write job.
/// Records only verified progress payloads (never fabricates per-item outcomes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateActivityEntry {
    pub phase: UpdateCenterJobPhase,
    pub item: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Ai,
    Update,
    Bundle,
    Clear,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    #[default]
    Idle,
    Running,
    Cancelling,
    Completed,
    Partial,
    Failed,
    Cancelled,
}

impl From<UpdateCenterJobStatus> for Status {
    fn from(s: UpdateCenterJobStatus) -> Self {
        use UpdateCenterJobStatus as S;
        match s {
            S::Started | S::Running => Self::Running,
            S::Completed => Self::Completed,
            S::Cancelled => Self::Cancelled,
            S::Partial => Self::Partial,
            S::Failed => Self::Failed,
        }
    }
}

impl Status {
    pub fn active(self) -> bool {
        matches!(self, Self::Running | Self::Cancelling)
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Job {
    pub update: Option<UpdateCenterJobProgressPayload>,
    /// Observed `(phase, current_item)` transitions for the active update job,
    /// newest last; cleared on `begin_update` and frozen once settled.
    pub activity: Vec<UpdateActivityEntry>,
    pub(super) id: String,
    pub status: Status,
    pub completed: usize,
    pub total: usize,
    pub failed: usize,
    pub succeeded: usize,
    pub skipped: usize,
    pub reviews: usize,
    pub phase: Option<ClearCentralPhase>,
    pub bundle_phase: Option<PortableBundlePhase>,
}

impl Job {
    pub fn ratio(&self) -> f32 {
        if self.total == 0 {
            0.
        } else {
            self.completed.min(self.total) as f32 / self.total as f32
        }
    }

    fn merge(&mut self, mut next: Job, start: bool) {
        if self.id == next.id {
            if !self.status.active() {
                return;
            }
            if self.status == Status::Cancelling && next.status == Status::Running {
                next.status = Status::Cancelling;
            }
        } else if !start && self.status != Status::Idle {
            return;
        }
        *self = next;
    }

    fn record_update_activity(&mut self, payload: &UpdateCenterJobProgressPayload) {
        let entry = UpdateActivityEntry {
            phase: payload.phase,
            item: payload
                .current_item
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned),
        };
        if self.activity.last() == Some(&entry) {
            return;
        }
        if self.activity.len() >= MAX_UPDATE_ACTIVITY {
            self.activity.remove(0);
        }
        self.activity.push(entry);
    }
}

/// Declaration order is display order: running work first, then what needs attention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RepositoryStatus {
    Checking,
    Failed,
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepositoryProgress {
    key: String,
    pub name: String,
    pub status: RepositoryStatus,
}

/// A running check. Repositories that have not started are only part of `total`.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct InventoryProgress {
    /// The operation id that its events carry.
    pub id: String,
    /// Every repository seen in this run, in the order it first appeared.
    repositories: Vec<RepositoryProgress>,
    pub completed: usize,
    pub total: usize,
    pub finalizing: bool,
}

impl InventoryProgress {
    /// Display order; the stable sort keeps the first appearance inside a group.
    pub fn rows(&self) -> Vec<&RepositoryProgress> {
        let mut rows: Vec<_> = self.repositories.iter().collect();
        rows.sort_by_key(|row| row.status);
        rows
    }

    pub fn failed(&self) -> usize {
        self.repositories
            .iter()
            .filter(|row| row.status == RepositoryStatus::Failed)
            .count()
    }

    /// A settled repository keeps its result. One served from the cache settles
    /// without a start.
    fn track(&mut self, key: &str, name: Option<&String>, status: RepositoryStatus) {
        match self.repositories.iter_mut().find(|row| row.key == key) {
            Some(row) if row.status == RepositoryStatus::Checking => row.status = status,
            Some(_) => {}
            None => self.repositories.push(RepositoryProgress {
                key: key.to_owned(),
                name: name.map_or(key, String::as_str).to_owned(),
                status,
            }),
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Progress {
    inventory: Option<InventoryProgress>,
    ai: Job,
    updates: Job,
    bundle: Job,
    clear: Job,
}

impl Progress {
    pub fn begin(&mut self, family: Family, id: &str) -> bool {
        let job = self.mutable(family);
        if job.status.active() || id.is_empty() {
            return false;
        }
        *job = Job {
            id: id.into(),
            status: Status::Running,
            ..Default::default()
        };
        true
    }

    pub fn finish(&mut self, family: Family, id: &str, status: Status) {
        let job = self.mutable(family);
        if job.id == id {
            job.status = status;
        }
    }
    pub fn inventory(&self) -> Option<&InventoryProgress> {
        self.inventory.as_ref()
    }
    pub fn begin_inventory(&mut self, id: &str) {
        self.inventory = Some(InventoryProgress {
            id: id.into(),
            ..Default::default()
        });
    }
    pub fn finish_inventory(&mut self, id: &str) {
        if self.inventory.as_ref().is_some_and(|p| p.id == id) {
            self.inventory = None
        }
    }
    pub fn begin_update(&mut self, id: &str) {
        self.updates = Job {
            id: id.into(),
            status: Status::Running,
            ..Default::default()
        };
    }
    // The operation can settle before the GPUI event queue delivers its terminal progress.
    pub(super) fn settle_write(
        &mut self,
        id: &str,
        summary: skillport_core::services::central_updates::inventory::WriteSummary,
    ) {
        let job = &mut self.updates;
        if job.id != id {
            return;
        }
        job.status = Status::from(summary.status());
        job.completed = summary.completed();
        job.total = job.completed + summary.unstarted;
        job.succeeded = summary.succeeded;
        job.failed = summary.failed;
        job.skipped = summary.skipped;
        if let Some(event) = &mut job.update {
            event.status = summary.status();
            event.total = job.total;
            event.completed = job.completed;
            event.failed = job.failed;
            event.skipped = job.skipped;
            event.succeeded = job.succeeded;
            event.unstarted = summary.unstarted;
            event.batch_failed = summary.batch_failed;
            event.current_item = None;
            event.batch_index = None;
            event.batch_total = None;
            event.sub_completed = None;
            event.sub_total = None;
        }
    }

    pub fn finish_update(&mut self, id: &str, status: Status) {
        if self.updates.id == id {
            self.updates.status = status
        }
    }
    /// Dashboard prioritizes AI tagging over updates. Portable bundle
    /// progress belongs only to the Central indicator.
    pub fn active_job(&self) -> Option<(usize, usize)> {
        [&self.ai, &self.updates]
            .into_iter()
            .find(|job| job.status.active())
            .map(|job| (job.completed, job.total))
    }

    pub fn job(&self, family: Family) -> &Job {
        match family {
            Family::Ai => &self.ai,
            Family::Update => &self.updates,
            Family::Bundle => &self.bundle,
            Family::Clear => &self.clear,
        }
    }

    pub fn jobs(&self) -> impl Iterator<Item = (Family, &Job)> {
        [Family::Ai, Family::Update, Family::Bundle, Family::Clear]
            .into_iter()
            .map(|family| (family, self.job(family)))
            .filter(|(_, job)| job.status != Status::Idle)
    }

    pub fn line(&self) -> Option<(f32, bool)> {
        let max = self
            .jobs()
            .filter(|(_, j)| j.status.active())
            .map(|(_, j)| j.ratio())
            .reduce(f32::max)?;
        Some((
            max,
            self.jobs()
                .any(|(_, job)| matches!(job.status, Status::Failed | Status::Partial)),
        ))
    }

    pub fn begin_clear(&mut self, id: &str) -> bool {
        if self.clear.status.active() || id.is_empty() {
            return false;
        }
        self.clear = Job {
            id: id.to_owned(),
            status: Status::Running,
            ..Default::default()
        };
        true
    }

    pub fn finish_clear(&mut self, id: &str, status: Status) {
        if self.clear.id == id {
            self.clear.status = status;
        }
    }

    pub fn cancel(&mut self, family: Family) -> Option<String> {
        let job = self.mutable(family);
        if job.status != Status::Running {
            return None;
        }
        job.status = Status::Cancelling;
        Some(job.id.clone())
    }

    pub(super) fn mutable(&mut self, family: Family) -> &mut Job {
        match family {
            Family::Ai => &mut self.ai,
            Family::Update => &mut self.updates,
            Family::Bundle => &mut self.bundle,
            Family::Clear => &mut self.clear,
        }
    }

    pub fn cancel_failed(&mut self, family: Family, id: &str) {
        let job = self.mutable(family);
        if job.id == id && job.status == Status::Cancelling {
            job.status = Status::Running;
        }
    }

    pub fn receive(&mut self, event: &CoreEvent) {
        use Status::*;
        match event {
            CoreEvent::AiTagProgress(p) if self.ai.id == p.job_id && self.ai.status.active() => {
                let status = match p.status {
                    AiTagProgressStatus::Completed if p.failed > 0 => Failed,
                    AiTagProgressStatus::Completed => Completed,
                    AiTagProgressStatus::Cancelled => Cancelled,
                    _ => Running,
                };
                self.ai.merge(
                    Job {
                        id: p.job_id.clone(),
                        status,
                        completed: p.completed,
                        total: p.total,
                        failed: p.failed,
                        succeeded: p.succeeded,
                        reviews: p.low_confidence_count,
                        ..Default::default()
                    },
                    p.status == AiTagProgressStatus::Started,
                );
            }
            CoreEvent::UpdateInventoryProgress(p) => {
                let Some(current) = self
                    .inventory
                    .as_mut()
                    .filter(|i| i.id == p.operation_id && !i.finalizing)
                else {
                    return;
                };
                current.total = p.total;
                current.completed = current.completed.max(p.completed);
                current.finalizing = p.status == "finalizing";
                let status = match p.status {
                    "repository_started" => RepositoryStatus::Checking,
                    "repository_completed" => RepositoryStatus::Completed,
                    "repository_failed" => RepositoryStatus::Failed,
                    _ => return,
                };
                if let Some(key) = &p.repository_key {
                    current.track(key, p.repository_name.as_ref(), status);
                }
            }
            CoreEvent::UpdateCenterJobProgress(p) if self.updates.id == p.job_id => {
                if !self.updates.status.active() {
                    return;
                }
                let activity = std::mem::take(&mut self.updates.activity);
                let status = Status::from(p.status);
                let mut next = Job {
                    id: p.job_id.clone(),
                    status,
                    completed: p.completed,
                    total: p.total,
                    succeeded: p.succeeded,
                    failed: p.failed,
                    skipped: p.skipped,
                    // The core tracker validates the short logical item
                    // label before emitting. Keep it for the active sheet.
                    update: Some(p.clone()),
                    activity,
                    ..Default::default()
                };
                next.record_update_activity(p);
                self.updates.merge(next, false);
            }
            // The desktop allocates these ids before spawning. Late starts
            // from another target cannot resurrect a retired request.
            CoreEvent::SkillUpdateProgress(p)
                if !p.job_id.starts_with("desktop-update-") || p.job_id == self.updates.id =>
            {
                let status = match p.status.as_str() {
                    "completed" if p.failed > 0 => Failed,
                    "completed" => Completed,
                    "cancelled" => Cancelled,
                    _ => Running,
                };
                self.updates.merge(
                    Job {
                        id: p.job_id.clone(),
                        status,
                        completed: p.completed,
                        total: p.total,
                        failed: p.failed,
                        succeeded: p.succeeded,
                        skipped: p.skipped,
                        ..Default::default()
                    },
                    p.status == "started",
                );
            }
            CoreEvent::PortableBundleProgress(p)
                if self.bundle.id == p.job_id && self.bundle.status.active() =>
            {
                let status = match p.status {
                    PortableBundleJobStatus::Running => Running,
                    PortableBundleJobStatus::Completed => Completed,
                    PortableBundleJobStatus::Cancelled => Cancelled,
                    PortableBundleJobStatus::Failed => Failed,
                };
                self.bundle.merge(
                    Job {
                        id: p.job_id.clone(),
                        status,
                        completed: p.completed,
                        total: p.total,
                        bundle_phase: Some(p.phase),
                        ..Default::default()
                    },
                    false,
                );
            }
            CoreEvent::CentralClearProgress(p)
                if p.job_id == self.clear.id && self.clear.status.active() =>
            {
                let status = match p.status {
                    ClearCentralProgressStatus::Started | ClearCentralProgressStatus::Running => {
                        Running
                    }
                    ClearCentralProgressStatus::Cancelled => Cancelled,
                    ClearCentralProgressStatus::Completed => Completed,
                    ClearCentralProgressStatus::Failed => Failed,
                };
                self.clear.merge(
                    Job {
                        id: p.job_id.clone(),
                        status,
                        completed: p.completed,
                        total: p.total,
                        phase: Some(p.phase),
                        ..Default::default()
                    },
                    false,
                );
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn late_ai_events_never_claim_a_new_visit_or_revive_a_cancelled_batch() {
        use skillport_core::services::ai_tagging::{
            AiTagProgressPayload, AiTagProgressStatus as S,
        };
        let event = |id: &str, status| {
            CoreEvent::AiTagProgress(AiTagProgressPayload {
                job_id: id.into(),
                status,
                skill_id: Some("one".into()),
                skill_name: None,
                total: 3,
                completed: 0,
                succeeded: 0,
                failed: 0,
                suggestions: None,
                proposals: None,
                error: None,
                low_confidence_count: 0,
            })
        };
        let mut p = Progress::default();
        p.receive(&event("old", S::Started));
        assert!(p.line().is_none());
        assert!(p.begin(Family::Ai, "current"));
        p.receive(&event("old", S::Started));
        assert_eq!(p.cancel(Family::Ai).as_deref(), Some("current"));
        p.receive(&event("current", S::Running));
        assert_eq!(p.job(Family::Ai).status, Status::Cancelling);
        p.receive(&event("current", S::Cancelled));
        p.receive(&event("current", S::Running));
        assert_eq!(p.job(Family::Ai).status, Status::Cancelled);
    }
    #[test]
    fn update_progress_is_owned_by_the_active_request_until_the_command_returns() {
        use skillport_core::services::central_updates::inventory::*;
        let snapshot = |operation_id: &str, status, key: &str, completed| {
            CoreEvent::UpdateInventoryProgress(SkillUpdateInventoryProgressPayload {
                operation_id: operation_id.into(),
                status,
                total: 2,
                completed,
                repository_key: Some(key.into()),
                repository_name: Some(key.into()),
            })
        };
        let mut p = Progress::default();
        p.begin_inventory("check");
        p.receive(&snapshot("check", "repository_started", "a", 0));
        p.receive(&snapshot("check", "repository_started", "b", 0));
        p.receive(&snapshot("other", "repository_failed", "a", 1));
        assert_eq!(p.inventory().unwrap().rows().len(), 2);
        p.receive(&snapshot("check", "repository_completed", "b", 1));
        assert_eq!(p.inventory().unwrap().rows()[0].name, "a");
        p.receive(&snapshot("check", "finalizing", "", 2));
        assert!(p.inventory().unwrap().finalizing);
        p.finish_inventory("check");
        p.receive(&snapshot("check", "started", "", 0));
        assert!(p.inventory().is_none());
        p.begin_update("apply");
        let event = |id: &str| {
            CoreEvent::UpdateCenterJobProgress(UpdateCenterJobProgressPayload {
                job_id: id.into(),
                kind: UpdateCenterJobKind::Apply,
                status: UpdateCenterJobStatus::Running,
                phase: UpdateCenterJobPhase::StagingUpdates,
                step_index: 1,
                step_total: 3,
                completed: 2,
                total: 4,
                succeeded: 1,
                failed: 1,
                skipped: 0,
                unstarted: 0,
                batch_failed: false,
                current_item: Some("example-skill".into()),
                batch_index: None,
                batch_total: None,
                sub_completed: Some(5),
                sub_total: Some(10),
            })
        };
        p.receive(&event("other"));
        assert_eq!(p.active_job(), Some((0, 0)));
        p.receive(&event("apply"));
        assert_eq!(p.active_job(), Some((2, 4)));
        let details = p.job(Family::Update).update.as_ref().unwrap();
        assert_eq!(details.current_item.as_deref(), Some("example-skill"));
        assert_eq!(details.sub_completed, Some(5));
        assert_eq!(p.job(Family::Update).activity.len(), 1);
        assert_eq!(
            p.job(Family::Update).activity[0].item.as_deref(),
            Some("example-skill")
        );
        // Duplicate payload does not duplicate the activity trail.
        p.receive(&event("apply"));
        assert_eq!(p.job(Family::Update).activity.len(), 1);
        assert_eq!(p.cancel(Family::Update).as_deref(), Some("apply"));
        p.receive(&event("apply"));
        assert_eq!(p.job(Family::Update).status, Status::Cancelling);
        p.finish_update("apply", Status::Cancelled);
        p.receive(&event("apply"));
        assert_eq!(p.job(Family::Update).status, Status::Cancelled);
        assert_eq!(p.job(Family::Update).activity.len(), 1);
        p.begin_update("late");
        p.receive(&event("late"));
        p.settle_write(
            "late",
            skillport_core::services::central_updates::inventory::WriteSummary {
                succeeded: 2,
                unstarted: 2,
                cancelled: true,
                ..Default::default()
            },
        );
        p.receive(&event("late"));
        let settled = p.job(Family::Update);
        assert_eq!(
            (
                settled.status,
                settled.completed,
                settled.total,
                settled.succeeded,
                settled.failed
            ),
            (Status::Cancelled, 2, 4, 2, 0)
        );
        assert_eq!(settled.update.as_ref().unwrap().unstarted, 2);
    }
    #[test]
    fn a_check_keeps_every_repository_with_its_status_in_first_appearance_order() {
        use skillport_core::services::central_updates::inventory::SkillUpdateInventoryProgressPayload as Payload;
        use RepositoryStatus::{Checking, Completed as Done, Failed as Broken};
        let event = |operation: &str, status, repository: Option<&str>, completed| {
            CoreEvent::UpdateInventoryProgress(Payload {
                operation_id: operation.into(),
                status,
                total: 6,
                completed,
                repository_key: repository.map(|name| format!("key:{name}")),
                repository_name: repository.map(Into::into),
            })
        };
        let mut p = Progress::default();
        p.receive(&event("check", "repository_started", Some("early"), 0));
        assert!(p.inventory().is_none(), "nothing runs yet");
        p.begin_inventory("check");
        p.receive(&event("check", "started", None, 0));
        assert!(p.inventory().unwrap().rows().is_empty());

        // Names appear in reverse alphabetical order.
        for name in ["zeta", "yak", "xeno", "wolf"] {
            p.receive(&event("check", "repository_started", Some(name), 0));
        }
        p.receive(&event("other", "repository_failed", Some("zeta"), 5));
        p.receive(&event("other", "repository_started", Some("foreign"), 0));
        p.receive(&event("check", "repository_completed", Some("zeta"), 1));
        // Served from the cache: settled without a start.
        p.receive(&event("check", "repository_completed", Some("cached"), 2));
        p.receive(&event("check", "repository_failed", Some("wolf"), 3));
        p.receive(&event("check", "repository_failed", Some("xeno"), 4));
        // Neither a repeated start nor a second result changes a settled repository,
        // and the count never goes back.
        p.receive(&event("check", "repository_started", Some("zeta"), 1));
        p.receive(&event("check", "repository_completed", Some("wolf"), 3));

        let expected = [
            ("yak", Checking),
            ("xeno", Broken),
            ("wolf", Broken),
            ("zeta", Done),
            ("cached", Done),
        ];
        let assert_rows = |p: &Progress, completed| {
            let current = p.inventory().unwrap();
            let rows: Vec<_> = current
                .rows()
                .into_iter()
                .map(|row| (row.name.as_str(), row.status))
                .collect();
            assert_eq!(rows, expected);
            assert_eq!((current.completed, current.failed()), (completed, 2));
            assert_eq!(current.total, 6);
        };
        assert_rows(&p, 4);

        p.receive(&event("check", "finalizing", None, 6));
        p.receive(&event("check", "repository_completed", Some("yak"), 6));
        p.receive(&event("check", "repository_started", Some("late"), 6));
        assert!(p.inventory().unwrap().finalizing);
        assert_rows(&p, 6);

        // The next check starts from nothing.
        p.finish_inventory("check");
        p.begin_inventory("again");
        p.receive(&event("check", "repository_failed", Some("zeta"), 6));
        assert!(p.inventory().unwrap().rows().is_empty());
        assert_eq!(p.inventory().unwrap().completed, 0);
    }
    #[test]
    fn clear_progress_and_cancellation_only_affect_the_current_live_job() {
        use skillport_core::services::central_skills::{
            ClearCentralPhase as P, ClearCentralProgress, ClearCentralProgressStatus as S,
        };
        let event = |id: &str, status, completed| {
            CoreEvent::CentralClearProgress(ClearCentralProgress {
                job_id: id.into(),
                phase: P::Skills,
                status,
                completed,
                total: 10,
            })
        };
        let mut jobs = Progress::default();
        assert!(jobs.begin_clear("job-a"));
        assert!(!jobs.begin_clear("duplicate"));
        jobs.receive(&event("job-b", S::Running, 9));
        assert_eq!(jobs.line(), Some((0., false)));
        jobs.receive(&event("job-a", S::Running, 4));
        assert_eq!(jobs.line(), Some((0.4, false)));
        assert_eq!(jobs.cancel(Family::Clear).as_deref(), Some("job-a"));
        assert!(jobs.cancel(Family::Clear).is_none());
        jobs.receive(&event("job-a", S::Started, 5));
        assert_eq!(jobs.job(Family::Clear).status, Status::Cancelling);
        jobs.receive(&event("job-a", S::Cancelled, 5));
        jobs.receive(&event("job-a", S::Running, 8));
        assert!(jobs.line().is_none());
        assert_eq!(jobs.job(Family::Clear).completed, 5);
        assert!(jobs.begin_clear("job-b"));
        jobs.finish_clear("job-a", Status::Completed);
        assert_eq!(jobs.job(Family::Clear).status, Status::Running);
    }

    use super::*;
    use skillport_core::services::central_updates::CentralSkillUpdateProgressPayload;
    use skillport_core::services::portable_bundle::{
        PortableBundlePhase, PortableBundleProgressPayload,
    };

    #[test]
    fn tracks_the_maximum_active_ratio_ignores_late_jobs_and_hides_on_completion() {
        let update = |id: &str, status: &str, completed| {
            CoreEvent::SkillUpdateProgress(CentralSkillUpdateProgressPayload {
                job_id: id.into(),
                phase: "checking".into(),
                status: status.into(),
                total: 4,
                completed,
                succeeded: 0,
                failed: 0,
                skipped: 0,
                skill_id: None,
                skill_name: None,
                error: None,
            })
        };
        let bundle = |status| {
            CoreEvent::PortableBundleProgress(PortableBundleProgressPayload {
                job_id: "export".into(),
                phase: PortableBundlePhase::Export,
                status,
                total: 4,
                completed: 3,
                current_item: None,
            })
        };
        let mut jobs = Progress::default();
        assert!(jobs.line().is_none());
        jobs.receive(&update("old", "started", 1));
        jobs.receive(&update("new", "started", 2));
        jobs.receive(&update("old", "completed", 4));
        assert_eq!(jobs.line(), Some((0.5, false)));
        jobs.receive(&bundle(PortableBundleJobStatus::Running));
        assert_eq!(
            jobs.line(),
            Some((0.5, false)),
            "a previous visit cannot claim an idle job"
        );
        assert!(jobs.begin(Family::Bundle, "export"));
        jobs.receive(&bundle(PortableBundleJobStatus::Running));
        assert_eq!(jobs.line(), Some((0.75, false)));
        jobs.receive(&bundle(PortableBundleJobStatus::Failed));
        assert_eq!(jobs.line(), Some((0.5, true)));
        jobs.receive(&update("new", "completed", 4));
        assert!(jobs.line().is_none());
    }
}
