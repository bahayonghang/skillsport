//! Central list, search and facet calculations.

use skillport_core::db::SkillUpdateStatus;
use skillport_core::services::central_skills::SkillWithLinks;

/// The full record remains available to detail and mutation actions. Prepare
/// lookups and timestamps once per load, not in a comparator or render loop.
#[derive(Debug)]
pub struct Row {
    pub skill: SkillWithLinks,
    pub status: Option<SkillUpdateStatus>,
    pub review: bool,
    pub installed: Vec<String>,
    pub created: Option<i64>,
    pub updated: Option<i64>,
    pub search: String,
    name: String,
}

impl Row {
    pub fn new(skill: SkillWithLinks, status: Option<SkillUpdateStatus>, review: bool) -> Self {
        let mut installed = Vec::new();
        for id in skill.linked_agents.iter().chain(&skill.shared_root_agents) {
            if !installed.contains(id) {
                installed.push(id.clone());
            }
        }
        let timestamp = |raw: &str| {
            query::timestamp(if raw.is_empty() {
                &skill.scanned_at
            } else {
                raw
            })
        };
        let created = timestamp(&skill.created_at);
        let updated = if skill.created_at == skill.updated_at {
            created
        } else {
            timestamp(&skill.updated_at)
        };
        let name = skill.name.to_lowercase();
        let search = [
            Some(&skill.name),
            skill.description.as_ref(),
            skill.repository.as_ref().map(|r| &r.name),
            skill.source_path.as_ref(),
        ]
        .into_iter()
        .flatten()
        .chain(skill.tags.iter().map(|t| &t.name))
        .filter(|part| !part.trim().is_empty())
        .map(|part| part.as_str())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
        Self {
            skill,
            status,
            review,
            installed,
            created,
            updated,
            search,
            name,
        }
    }

    pub fn has_update(&self) -> bool {
        self.status == Some(SkillUpdateStatus::UpdateAvailable)
    }

    pub fn untagged(&self) -> bool {
        self.skill.tags.iter().all(|tag| tag.id == "uncategorized")
    }

    pub fn unassigned(&self) -> bool {
        self.skill.is_source_unknown
            || self
                .skill
                .repository
                .as_ref()
                .is_some_and(|repo| repo.is_unknown)
    }
}

pub mod portability;
pub mod updates;
mod view;
pub use view::{Installed, Sort, View};

use super::platform_targets::{UNIVERSAL_REGISTRY, UNIVERSAL_TARGET_ID};
use skillport_core::db::SkillTag;
use std::cmp::Ordering;
use std::collections::HashMap;

pub const SMART: [&str; 4] = ["all", "uncategorized", "updates", "ai-review"];

#[derive(Default, Debug)]
pub struct Counts {
    pub repositories: HashMap<String, usize>,
    pub tags: HashMap<String, usize>,
    pub smart: [usize; 4],
}

#[derive(Default, Debug)]
pub struct Projection {
    pub counts: Counts,
    pub matches: Vec<usize>,
    pub invalid: Vec<String>,
}

pub(super) fn natural(mut a: &str, mut b: &str) -> Ordering {
    while let (Some(x), Some(y)) = (a.as_bytes().first(), b.as_bytes().first()) {
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
            let (aa, ar) = a.split_at(digits(a));
            let (bb, br) = b.split_at(digits(b));
            let aa = aa.trim_start_matches('0');
            let bb = bb.trim_start_matches('0');
            let cmp = aa.len().cmp(&bb.len()).then_with(|| aa.cmp(bb));
            if cmp != Ordering::Equal {
                return cmp;
            }
            (a, b) = (ar, br);
        } else {
            let x = a.chars().next().unwrap();
            let y = b.chars().next().unwrap();
            if x != y {
                return x.cmp(&y);
            }
            a = &a[x.len_utf8()..];
            b = &b[y.len_utf8()..];
        }
    }
    a.len().cmp(&b.len())
}

fn compare(a: &Row, b: &Row, view: &View) -> Ordering {
    let primary = match view.sort {
        Sort::Name => natural(&a.name, &b.name),
        Sort::Created => a.created.cmp(&b.created),
        Sort::Updated => a.updated.cmp(&b.updated),
        Sort::Installed => a.installed.len().cmp(&b.installed.len()),
    };
    let ordered = if view.descending {
        primary.reverse()
    } else {
        primary
    };
    ordered.then_with(|| natural(&a.name, &b.name))
}

fn matches_installed(row: &Row, installed: &Installed) -> bool {
    match installed {
        Installed::All => true,
        Installed::Any => !row.installed.is_empty(),
        Installed::Platform(id) if id == UNIVERSAL_TARGET_ID => UNIVERSAL_REGISTRY
            .iter()
            .any(|m| m.global_group && row.installed.iter().any(|i| i == m.id)),
        Installed::Platform(id) => row.installed.contains(id),
    }
}

fn increment(counts: &mut HashMap<String, usize>, key: &str) {
    if let Some(count) = counts.get_mut(key) {
        *count += 1;
    } else {
        counts.insert(key.to_owned(), 1);
    }
}

/// One-shot, unfiltered results prepared alongside the local startup snapshot.
/// Platform labels, toggles and the presentation are bound by the live page.
pub(crate) struct InitialList {
    pub projection: Projection,
    pub rows: Vec<(usize, crate::ui::skill_card::CardCore)>,
}

impl InitialList {
    pub fn prepare(rows: &[Row], tags: &[SkillTag]) -> Self {
        let view = View::parse("");
        let projection = project(rows, tags, &view, chrono::Utc::now().timestamp_millis());
        let rows = projection
            .matches
            .iter()
            .map(|&index| (index, rows[index].card_core()))
            .collect();
        Self { projection, rows }
    }

    pub fn accepts(&self, view: &View) -> bool {
        let mut initial = View::parse("");
        initial.presentation = view.presentation;
        *view == initial
    }
}

impl Row {
    pub(crate) fn card_core(&self) -> crate::ui::skill_card::CardCore {
        crate::ui::skill_card::CardCore::new(self.skill.id.clone(), self.skill.name.clone())
    }
}

/// Counts exclude search and their own dimension. Smart views always refer
/// to the whole library. Return indices into the same immutable snapshot.
pub fn project(rows: &[Row], tags: &[SkillTag], view: &View, now: i64) -> Projection {
    let mut query = query::Query::parse(&view.q);
    let mut result = Projection {
        invalid: std::mem::take(&mut query.invalid),
        ..Projection::default()
    };
    let matches_query = query.matcher(now);
    let counts = &mut result.counts;
    counts.tags.extend(tags.iter().map(|t| (t.id.clone(), 0)));
    let selected: Vec<_> = view
        .tags
        .iter()
        .map(String::as_str)
        .filter(|id| tags.is_empty() || SMART.contains(id) || counts.tags.contains_key(*id))
        .collect();
    for (index, row) in rows.iter().enumerate() {
        let smart = [true, row.untagged(), row.has_update(), row.review];
        for (count, hit) in counts.smart.iter_mut().zip(smart) {
            *count += usize::from(hit);
        }
        let repo = row.skill.repository.as_ref().map(|r| r.id.as_str());
        let matches_repo = match view.repo.as_deref() {
            None | Some("all") => true,
            Some("unassigned") => row.unassigned(),
            Some(id) => Some(id) == repo,
        };
        let matches_tags = selected.is_empty()
            || selected.iter().any(|id| {
                SMART
                    .iter()
                    .position(|key| key == id)
                    .map_or_else(|| row.skill.tags.iter().any(|t| t.id == *id), |i| smart[i])
            });
        if matches_repo {
            for tag in &row.skill.tags {
                increment(&mut counts.tags, &tag.id);
            }
        }
        if matches_tags {
            increment(&mut counts.repositories, "all");
            if row.unassigned() {
                increment(&mut counts.repositories, "unassigned");
            }
            if let Some(id) = repo {
                increment(&mut counts.repositories, id);
            }
        }
        if matches_tags
            && matches_repo
            && matches_installed(row, &view.installed)
            && matches_query(row)
        {
            result.matches.push(index);
        }
    }
    result
        .matches
        .sort_by(|&a, &b| compare(&rows[a], &rows[b], view));
    result
}

pub fn visible_tag(tag: &SkillTag, counts: &Counts) -> bool {
    tag.id != "uncategorized"
        && (!tag.is_builtin || counts.tags.get(&tag.id).copied().unwrap_or(0) > 0)
}

mod groups;
pub use groups::{group, repositories, Group, Title};

pub mod actions;
pub mod query;
#[cfg(test)]
mod tests;
