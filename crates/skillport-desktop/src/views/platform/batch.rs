//! Installation uses skill IDs, while selection and partial failures belong
//! to a specific platform observation. Never use a display name as a key.
use super::{Rows, SkillForAgent};
use skillport_core::services::installation::BatchUninstallSkillRequest;
use std::collections::{HashMap, HashSet};

pub fn writable(row: &SkillForAgent) -> bool {
    !row.is_read_only && row.source_kind.as_deref() != Some("plugin")
}

#[derive(Clone)]
pub struct Batch {
    agent: String,
    rows: Vec<SkillForAgent>,
}

impl Rows {
    pub fn most_covered(
        &self,
        visible: &[usize],
        skills: &[crate::views::central::Row],
    ) -> Vec<String> {
        let counts: HashMap<_, _> = skills
            .iter()
            .map(|r| (&r.skill.id, r.installed.len()))
            .collect();
        let mut max = 0;
        let mut keys = vec![];
        for &index in visible {
            let row = &self.items[index].skill;
            if !writable(row) {
                continue;
            }
            let n = counts.get(&row.id).copied().unwrap_or(0);
            if n > max {
                max = n;
                keys.clear();
            }
            if n > 0 && n == max {
                keys.push(row.row_id.clone());
            }
        }
        keys
    }

    pub fn batch(&self, agent: &str, keys: &[&str]) -> Option<Batch> {
        let selected: HashSet<_> = keys.iter().copied().collect();
        let rows: Vec<_> = self
            .items
            .iter()
            .map(|row| &row.skill)
            .filter(|r| selected.contains(r.row_id.as_str()) && writable(r))
            .cloned()
            .collect();
        (!rows.is_empty() && rows.len() == selected.len()).then(|| Batch {
            agent: agent.to_owned(),
            rows,
        })
    }
}

impl Batch {
    pub fn agent(&self) -> &str {
        &self.agent
    }

    pub fn rows(&self) -> &[SkillForAgent] {
        &self.rows
    }

    /// Recheck the source on the bound target just before touching the filesystem.
    pub fn valid(&self, live: &[SkillForAgent]) -> bool {
        let by_key: HashMap<_, _> = live.iter().map(|r| (&r.row_id, r)).collect();
        self.rows.iter().all(|row| {
            by_key.get(&row.row_id).is_some_and(|now| {
                writable(now)
                    && row.id == now.id
                    && row.dir_path == now.dir_path
                    && row.source_kind == now.source_kind
            })
        })
    }

    pub fn ids(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        self.rows
            .iter()
            .filter(|s| seen.insert(&s.id))
            .map(|s| s.id.clone())
            .collect()
    }

    pub fn requests(&self) -> Vec<BatchUninstallSkillRequest> {
        self.rows
            .iter()
            .map(|s| BatchUninstallSkillRequest {
                skill_id: s.id.clone(),
                row_id: (self.agent == "claude-code" && s.source_kind.as_deref() == Some("user"))
                    .then(|| s.row_id.clone()),
            })
            .collect()
    }

    pub fn failure_key(&self, id: &str, key: Option<&str>) -> String {
        self.rows
            .iter()
            .find(|s| s.id == id && key.is_none_or(|k| k == s.row_id))
            .map(|s| s.row_id.clone())
            .unwrap_or_else(|| id.to_owned())
    }
}
