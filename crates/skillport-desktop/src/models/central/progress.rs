//! Central's one-pixel activity indicator. Track job totals only. Never
//! retain a raw error, skill name or filesystem path in the progress line.
use skillport_core::events::CoreEvent;
use skillport_core::services::ai_tagging::AiTagProgressStatus;
use skillport_core::services::portable_bundle::PortableBundleJobStatus;

#[derive(Default)]
struct Job {
    id: String,
    ratio: Option<f32>,
    counts: (usize, usize),
    failed: bool,
}

impl Job {
    fn update(
        &mut self,
        id: &str,
        started: bool,
        running: bool,
        failed: bool,
        done: usize,
        total: usize,
    ) {
        if !started && !self.id.is_empty() && (self.id != id || self.ratio.is_none()) {
            return;
        }
        self.id = id.to_owned();
        self.counts = (done, total);
        self.ratio = running.then(|| {
            if total == 0 {
                0.
            } else {
                done.min(total) as f32 / total as f32
            }
        });
        self.failed = failed;
    }
}

#[derive(Default)]
pub struct Progress {
    ai: Job,
    updates: Job,
    bundle: Job,
}

impl Progress {
    /// Dashboard prioritizes AI tagging over updates. Portable bundle
    /// progress belongs only to the Central indicator.
    pub fn active_job(&self) -> Option<(usize, usize)> {
        [&self.ai, &self.updates]
            .into_iter()
            .find(|job| job.ratio.is_some())
            .map(|job| job.counts)
    }

    pub fn line(&self) -> Option<(f32, bool)> {
        let jobs = [&self.ai, &self.updates, &self.bundle];
        let max = jobs.iter().filter_map(|j| j.ratio).reduce(f32::max)?;
        Some((max, jobs.iter().any(|j| j.failed)))
    }

    pub fn receive(&mut self, event: &CoreEvent) {
        match event {
            CoreEvent::AiTagProgress(p) => {
                let active = !matches!(
                    p.status,
                    AiTagProgressStatus::Completed | AiTagProgressStatus::Cancelled
                );
                self.ai.update(
                    &p.job_id,
                    p.status == AiTagProgressStatus::Started,
                    active,
                    false,
                    p.completed,
                    p.total,
                );
            }
            CoreEvent::SkillUpdateProgress(p) => {
                let active = !matches!(p.status.as_str(), "completed" | "cancelled");
                self.updates.update(
                    &p.job_id,
                    p.status == "started",
                    active,
                    p.status == "completed" && p.failed > 0,
                    p.completed,
                    p.total,
                );
            }
            CoreEvent::PortableBundleProgress(p) => {
                let running = p.status == PortableBundleJobStatus::Running;
                let new = running && self.bundle.id != p.job_id && self.bundle.ratio.is_none();
                self.bundle.update(
                    &p.job_id,
                    new,
                    running,
                    p.status == PortableBundleJobStatus::Failed,
                    p.completed,
                    p.total,
                );
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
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
