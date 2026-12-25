//! Usage view projections. No GPUI state, clock or I/O.

pub mod layout;
mod order;
pub use order::{by_name, grouped, Direction, Order, SortKey};

/// The days of `days`, which are in order, that have come by `today`. The core
/// fills the last week up to its Sunday.
pub fn until(days: &[DayCount], today: chrono::NaiveDate) -> &[DayCount] {
    let today = today.to_string();
    &days[..days.partition_point(|day| day.date <= today)]
}

/// One sort per snapshot. Interaction only reads an already classified cell.
pub fn heat_levels(counts: &[i64]) -> Vec<usize> {
    let mut positive: Vec<_> = counts.iter().copied().filter(|n| *n > 0).collect();
    positive.sort_unstable();
    if positive.len() < 5 {
        let max = positive.last().copied().unwrap_or(1) as f64;
        return counts
            .iter()
            .map(|&n| (n as f64 / max * 5.).ceil() as usize)
            .collect();
    }
    let cuts = [0.25, 0.5, 0.75, 0.9].map(|p| {
        let i = (positive.len() - 1) as f64 * p;
        let a = positive[i.floor() as usize];
        let b = positive[i.ceil() as usize];
        a as f64 + (b - a) as f64 * i.fract()
    });
    counts
        .iter()
        .map(|&n| {
            if n <= 0 {
                0
            } else {
                1 + cuts.partition_point(|c| *c < n as f64)
            }
        })
        .collect()
}

use skillport_core::services::usage::{
    aggregate::{DayCount, RecentSkillCall, SkillUsageSummary},
    UsageSkillMatchStatus,
};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Installed,
    Unlinked,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Count,
    Recent,
    Name,
}
impl SortKey for Sort {
    fn first(self) -> Direction {
        match self {
            Sort::Count | Sort::Recent => Direction::Descending,
            Sort::Name => Direction::Ascending,
        }
    }
}

/// The rows `filter` lets through, in `order`. Skills it cannot tell apart go
/// by their last call, newest first, and then by name, in either direction.
pub fn ranking(rows: &[SkillUsageSummary], filter: Filter, order: Order<Sort>) -> Vec<usize> {
    let mut ranks: Vec<_> = (0..rows.len())
        .filter(|&i| {
            let installed = rows[i].match_status == UsageSkillMatchStatus::Matched;
            match filter {
                Filter::All => true,
                Filter::Installed => installed,
                Filter::Unlinked => !installed,
            }
        })
        .collect();
    ranks.sort_unstable_by(|&a, &b| {
        let (a, b) = (&rows[a], &rows[b]);
        let name = || by_name(&a.skill, &b.skill);
        order
            .apply(match order.key {
                Sort::Count => a.count.cmp(&b.count),
                Sort::Recent => a.last_used_ms.cmp(&b.last_used_ms),
                Sort::Name => name(),
            })
            .then_with(|| b.last_used_ms.cmp(&a.last_used_ms))
            .then_with(name)
    });
    ranks
}

pub fn project_name(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
}

/// Avoid putting session IDs or project paths in element identifiers.
pub fn recent_keys(calls: &[RecentSkillCall]) -> Vec<u64> {
    let mut seen = HashMap::new();
    calls
        .iter()
        .map(|call| {
            let fact = (
                &call.skill,
                call.timestamp_ms,
                &call.project,
                &call.session_id,
                &call.source,
            );
            let ordinal = seen.entry(fact).or_insert(0usize);
            let mut hash = DefaultHasher::new();
            (fact, *ordinal).hash(&mut hash);
            *ordinal += 1;
            hash.finish()
        })
        .collect()
}

use skillport_core::services::usage::aggregate::{
    UnusedSkillEntry, UnusedSkillOrigin, UnusedSkillStatus, UnusedSkillsReport,
};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lock {
    Pending,
    Shared,
    ReadOnly,
    Kind,
    NoRow,
}
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Install {
    pub skill: String,
    pub agent: String,
    pub row: Option<String>,
}
#[derive(Debug, Clone)]
pub struct Target {
    pub id: Install,
    pub disabled: Option<Lock>,
}

pub fn targets(item: &UnusedSkillEntry) -> Vec<Target> {
    match item.origin {
        UnusedSkillOrigin::Central => item
            .agents
            .iter()
            .map(|a| Target {
                id: Install {
                    skill: item.skill_id.clone().unwrap_or_default(),
                    agent: a.agent_id.clone(),
                    row: None,
                },
                disabled: if a.has_pending_recovery {
                    Some(Lock::Pending)
                } else if a.agent_id == "central" || a.link_type == "native" {
                    Some(Lock::Shared)
                } else if item.skill_id.is_none() {
                    Some(Lock::NoRow)
                } else {
                    None
                },
            })
            .collect(),
        UnusedSkillOrigin::Platform => item
            .installs
            .iter()
            .map(|a| Target {
                id: Install {
                    skill: a.skill_id.clone(),
                    agent: a.agent_id.clone(),
                    row: a.row_id.clone(),
                },
                disabled: if a.has_pending_recovery {
                    Some(Lock::Pending)
                } else if a.is_read_only {
                    Some(Lock::ReadOnly)
                } else if a.source_kind.as_deref() != Some("user") {
                    Some(Lock::Kind)
                } else if a.row_id.as_deref().is_none_or(str::is_empty) {
                    Some(Lock::NoRow)
                } else {
                    None
                },
            })
            .collect(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnusedSort {
    /// By the last call, or none at all.
    Idle,
    Name,
    Source,
}
impl SortKey for UnusedSort {
    /// What to clean up first, or A to Z.
    fn first(self) -> Direction {
        Direction::Ascending
    }
}
pub struct Unused {
    pub days: u32,
    pub status: Option<UnusedSkillStatus>,
    pub order: Order<UnusedSort>,
}
impl Default for Unused {
    fn default() -> Self {
        Self {
            days: 90,
            status: None,
            order: Order::by(UnusedSort::Idle),
        }
    }
}

#[derive(Default)]
pub struct Projection {
    pub count: usize,
    pub total: usize,
    pub rows: Vec<UnusedRow>,
}
/// A skill in the central library, or on one platform.
pub struct UnusedRow {
    pub index: usize,
    /// The platform.
    pub agent: Option<String>,
    pub status: UnusedSkillStatus,
}

impl UnusedRow {
    pub fn entry<'a>(&self, report: &'a UnusedSkillsReport) -> &'a UnusedSkillEntry {
        if self.agent.is_some() {
            &report.platforms[self.index]
        } else {
            &report.central[self.index]
        }
    }

    /// Tells the row from the others in any order, and finds it in the next
    /// report: a button must not act on a skill that took its place.
    pub fn key(&self, report: &UnusedSkillsReport) -> u64 {
        let entry = self.entry(report);
        let mut hash = DefaultHasher::new();
        (&self.agent, &entry.skill_id, &entry.name).hash(&mut hash);
        hash.finish()
    }

    /// The central library before the platforms, those A to Z.
    fn by_source(&self, other: &Self) -> Ordering {
        match (&self.agent, &other.agent) {
            (Some(a), Some(b)) => by_name(a, b),
            (a, b) => a.is_some().cmp(&b.is_some()),
        }
    }
}
impl Unused {
    pub fn project(&self, report: &UnusedSkillsReport, now: i64) -> Projection {
        let mut out = Projection::default();
        for (index, entry) in report
            .central
            .iter()
            .enumerate()
            .chain(report.platforms.iter().enumerate())
        {
            let status = if entry.call_count == 0 {
                UnusedSkillStatus::NeverUsed
            } else if let Some(last) = entry.last_used_ms {
                if now.saturating_sub(last) < i64::from(self.days) * 86_400_000 {
                    continue;
                }
                UnusedSkillStatus::Stale
            } else {
                entry.status
            };
            out.total += 1;
            if self.status.is_some_and(|s| s != status) {
                continue;
            }
            match entry.origin {
                UnusedSkillOrigin::Central => out.rows.push(UnusedRow {
                    index,
                    agent: None,
                    status,
                }),
                UnusedSkillOrigin::Platform => {
                    let agents = entry
                        .installs
                        .iter()
                        .map(|a| &a.agent_id)
                        .collect::<BTreeSet<_>>();
                    if agents.is_empty() {
                        continue;
                    }
                    out.rows.extend(agents.into_iter().map(|a| UnusedRow {
                        index,
                        agent: Some(a.clone()),
                        status,
                    }));
                }
            }
            out.count += 1;
        }
        // One order for all sources. Rows the chosen column cannot tell apart go
        // by their last call, oldest first, then by name and by source.
        out.rows.sort_by(|a, b| {
            let (one, other) = (a.entry(report), b.entry(report));
            let last = |e: &UnusedSkillEntry| e.last_used_ms.filter(|_| e.call_count != 0);
            let idle = || last(one).cmp(&last(other));
            let name = || by_name(&one.name, &other.name);
            self.order
                .apply(match self.order.key {
                    UnusedSort::Idle => idle(),
                    UnusedSort::Name => name(),
                    UnusedSort::Source => a.by_source(b),
                })
                .then_with(idle)
                .then_with(name)
                .then_with(|| a.by_source(b))
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unused_is_reclassified_per_threshold_and_keeps_every_observation() {
        use skillport_core::services::usage::aggregate::*;
        let install = |agent: &str, kind: &str| UnusedPlatformInstall {
            agent_id: agent.into(),
            skill_id: "id".into(),
            row_id: Some(format!("{agent}-{kind}")),
            source_kind: Some(kind.into()),
            link_type: "copy".into(),
            is_read_only: false,
            installed_path: String::new(),
            has_pending_recovery: false,
        };
        let mut item = UnusedSkillEntry {
            skill_id: None,
            name: "test".into(),
            origin: UnusedSkillOrigin::Platform,
            agents: vec![],
            installs: vec![
                install("a", "user"),
                install("a", "plugin"),
                install("b", "user"),
            ],
            status: UnusedSkillStatus::Stale,
            call_count: 1,
            last_used_ms: Some(0),
            static_token_estimate: None,
            static_byte_count: None,
            match_status: UsageSkillMatchStatus::Unmatched,
            installed_path: None,
        };
        let rows = targets(&item);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].id.row.as_deref(), Some("a-user"));
        assert_eq!(rows[1].disabled, Some(Lock::Kind));
        assert_eq!(rows[2].id.agent, "b");
        item.installs[0].row_id = None;
        item.installs[1].is_read_only = true;
        item.installs[2].has_pending_recovery = true;
        assert_eq!(
            targets(&item)
                .iter()
                .map(|t| t.disabled.unwrap())
                .collect::<Vec<_>>(),
            [Lock::NoRow, Lock::ReadOnly, Lock::Pending]
        );
        let report = UnusedSkillsReport {
            central: vec![],
            platforms: vec![item.clone()],
        };
        let now = 60 * 86_400_000i64;
        assert_eq!(Unused::default().project(&report, now).count, 0);
        let mut filters = Unused {
            days: 60,
            ..Default::default()
        };
        let visible = filters.project(&report, now);
        assert_eq!(
            (visible.total, visible.count, visible.rows.len()),
            (1, 1, 2)
        );
        filters.status = Some(UnusedSkillStatus::NeverUsed);
        assert!(filters.project(&report, now).rows.is_empty());
        item.origin = UnusedSkillOrigin::Central;
        item.skill_id = Some("test".into());
        for link in ["native", "copy"] {
            item.agents.push(UnusedAgentInstall {
                agent_id: "a".into(),
                installed_path: String::new(),
                link_type: link.into(),
                has_pending_recovery: false,
            });
        }
        let rows = targets(&item);
        assert_eq!(rows[0].disabled, Some(Lock::Shared));
        assert_eq!(rows[1].id.row, None);
        assert!(rows[1].disabled.is_none());
    }

    #[test]
    fn unused_rows_have_one_order_across_their_sources_and_keep_their_keys() {
        use skillport_core::services::usage::aggregate::*;
        const DAY: i64 = 86_400_000;
        // Used last on day `last`; `agents` for one that is not in the library.
        let skill = |name: &str, last: Option<i64>, agents: &[&str]| UnusedSkillEntry {
            skill_id: agents.is_empty().then(|| name.into()),
            name: name.into(),
            origin: if agents.is_empty() {
                UnusedSkillOrigin::Central
            } else {
                UnusedSkillOrigin::Platform
            },
            agents: vec![],
            installs: agents
                .iter()
                .map(|agent| UnusedPlatformInstall {
                    agent_id: (*agent).into(),
                    skill_id: name.into(),
                    row_id: None,
                    source_kind: None,
                    link_type: "copy".into(),
                    is_read_only: false,
                    installed_path: String::new(),
                    has_pending_recovery: false,
                })
                .collect(),
            status: UnusedSkillStatus::Stale,
            call_count: i64::from(last.is_some()),
            last_used_ms: last.map(|day| day * DAY),
            static_token_estimate: None,
            static_byte_count: None,
            match_status: UsageSkillMatchStatus::Unmatched,
            installed_path: None,
        };
        let mut report = UnusedSkillsReport {
            central: vec![
                skill("a", Some(3), &[]),
                skill("B", None, &[]),
                skill("c", Some(1), &[]),
            ],
            platforms: vec![
                skill("a", Some(2), &["Y", "x"]),
                skill("b", None, &["x"]),
                skill("D", Some(1), &["Y"]),
            ],
        };
        let rows = |order, report: &UnusedSkillsReport| {
            let filters = Unused {
                order,
                ..Default::default()
            };
            let rows = filters.project(report, 200 * DAY);
            assert_eq!((rows.total, rows.count, rows.rows.len()), (6, 6, 7));
            let names = rows.rows.iter().map(|row| {
                let source = row.agent.as_deref().unwrap_or("-");
                format!("{}{source}", row.entry(report).name)
            });
            let keys = rows.rows.iter().map(|row| row.key(report));
            names.zip(keys).collect::<Vec<_>>()
        };
        let names = |order| {
            let rows = rows(order, &report).into_iter().map(|(name, _)| name);
            rows.collect::<Vec<_>>().join(" ")
        };
        for (key, first, second) in [
            (
                UnusedSort::Idle,
                "B- bx c- DY ax aY a-",
                "a- ax aY c- DY B- bx",
            ),
            (
                UnusedSort::Name,
                "ax aY a- B- bx c- DY",
                "DY c- bx B- ax aY a-",
            ),
            (
                UnusedSort::Source,
                "B- c- a- bx ax DY aY",
                "DY aY bx ax B- c- a-",
            ),
        ] {
            let order = Order::by(key);
            assert_eq!(names(order), first, "{key:?}");
            assert_eq!(names(order.click(key)), second, "{key:?}");
        }

        // The next report has the skills in other places.
        let keyed = |report: &UnusedSkillsReport| {
            let order = Order::by(UnusedSort::Name);
            rows(order, report).into_iter().collect::<HashMap<_, _>>()
        };
        let keys = keyed(&report);
        assert_eq!(keys.values().collect::<BTreeSet<_>>().len(), 7);
        report.central.reverse();
        report.platforms.reverse();
        assert_eq!(keyed(&report), keys);
    }

    #[test]
    fn ranking_filters_the_whole_snapshot_before_sort_and_recent_preserves_duplicates() {
        use skillport_core::services::usage::{aggregate::*, UsageSkillMatchStatus::*};
        let mut rows = (0..10000)
            .map(|i| SkillUsageSummary {
                skill: format!("skill-{i:05}"),
                count: 1,
                projects: 1,
                sessions: 1,
                last_used_ms: 1,
                match_status: Matched,
                resolved_skill_id: Some(i.to_string()),
                static_token_estimate: None,
                static_byte_count: None,
            })
            .collect::<Vec<_>>();
        rows[51].last_used_ms = 2;
        rows[9998].match_status = Ambiguous;
        rows[9999].match_status = Unmatched;
        rows[9999].count = 3;
        assert_eq!(
            &ranking(&rows, Filter::All, Order::by(Sort::Count))[..3],
            &[9999, 51, 0]
        );
        let recent = ranking(&rows, Filter::Installed, Order::by(Sort::Recent));
        assert_eq!(recent.len(), 9998);
        assert_eq!(recent[0], 51);
        assert_eq!(
            ranking(&rows, Filter::Unlinked, Order::by(Sort::Name)),
            [9998, 9999]
        );
        let call = RecentSkillCall {
            skill: "review".into(),
            timestamp_ms: 1,
            project: "D:/box/private/project/".into(),
            session_id: "abc".into(),
            source: "Claude".into(),
            match_status: Unmatched,
            resolved_skill_id: None,
        };
        assert_eq!(project_name(&call.project), "project");
        assert_eq!(project_name(r"D:\box\private\project"), "project");
        let mut other = call.clone();
        other.source = "Codex".into();
        let keys = recent_keys(&[call.clone(), call.clone()]);
        assert_ne!(keys[0], keys[1]);
        let more = recent_keys(&[other, call.clone(), call]);
        assert_ne!(keys[0], more[0]);
        assert_eq!(keys, more[1..]);
    }

    #[test]
    fn turning_an_order_round_moves_only_the_skills_that_differ() {
        use skillport_core::services::usage::{aggregate::*, UsageSkillMatchStatus::*};
        let rows = [("b", 2, 10), ("a", 2, 10), ("c", 2, 30), ("d", 5, 1)].map(
            |(name, count, last_used_ms)| SkillUsageSummary {
                skill: name.into(),
                count,
                projects: 1,
                sessions: 1,
                last_used_ms,
                match_status: Matched,
                resolved_skill_id: None,
                static_token_estimate: None,
                static_byte_count: None,
            },
        );
        for (key, first, second) in [
            (Sort::Count, "dcab", "cabd"),
            (Sort::Recent, "cabd", "dabc"),
            (Sort::Name, "abcd", "dcba"),
        ] {
            let names = |order| {
                ranking(&rows, Filter::All, order)
                    .into_iter()
                    .map(|i| rows[i].skill.as_str())
                    .collect::<String>()
            };
            let order = Order::by(key);
            assert_eq!(names(order), first, "{key:?}");
            assert_eq!(names(order.click(key)), second, "{key:?}");
            assert_eq!(names(order.click(key).click(key)), first, "{key:?}");
        }
    }

    #[test]
    fn days_to_come_are_neither_shown_nor_part_of_the_levels() {
        let days = [
            ("2025-12-30", 1),
            ("2025-12-31", 2),
            ("2026-01-01", 4),
            // Counted by a machine whose clock is ahead.
            ("2026-01-02", 400),
        ]
        .map(|(date, count)| DayCount {
            date: date.into(),
            count,
        });
        let levels = |today: &str| {
            let shown = until(&days, today.parse().unwrap());
            heat_levels(&shown.iter().map(|d| d.count).collect::<Vec<_>>())
        };
        assert_eq!(levels("2026-01-01"), [2, 3, 5]);
        assert_eq!(levels("2026-01-02"), [1, 1, 1, 5]);
        assert_eq!(levels("2026-02-01"), [1, 1, 1, 5]);
        assert!(levels("2025-12-29").is_empty());
    }

    #[test]
    fn heat_levels_separate_zero_handle_sparse_days_and_interpolate_ties() {
        for (counts, expected) in [
            (vec![0, 0, 0, 0], vec![0; 4]),
            (vec![0, 1], vec![0, 5]),
            (vec![1, 4, 9, 16], vec![1, 2, 3, 5]),
            (vec![7; 6], vec![1; 6]),
            (vec![0, 1, 2, 3, 4, 5, 100], vec![0, 1, 1, 2, 3, 4, 5]),
            (
                vec![1, 2, 2, 2, 3, 3, 9_007_199_254_740_991],
                vec![1, 1, 1, 1, 3, 3, 5],
            ),
        ] {
            assert_eq!(heat_levels(&counts), expected);
        }
    }
}
