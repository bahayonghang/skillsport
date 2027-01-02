//! Mount-key-based staging queue, writability gating, `reconcile`, and
//! pointer/keyboard range selection for Local Skill Audit (SkillPort 2.11, SA-05).

use std::collections::{BTreeMap, HashMap, HashSet};

use skillport_core::services::skill_audit::{
    AuditBatchSelection, AuditLinkType, AuditOptimizationAction, AuditSkillItem, BrokenLinkKind,
    SkillAuditReport,
};

/// Whether a single skill audit item is eligible for optimization writes.
///
/// Mirrors `skillport_core::services::skill_audit::simulate::check_mount_blocked`
/// so UI disablement and `reconcile` never drift from backend hard gates.
pub fn is_item_writable(item: &AuditSkillItem) -> bool {
    item.writable
        && item.ownership.allows_mutation()
        && !item.is_project
        && !item.has_pending_recovery
        && !matches!(
            item.link_type,
            AuditLinkType::Alias | AuditLinkType::UnreadableEntry
        )
        && item.broken_link_kind != Some(BrokenLinkKind::UnreadableEntry)
}

/// Whether `item` is a physical copy that may opt into `DeduplicateToSymlink`.
pub fn can_deduplicate_to_symlink(item: &AuditSkillItem) -> bool {
    if !is_item_writable(item) || item.link_type != AuditLinkType::Copy || item.is_platform_leftover
    {
        return false;
    }
    let central_identical = item.central_backed && item.central_content_matches == Some(true);
    let centralizable = item.central_skill_id.is_none()
        && item.central_content_matches.is_none()
        && item.skill_md_sha256.is_some();
    central_identical || centralizable
}

/// Whether every audit row sharing `mount_key` in `report` is present and writable.
pub fn is_mount_writable(report: &SkillAuditReport, mount_key: &str) -> bool {
    let mut found = false;
    for item in &report.skills {
        if item.mount_key == mount_key {
            found = true;
            if !is_item_writable(item) {
                return false;
            }
        }
    }
    found
}

/// Staged optimization queue keyed by canonical `mount_key` (`TKR-03`).
///
/// Two `display_key` rows sharing one Universal `~/.agents/skills/<slug>` mount
/// automatically merge into a single staged entry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StagingQueue {
    /// `mount_key -> requested_action` (`None` = backend default recommended action).
    entries: BTreeMap<String, Option<AuditOptimizationAction>>,
    /// Range-selection anchor stored by `display_key`.
    anchor: Option<String>,
}

impl StagingQueue {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains_mount(&self, mount_key: &str) -> bool {
        self.entries.contains_key(mount_key)
    }

    pub fn requested_action(&self, mount_key: &str) -> Option<AuditOptimizationAction> {
        self.entries.get(mount_key).copied().flatten()
    }

    pub fn anchor(&self) -> Option<&str> {
        self.anchor.as_deref()
    }

    pub fn set_anchor(&mut self, display_key: Option<String>) {
        self.anchor = display_key;
    }

    pub fn mount_keys(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }

    pub fn selections(&self) -> Vec<AuditBatchSelection> {
        self.entries
            .iter()
            .map(|(mount_key, &requested_action)| AuditBatchSelection {
                mount_key: mount_key.clone(),
                requested_action,
            })
            .collect()
    }

    /// Toggle `mount_key` if writable in `report`; updates `anchor` when `display_key` is given.
    /// Returns `true` if the staged set changed.
    pub fn toggle(
        &mut self,
        report: &SkillAuditReport,
        mount_key: &str,
        display_key: Option<String>,
    ) -> bool {
        if !is_mount_writable(report, mount_key) {
            return false;
        }
        if self.entries.remove(mount_key).is_none() {
            self.entries.insert(mount_key.to_string(), None);
        }
        if let Some(dk) = display_key {
            self.anchor = Some(dk);
        }
        true
    }

    /// Ensure `mount_key` is staged and set its explicit requested action override.
    pub fn set_action(
        &mut self,
        report: &SkillAuditReport,
        mount_key: &str,
        action: Option<AuditOptimizationAction>,
    ) -> bool {
        if !is_mount_writable(report, mount_key) {
            return false;
        }
        let changed = self.entries.get(mount_key).copied() != Some(action);
        self.entries.insert(mount_key.to_string(), action);
        changed
    }

    /// Stage every writable mount in the contiguous visible slice between `anchor`
    /// (or `fallback_start`, else `target_row`) and `target_row` (inclusive).
    /// Non-writable rows inside the range are skipped cleanly (`TKR-17`).
    pub fn stage_range_visible(
        &mut self,
        report: &SkillAuditReport,
        visible_rows: &[usize],
        fallback_start: Option<usize>,
        target_row: usize,
    ) -> bool {
        if target_row >= visible_rows.len() {
            return false;
        }
        let anchored_pos = self.anchor.as_deref().and_then(|anchor_dk| {
            visible_rows
                .iter()
                .position(|&skill_idx| report.skills[skill_idx].display_key == anchor_dk)
        });
        let start = match anchored_pos {
            Some(pos) => pos,
            None => {
                let s = fallback_start
                    .filter(|&i| i < visible_rows.len())
                    .unwrap_or(target_row);
                let anchor_dk = report.skills[visible_rows[s]].display_key.clone();
                self.anchor = Some(anchor_dk);
                s
            }
        };
        let (lo, hi) = if start <= target_row {
            (start, target_row)
        } else {
            (target_row, start)
        };
        let mut changed = false;
        for &skill_idx in &visible_rows[lo..=hi] {
            let item = &report.skills[skill_idx];
            if is_mount_writable(report, &item.mount_key)
                && !self.entries.contains_key(&item.mount_key)
            {
                self.entries.insert(item.mount_key.clone(), None);
                changed = true;
            }
        }
        changed
    }

    /// Stage every writable mount currently visible in `visible_rows` (`Ctrl+A`).
    pub fn select_all_visible(
        &mut self,
        report: &SkillAuditReport,
        visible_rows: &[usize],
    ) -> bool {
        let mut changed = false;
        for &skill_idx in visible_rows {
            let item = &report.skills[skill_idx];
            if is_mount_writable(report, &item.mount_key)
                && !self.entries.contains_key(&item.mount_key)
            {
                self.entries.insert(item.mount_key.clone(), None);
                changed = true;
            }
        }
        changed
    }

    /// Unstage all visible mounts (used by header select-all toggle when all visible are staged).
    pub fn unstage_visible(&mut self, report: &SkillAuditReport, visible_rows: &[usize]) -> bool {
        let mut changed = false;
        for &skill_idx in visible_rows {
            let mk = &report.skills[skill_idx].mount_key;
            if self.entries.remove(mk).is_some() {
                changed = true;
            }
        }
        changed
    }

    pub fn remove_mounts<'a>(&mut self, mount_keys: impl IntoIterator<Item = &'a str>) -> bool {
        let mut changed = false;
        for mk in mount_keys {
            if self.entries.remove(mk).is_some() {
                changed = true;
            }
        }
        if self.entries.is_empty() {
            self.anchor = None;
        }
        changed
    }

    pub fn clear(&mut self) -> bool {
        let had = !self.entries.is_empty() || self.anchor.is_some();
        self.entries.clear();
        self.anchor = None;
        had
    }

    /// Reconcile staged mounts against a refreshed `SkillAuditReport` (`TKR-03`).
    ///
    /// Drops any `mount_key` that disappeared or is no longer writable
    /// (`ReadOnlyPlugin`, `SkillsCliManaged`, `ParentAlias`, `has_pending_recovery`,
    /// `is_project`, `UnreadableEntry`, `Unknown`), and resets incompatible action overrides.
    pub fn reconcile(&mut self, report: &SkillAuditReport) -> bool {
        let mut by_mount: HashMap<&str, Vec<&AuditSkillItem>> = HashMap::new();
        let mut display_keys: HashSet<&str> = HashSet::new();
        for item in &report.skills {
            by_mount
                .entry(item.mount_key.as_str())
                .or_default()
                .push(item);
            display_keys.insert(item.display_key.as_str());
        }

        let before = self.entries.clone();
        self.entries.retain(|mk, requested| {
            let Some(items) = by_mount.get(mk.as_str()) else {
                return false;
            };
            if !items.iter().all(|item| is_item_writable(item)) {
                return false;
            }
            if *requested == Some(AuditOptimizationAction::DeduplicateToSymlink)
                && !items.iter().any(|item| can_deduplicate_to_symlink(item))
            {
                *requested = None;
            }
            true
        });

        let mut anchor_changed = false;
        if let Some(anchor) = &self.anchor {
            if !display_keys.contains(anchor.as_str()) {
                self.anchor = None;
                anchor_changed = true;
            }
        }
        self.entries != before || anchor_changed
    }

    /// Count staged `mount_key`s not represented by any currently visible row.
    pub fn outside_filter_count(&self, report: &SkillAuditReport, visible_rows: &[usize]) -> usize {
        if self.entries.is_empty() {
            return 0;
        }
        let visible_mounts: HashSet<&str> = visible_rows
            .iter()
            .filter_map(|&idx| report.skills.get(idx).map(|s| s.mount_key.as_str()))
            .collect();
        self.entries
            .keys()
            .filter(|mk| !visible_mounts.contains(mk.as_str()))
            .count()
    }
}
