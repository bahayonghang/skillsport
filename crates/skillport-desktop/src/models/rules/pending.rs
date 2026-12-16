//! A task owns one slot until completion, supersession or a target switch.
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Job {
    List,
    Read,
    Write,
    Claude,
    Omp,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ticket(Job, u64);

#[derive(Default)]
pub(crate) struct Pending {
    pub target: Option<String>,
    serial: u64,
    slots: HashMap<Job, u64>,
}

impl Pending {
    pub fn set_target(&mut self, id: Option<&str>) -> bool {
        let id = id.filter(|id| *id == "local");
        if self.target.as_deref() == id {
            return false;
        }
        self.target = id.map(str::to_owned);
        self.slots.clear();
        true
    }

    pub fn has(&self, job: Job) -> bool {
        self.slots.contains_key(&job)
    }
    pub fn busy(&self) -> bool {
        self.has(Job::Write) || self.has(Job::Claude) || self.has(Job::Omp)
    }

    pub fn start(&mut self, job: Job) -> Option<Ticket> {
        self.target.as_ref()?;
        match job {
            Job::Claude | Job::Omp if !self.has(job) && !self.has(Job::Write) => (),
            _ if self.busy() => return None,
            _ => (),
        }
        if matches!(job, Job::Write | Job::Claude | Job::Omp | Job::List) {
            self.slots.remove(&Job::Read);
            self.slots.remove(&Job::List);
        }
        self.serial += 1;
        self.slots.insert(job, self.serial);
        Some(Ticket(job, self.serial))
    }

    pub fn owns(&self, Ticket(job, id): Ticket) -> bool {
        self.slots.get(&job) == Some(&id)
    }
    pub fn complete(&mut self, Ticket(job, id): Ticket) -> bool {
        if self.slots.get(&job) != Some(&id) {
            return false;
        }
        self.slots.remove(&job);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_writes_are_independent_and_supersede_pending_reads() {
        let mut p = Pending::default();
        p.set_target(Some("local"));
        let read = p.start(Job::Read).unwrap();
        let a = p.start(Job::Claude).unwrap();
        assert!(p.start(Job::Claude).is_none());
        let b = p.start(Job::Omp).unwrap();
        assert!(p.start(Job::Write).is_none());
        assert!(p.complete(a));
        assert!(p.has(Job::Omp));
        assert!(!p.complete(read));
        assert!(p.complete(b));
        assert!(!p.busy());
    }

    #[test]
    fn an_old_result_cannot_clear_a_new_request_or_cross_a_target_round_trip() {
        let mut active = Pending::default();
        assert!(active.start(Job::List).is_none());
        active.set_target(Some("local"));
        let first = active.start(Job::Read).unwrap();
        let second = active.start(Job::Read).unwrap();
        assert!(!active.complete(first));
        assert!(active.complete(second));
        let save = active.start(Job::Write).unwrap();
        active.set_target(None);
        assert!(active.start(Job::Write).is_none());
        active.set_target(Some("local"));
        let next = active.start(Job::Write).unwrap();
        assert!(!active.complete(save));
        assert!(active.complete(next));
    }
}
