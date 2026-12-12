//! Per-family counts for the Central task center and progress line. Keep
//! reviewed counters, never raw errors, skill names or filesystem paths.
use skillport_core::events::CoreEvent;
use skillport_core::services::ai_tagging::AiTagProgressStatus;
use skillport_core::services::central_skills::{ClearCentralPhase, ClearCentralProgressStatus};
use skillport_core::services::portable_bundle::{PortableBundleJobStatus, PortableBundlePhase};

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
    Failed,
    Cancelled,
}

impl Status {
    pub fn active(self) -> bool {
        matches!(self, Self::Running | Self::Cancelling)
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Job {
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
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Progress {
    ai: Job,
    updates: Job,
    bundle: Job,
    clear: Job,
}

impl Progress {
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
            self.jobs().any(|(_, job)| job.status == Status::Failed),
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

    fn mutable(&mut self, family: Family) -> &mut Job {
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
            CoreEvent::AiTagProgress(p) => {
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
            CoreEvent::SkillUpdateProgress(p) => {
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
            CoreEvent::PortableBundleProgress(p) => {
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
                    status == Running && !self.bundle.status.active(),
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
        assert_eq!(jobs.line(), Some((0.75, false)));
        jobs.receive(&bundle(PortableBundleJobStatus::Failed));
        assert_eq!(jobs.line(), Some((0.5, true)));
        jobs.receive(&update("new", "completed", 4));
        assert!(jobs.line().is_none());
    }
}
