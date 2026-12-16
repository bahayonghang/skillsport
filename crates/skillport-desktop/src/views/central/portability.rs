//! Decisions and retry scope shared by the picker and import report.
pub use skillport_core::services::portable_bundle::{
    PortableBundleDecision as Decision, PortableBundleDecisionAction as Action,
    PortableBundleSkillIssue as Issue, PortableBundleSkillPreview as Skill,
    PortableBundleSkillStatus as Status,
};
use std::collections::{HashMap, HashSet};

pub struct Plan {
    rows: Vec<Option<Decision>>,
    taken: HashSet<String>,
    ids: Vec<String>,
    valid: Vec<bool>,
}

pub fn conflict(s: Status) -> bool {
    matches!(s, Status::Changed | Status::ExistsUnmanaged)
}

impl Plan {
    pub fn new(skills: &[Skill], existing: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        let ids = skills.iter().map(|s| s.id.clone()).collect::<Vec<_>>();
        let taken = ids
            .iter()
            .map(|s| s.to_lowercase())
            .chain(existing.into_iter().map(|s| s.as_ref().to_lowercase()))
            .collect();
        let mut plan = Self {
            rows: vec![None; skills.len()],
            taken,
            ids,
            valid: skills.iter().map(|s| s.status != Status::Invalid).collect(),
        };
        for (i, s) in skills.iter().enumerate() {
            match s.status {
                Status::New => plan.choose(i, Action::Overwrite, ""),
                Status::Identical => plan.choose(i, Action::Skip, ""),
                _ => (),
            }
        }
        plan
    }
    pub fn counts(&self) -> (usize, usize) {
        let pending = self
            .rows
            .iter()
            .zip(&self.valid)
            .filter(|(d, v)| **v && d.is_none())
            .count();
        let writes = self
            .rows
            .iter()
            .flatten()
            .filter(|d| d.action != Action::Skip)
            .count();
        (pending, writes)
    }
    pub fn filtered(&self, skills: &[Skill], filter: usize, q: &str) -> Vec<usize> {
        let q = q.trim().to_lowercase();
        skills
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                let matches = match filter {
                    0 => true,
                    1 => conflict(s.status),
                    i => {
                        [
                            Status::New,
                            Status::Changed,
                            Status::ExistsUnmanaged,
                            Status::Identical,
                            Status::Invalid,
                        ]
                        .get(i - 2)
                            == Some(&s.status)
                    }
                };
                matches
                    && (q.is_empty()
                        || s.id.to_lowercase().contains(&q)
                        || s.name.to_lowercase().contains(&q))
            })
            .map(|(i, _)| i)
            .collect()
    }
    pub fn bulk(&mut self, skills: &[Skill], action: Action) {
        for (i, _) in skills
            .iter()
            .enumerate()
            .filter(|(_, s)| conflict(s.status))
        {
            self.choose(i, action, "");
        }
    }
    pub fn choice(&self, i: usize) -> Option<&Decision> {
        self.rows.get(i)?.as_ref()
    }
    pub fn choose(&mut self, i: usize, action: Action, name: &str) {
        if self.valid[i] {
            self.rows[i] = Some(Decision {
                skill_id: self.ids[i].clone(),
                action,
                rename_to: (action == Action::Rename).then(|| name.trim().into()),
            });
        }
    }
    pub fn problem(&self, i: usize) -> Option<crate::i18n::Key> {
        use crate::i18n::keys::central::bundle::rename as r;
        let name = self.choice(i)?.rename_to.as_deref()?;
        let key = name.to_lowercase();
        if name.is_empty() {
            Some(r::empty)
        } else if !skillport_core::services::portable_bundle::is_portable_skill_id(name) {
            Some(r::invalid)
        } else if name == self.ids[i] {
            Some(r::same)
        } else if self.taken.contains(&key) {
            Some(r::taken)
        } else if self.rows.iter().enumerate().any(|(j, d)| {
            i != j
                && d.as_ref()
                    .and_then(|d| d.rename_to.as_ref())
                    .is_some_and(|s| s.to_lowercase() == key)
        }) {
            Some(r::duplicate)
        } else {
            None
        }
    }
    pub fn ready(&self) -> bool {
        let mut names = HashSet::new();
        self.rows.iter().zip(&self.valid).all(|(d, valid)| {
            !valid
                || d.as_ref().is_some_and(|d| {
                    d.rename_to.as_ref().is_none_or(|s| {
                        let key = s.to_lowercase();
                        skillport_core::services::portable_bundle::is_portable_skill_id(s)
                            && !self.taken.contains(&key)
                            && names.insert(key)
                    })
                })
        })
    }
    pub fn decisions(&self, only: Option<&HashSet<String>>) -> Option<Vec<Decision>> {
        self.ready().then(|| {
            self.rows
                .iter()
                .flatten()
                .map(|d| {
                    if only.is_some_and(|ids| !ids.contains(&d.skill_id)) {
                        Decision {
                            skill_id: d.skill_id.clone(),
                            action: Action::Skip,
                            rename_to: None,
                        }
                    } else {
                        d.clone()
                    }
                })
                .collect()
        })
    }
    pub fn retry(&self, failed: &[Issue], skipped: &[Issue]) -> HashSet<String> {
        let source: HashMap<_, _> = self
            .rows
            .iter()
            .flatten()
            .filter_map(|d| Some((d.rename_to.as_ref()?, &d.skill_id)))
            .collect();
        failed
            .iter()
            .chain(skipped.iter().filter(|i| i.code == "cancelled"))
            .map(|i| source.get(&i.id).copied().unwrap_or(&i.id).clone())
            .collect()
    }
}
pub fn file_name(label: &str, date: &str) -> String {
    let mut slug = label
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase();
    slug.truncate(40);
    if slug.is_empty() {
        slug = "central".into();
    }
    format!("skillport-{slug}-{date}.skillport")
}
pub fn bytes(n: u64) -> String {
    if n < 1024 {
        return format!("{n} B");
    }
    let mut value = n as f64;
    for unit in ["KB", "MB", "GB"] {
        value /= 1024.;
        if value < 1024. || unit == "GB" {
            return if value >= 10. {
                format!("{value:.0} {unit}")
            } else {
                format!("{value:.1} {unit}")
            };
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decisions_follow_a_bundle_through_conflicts_validation_and_retry() {
        use Status::*;
        let skills = [
            ("alpha", New),
            ("beta", Identical),
            ("gamma", Changed),
            ("delta", ExistsUnmanaged),
            ("omega", Invalid),
        ]
        .map(|(id, status)| Skill {
            id: id.into(),
            name: format!("{id} tool"),
            status,
            description: None,
            invalid_reason: None,
            has_github_source: false,
            file_count: 1,
            content_bytes: 12,
        });
        let mut plan = Plan::new(&skills, ["frontend-design"]);
        assert_eq!(plan.counts(), (2, 1));
        assert!(plan.decisions(None).is_none());
        assert_eq!(plan.filtered(&skills, 1, ""), [2, 3]);
        assert_eq!(plan.filtered(&skills, 6, ""), [4]);
        assert_eq!(plan.filtered(&skills, 0, "ALPHA TOOL"), [0]);
        plan.bulk(&skills, Action::Skip);
        assert_eq!(plan.counts(), (0, 1));
        plan.bulk(&skills, Action::Overwrite);
        assert_eq!(plan.counts(), (0, 3));
        for bad in [
            " ",
            "bad/name",
            "trailing.",
            "gamma",
            "Frontend-Design",
            "ALPHA",
        ] {
            plan.choose(2, Action::Rename, bad);
            assert!(plan.decisions(None).is_none());
        }
        plan.choose(2, Action::Rename, "shared");
        plan.choose(3, Action::Rename, "Shared");
        assert!(plan.decisions(None).is_none());
        plan.choose(2, Action::Overwrite, "");
        plan.choose(3, Action::Rename, "  delta-2 ");
        let all = plan.decisions(None).unwrap();
        assert_eq!(all.len(), 4);
        assert_eq!(all[1].action, Action::Skip);
        assert_eq!(all[3].rename_to.as_deref(), Some("delta-2"));
        let retry = plan.retry(
            &[Issue {
                id: "delta-2".into(),
                code: "write_failed".into(),
            }],
            &[
                Issue {
                    id: "alpha".into(),
                    code: "cancelled".into(),
                },
                Issue {
                    id: "beta".into(),
                    code: "identical".into(),
                },
            ],
        );
        assert_eq!(retry, HashSet::from(["alpha".into(), "delta".into()]));
        assert_eq!(
            plan.decisions(Some(&retry)).unwrap()[2].action,
            Action::Skip
        );
        assert_eq!(
            file_name("My Server #2", "2026-01-05"),
            "skillport-my-server-2-2026-01-05.skillport"
        );
        assert_eq!(
            file_name("本机", "2026-10-28"),
            "skillport-central-2026-10-28.skillport"
        );
        assert_eq!(
            [512, 1536, 50 * 1024 * 1024].map(bytes),
            ["512 B", "1.5 KB", "50 MB"]
        );
    }
}
