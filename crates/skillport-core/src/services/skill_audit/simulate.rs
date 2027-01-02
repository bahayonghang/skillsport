//! Deterministic batch optimization planning, `mount_key` merging,
//! ownership hard gating, and net physical/catalog delta simulation
//! (TKR-01, TKR-03, TKR-12, TKR-15).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

use super::apply_agent_collisions;
use super::disk::compute_directory_content_sha256;
use super::host_config::normalize_identity;
use super::optimize_types::{
    AgentCatalogTokenDelta, AuditBatchPlan, AuditBatchPlanItem, AuditBatchSelection,
    AuditBlockedPlanItem, AuditExpectedFingerprint, AuditOptimizationAction,
};
use super::parser::{
    compute_agent_budget_metrics, effective_catalog_tokens_for_visibility,
    estimate_catalog_entry_bytes,
};
use super::types::{
    AuditLinkType, AuditSkillItem, BrokenLinkKind, SkillAuditReport, SkillOwnership,
};

/// Build a deterministic optimization batch plan from an audit report and user
/// selections (accepting either `mount_key` or `display_key`).
pub fn simulate_batch_plan(
    report: &SkillAuditReport,
    selections: &[AuditBatchSelection],
) -> AuditBatchPlan {
    let mut items_by_mount: BTreeMap<&str, Vec<&AuditSkillItem>> = BTreeMap::new();
    let mut display_to_mount: HashMap<&str, &str> = HashMap::new();
    for item in &report.skills {
        items_by_mount
            .entry(item.mount_key.as_str())
            .or_default()
            .push(item);
        display_to_mount.insert(item.display_key.as_str(), item.mount_key.as_str());
    }

    // Deduplicate selections by canonical `mount_key` preserving order (TKR-03).
    let mut ordered_mounts: Vec<String> = Vec::new();
    let mut requested_by_mount: HashMap<String, Option<AuditOptimizationAction>> = HashMap::new();
    let mut unknown_selections: Vec<String> = Vec::new();

    for sel in selections {
        let resolved_key = if items_by_mount.contains_key(sel.mount_key.as_str()) {
            Some(sel.mount_key.as_str())
        } else {
            display_to_mount.get(sel.mount_key.as_str()).copied()
        };

        let Some(mk) = resolved_key else {
            if !unknown_selections.contains(&sel.mount_key) {
                unknown_selections.push(sel.mount_key.clone());
            }
            continue;
        };
        let mk_owned = mk.to_string();
        if let Some(existing) = requested_by_mount.get_mut(&mk_owned) {
            if existing.is_none() && sel.requested_action.is_some() {
                *existing = sel.requested_action;
            }
        } else {
            requested_by_mount.insert(mk_owned.clone(), sel.requested_action);
            ordered_mounts.push(mk_owned);
        }
    }

    let mut plan_items: Vec<AuditBatchPlanItem> = Vec::new();
    let mut blocked: Vec<AuditBlockedPlanItem> = Vec::new();

    for missing in unknown_selections {
        blocked.push(AuditBlockedPlanItem {
            mount_key: missing.clone(),
            path: String::new(),
            slug: missing,
            affected_agents: Vec::new(),
            ownership: SkillOwnership::Unknown,
            reason_code: "mount_not_found".to_string(),
            message: "Selected mount is not present in the current audit snapshot".to_string(),
        });
    }

    for mk in ordered_mounts {
        let mount_items = &items_by_mount[mk.as_str()];
        let requested = requested_by_mount[&mk];
        plan_single_mount(&mk, mount_items, requested, &mut plan_items, &mut blocked);
    }

    let (removed_mount_bytes, archive_added_bytes, net_physical_disk_delta_bytes) =
        compute_physical_disk_deltas(report, &plan_items);
    let agent_catalog_deltas = compute_agent_catalog_deltas(report, &plan_items);

    AuditBatchPlan {
        items: plan_items,
        blocked,
        removed_mount_bytes,
        archive_added_bytes,
        net_physical_disk_delta_bytes,
        agent_catalog_deltas,
    }
}

pub fn simulate_batch_plan_for_mounts(
    report: &SkillAuditReport,
    mount_keys: &[String],
) -> AuditBatchPlan {
    let selections: Vec<AuditBatchSelection> = mount_keys
        .iter()
        .map(AuditBatchSelection::default_action)
        .collect();
    simulate_batch_plan(report, &selections)
}

fn plan_single_mount(
    mount_key: &str,
    mount_items: &[&AuditSkillItem],
    requested: Option<AuditOptimizationAction>,
    plan_items: &mut Vec<AuditBatchPlanItem>,
    blocked: &mut Vec<AuditBlockedPlanItem>,
) {
    let mut affected_set: BTreeSet<String> = BTreeSet::new();
    let mut obs_ids: Vec<(String, String)> = Vec::new();
    let mut sorted_items: Vec<&AuditSkillItem> = mount_items.to_vec();
    sorted_items.sort_by(|a, b| a.agent_id.cmp(&b.agent_id));
    let primary = sorted_items[0];

    for item in &sorted_items {
        affected_set.insert(item.agent_id.clone());
        for ag in &item.affected_agents {
            affected_set.insert(ag.clone());
        }
        if let Some(row_id) = &item.observation_row_id {
            let pair = (item.agent_id.clone(), row_id.clone());
            if !obs_ids.contains(&pair) {
                obs_ids.push(pair);
            }
        }
    }
    let affected_agents: Vec<String> = affected_set.into_iter().collect();

    if let Some((ownership, reason_code, message)) = check_mount_blocked(&sorted_items) {
        blocked.push(AuditBlockedPlanItem {
            mount_key: mount_key.to_string(),
            path: primary.path.clone(),
            slug: primary.slug.clone(),
            affected_agents,
            ownership,
            reason_code,
            message,
        });
        return;
    }

    let (action, reason) = match classify_mount_action(primary, requested) {
        Ok(pair) => pair,
        Err((code, msg)) => {
            blocked.push(AuditBlockedPlanItem {
                mount_key: mount_key.to_string(),
                path: primary.path.clone(),
                slug: primary.slug.clone(),
                affected_agents,
                ownership: primary.ownership,
                reason_code: code.to_string(),
                message: msg.to_string(),
            });
            return;
        }
    };

    let content_sha256 = if primary.link_type == AuditLinkType::Copy {
        compute_directory_content_sha256(Path::new(&primary.path)).ok()
    } else {
        None
    };

    let expected_fingerprint = AuditExpectedFingerprint {
        link_type: primary.link_type,
        broken_link_kind: primary.broken_link_kind,
        symlink_target: primary.symlink_target.clone(),
        content_sha256,
        central_skill_id: primary.central_skill_id.clone(),
        repairable_central_uid: primary.repairable_central_uid.clone(),
    };

    plan_items.push(AuditBatchPlanItem {
        mount_key: mount_key.to_string(),
        path: primary.path.clone(),
        slug: primary.slug.clone(),
        skill_name: primary.name.clone(),
        primary_agent_id: primary.agent_id.clone(),
        affected_agents,
        action,
        physical_key: primary.physical_key.clone(),
        disk_bytes: primary.disk_bytes,
        catalog_tokens: primary.raw_catalog_tokens.unwrap_or(0),
        body_tokens: primary.body_tokens.unwrap_or(0),
        central_skill_id: primary.central_skill_id.clone(),
        repairable_central_uid: primary.repairable_central_uid.clone(),
        is_platform_leftover: primary.is_platform_leftover,
        observation_row_ids: obs_ids,
        reason,
        expected_fingerprint,
    });
}

fn check_mount_blocked(items: &[&AuditSkillItem]) -> Option<(SkillOwnership, String, String)> {
    for item in items {
        if item.link_type == AuditLinkType::UnreadableEntry
            || item.broken_link_kind == Some(BrokenLinkKind::UnreadableEntry)
        {
            return Some((
                SkillOwnership::Unknown,
                "unreadable_entry".to_string(),
                "Entry is unreadable and cannot be mutated safely".to_string(),
            ));
        }
        if item.is_project {
            return Some((
                item.ownership,
                "project_readonly".to_string(),
                "Project skills are read-only in Skill Audit".to_string(),
            ));
        }
        if item.ownership == SkillOwnership::ReadOnlyPlugin {
            return Some((
                SkillOwnership::ReadOnlyPlugin,
                "read_only_plugin".to_string(),
                "Plugin-provided skills are read-only".to_string(),
            ));
        }
        if item.ownership == SkillOwnership::ParentAlias || item.link_type == AuditLinkType::Alias {
            return Some((
                SkillOwnership::ParentAlias,
                "parent_alias".to_string(),
                "Entry is exposed via a parent-directory symlink alias".to_string(),
            ));
        }
        if item.ownership == SkillOwnership::SkillsCliManaged {
            return Some((
                SkillOwnership::SkillsCliManaged,
                "skills_cli_managed".to_string(),
                "Entry is owned by Skills CLI .skill-lock.json".to_string(),
            ));
        }
        if item.ownership == SkillOwnership::Unknown || !item.ownership.allows_mutation() {
            return Some((
                item.ownership,
                "unknown_ownership".to_string(),
                "Entry ownership is unknown and writes are refused".to_string(),
            ));
        }
        if item.has_pending_recovery {
            return Some((
                item.ownership,
                "pending_recovery".to_string(),
                "Skill has a pending Central recovery operation".to_string(),
            ));
        }
        if !item.writable {
            let reason = item
                .write_block_reason
                .clone()
                .unwrap_or_else(|| "not_writable".to_string());
            return Some((
                item.ownership,
                reason,
                "Entry is not writable under current audit policy".to_string(),
            ));
        }
    }
    None
}

fn classify_mount_action(
    primary: &AuditSkillItem,
    requested: Option<AuditOptimizationAction>,
) -> Result<(AuditOptimizationAction, String), (&'static str, &'static str)> {
    match primary.link_type {
        AuditLinkType::BrokenLink => {
            let Some(bkind) = primary.broken_link_kind else {
                return Err(("unreadable_entry", "Broken link kind is unknown"));
            };
            if bkind == BrokenLinkKind::UnreadableEntry {
                return Err(("unreadable_entry", "Unreadable link cannot be mutated"));
            }
            if let Some(uid) = &primary.repairable_central_uid {
                match requested {
                    None | Some(AuditOptimizationAction::RepairBrokenLinkToCentral) => Ok((
                        AuditOptimizationAction::RepairBrokenLinkToCentral,
                        format!("Reconnect broken link to Central skill `{uid}`"),
                    )),
                    Some(AuditOptimizationAction::CleanBrokenLink) => Ok((
                        AuditOptimizationAction::CleanBrokenLink,
                        "Remove broken link slot only (target files preserved)".to_string(),
                    )),
                    Some(_) => Err((
                        "action_not_applicable",
                        "Requested action does not apply to a broken link",
                    )),
                }
            } else {
                match requested {
                    None | Some(AuditOptimizationAction::CleanBrokenLink) => Ok((
                        AuditOptimizationAction::CleanBrokenLink,
                        "Remove unrepairable broken link slot only".to_string(),
                    )),
                    Some(_) => Err((
                        "action_not_applicable",
                        "Only CleanBrokenLink applies to an unrepairable broken link",
                    )),
                }
            }
        }
        AuditLinkType::Symlink => {
            if primary.central_backed {
                match requested {
                    None | Some(AuditOptimizationAction::UnlinkCentralBacked) => Ok((
                        AuditOptimizationAction::UnlinkCentralBacked,
                        "Unlink Central-backed symlink (Central copy preserved)".to_string(),
                    )),
                    Some(_) => Err((
                        "action_not_applicable",
                        "Central-backed symlink only supports UnlinkCentralBacked",
                    )),
                }
            } else {
                match requested {
                    None | Some(AuditOptimizationAction::ArchiveAndRemove) => Ok((
                        AuditOptimizationAction::ArchiveAndRemove,
                        "Archive external symlink metadata and unlink slot".to_string(),
                    )),
                    Some(_) => Err((
                        "archive_required",
                        "Non-Central symlink requires ArchiveAndRemove",
                    )),
                }
            }
        }
        AuditLinkType::Copy => {
            let central_identical = primary.central_backed
                && primary.central_content_matches == Some(true)
                && !primary.is_platform_leftover;
            if central_identical {
                match requested {
                    None | Some(AuditOptimizationAction::UnlinkCentralBacked) => Ok((
                        AuditOptimizationAction::UnlinkCentralBacked,
                        "Remove copy matching Central SHA-256 (Central preserved)".to_string(),
                    )),
                    Some(AuditOptimizationAction::DeduplicateToSymlink) => Ok((
                        AuditOptimizationAction::DeduplicateToSymlink,
                        "Replace Central-identical copy with symlink to Central".to_string(),
                    )),
                    Some(AuditOptimizationAction::ArchiveAndRemove) => Ok((
                        AuditOptimizationAction::ArchiveAndRemove,
                        "Archive physical copy before removal".to_string(),
                    )),
                    Some(_) => Err((
                        "action_not_applicable",
                        "Requested action does not apply to a physical copy",
                    )),
                }
            } else {
                // Non-Central independent copy, Central-diverged copy, or physical Platform leftover (TKR-01)
                let centralizable = !primary.is_platform_leftover
                    && primary.central_skill_id.is_none()
                    && primary.central_content_matches.is_none()
                    && primary.skill_md_sha256.is_some();
                match requested {
                    None | Some(AuditOptimizationAction::ArchiveAndRemove) => {
                        let reason = if primary.is_platform_leftover {
                            "Archive physical Platform leftover before removal"
                        } else if primary.central_content_matches == Some(false) {
                            "Archive locally modified copy diverging from Central before removal"
                        } else {
                            "Archive non-Central physical skill directory before removal"
                        };
                        Ok((
                            AuditOptimizationAction::ArchiveAndRemove,
                            reason.to_string(),
                        ))
                    }
                    Some(AuditOptimizationAction::DeduplicateToSymlink) if centralizable => Ok((
                        AuditOptimizationAction::DeduplicateToSymlink,
                        "Centralize physical copy and replace with symlink".to_string(),
                    )),
                    Some(AuditOptimizationAction::DeduplicateToSymlink) => Err((
                        "central_content_diverged",
                        "Diverged copy or leftover must be archived instead of deduplicated",
                    )),
                    Some(_) => Err((
                        "archive_required",
                        "Physical copy without matching Central source requires ArchiveAndRemove",
                    )),
                }
            }
        }
        AuditLinkType::Alias => Err(("parent_alias", "Parent alias cannot be mutated")),
        AuditLinkType::UnreadableEntry => {
            Err(("unreadable_entry", "Unreadable entry cannot be mutated"))
        }
    }
}

fn compute_physical_disk_deltas(
    report: &SkillAuditReport,
    plan_items: &[AuditBatchPlanItem],
) -> (u64, u64, i64) {
    // Track all physical-copy mount_keys referencing each physical_key in the report,
    // plus which mounts are already backed by an existing Central copy.
    let mut copy_mounts_by_physical: HashMap<&str, HashSet<&str>> = HashMap::new();
    let mut bytes_by_physical: HashMap<&str, u64> = HashMap::new();
    let mut central_backed_mounts: HashSet<&str> = HashSet::new();
    for skill in &report.skills {
        if skill.central_backed {
            central_backed_mounts.insert(skill.mount_key.as_str());
        }
        if skill.link_type == AuditLinkType::Copy {
            if let Some(pk) = skill.physical_key.as_deref() {
                copy_mounts_by_physical
                    .entry(pk)
                    .or_default()
                    .insert(skill.mount_key.as_str());
                bytes_by_physical.entry(pk).or_insert(skill.disk_bytes);
            }
        }
    }

    let mut freed_copy_mounts: HashSet<&str> = HashSet::new();
    let mut archive_added_bytes = 0u64;
    let mut central_added_by_slug: HashMap<String, u64> = HashMap::new();
    for item in plan_items {
        let is_copy = item.expected_fingerprint.link_type == AuditLinkType::Copy;
        match item.action {
            AuditOptimizationAction::ArchiveAndRemove => {
                if is_copy {
                    freed_copy_mounts.insert(item.mount_key.as_str());
                    archive_added_bytes = archive_added_bytes.saturating_add(item.disk_bytes);
                }
            }
            AuditOptimizationAction::UnlinkCentralBacked => {
                if is_copy {
                    freed_copy_mounts.insert(item.mount_key.as_str());
                }
            }
            AuditOptimizationAction::DeduplicateToSymlink => {
                if is_copy {
                    freed_copy_mounts.insert(item.mount_key.as_str());
                    // Centralizing the first non-Central copy of a skill creates a new
                    // Central directory of size `disk_bytes`; additional copies of that
                    // same skill deduplicating onto that Central copy add 0 bytes.
                    if !central_backed_mounts.contains(item.mount_key.as_str()) {
                        central_added_by_slug
                            .entry(normalize_identity(&item.slug))
                            .or_insert(item.disk_bytes);
                    }
                }
            }
            AuditOptimizationAction::RepairBrokenLinkToCentral
            | AuditOptimizationAction::CleanBrokenLink => {}
        }
    }

    // Count physical bytes once per `physical_key` ONLY when all copy mounts referencing it are freed.
    let mut removed_mount_bytes = 0u64;
    for (pk, all_mounts) in copy_mounts_by_physical {
        if !all_mounts.is_empty() && all_mounts.iter().all(|m| freed_copy_mounts.contains(m)) {
            removed_mount_bytes =
                removed_mount_bytes.saturating_add(bytes_by_physical.get(pk).copied().unwrap_or(0));
        }
    }

    let central_added_bytes: u64 = central_added_by_slug.values().copied().sum();
    let net_delta =
        (archive_added_bytes as i64) + (central_added_bytes as i64) - (removed_mount_bytes as i64);
    (removed_mount_bytes, archive_added_bytes, net_delta)
}

fn compute_agent_catalog_deltas(
    report: &SkillAuditReport,
    plan_items: &[AuditBatchPlanItem],
) -> Vec<AgentCatalogTokenDelta> {
    let action_by_mount: HashMap<&str, &AuditBatchPlanItem> = plan_items
        .iter()
        .map(|item| (item.mount_key.as_str(), item))
        .collect();

    let mut skills_by_agent: HashMap<&str, Vec<&AuditSkillItem>> = HashMap::new();
    for skill in &report.skills {
        skills_by_agent
            .entry(skill.agent_id.as_str())
            .or_default()
            .push(skill);
    }

    let mut deltas = Vec::new();
    for agent in &report.agents {
        let original_items = skills_by_agent
            .get(agent.agent_id.as_str())
            .cloned()
            .unwrap_or_default();
        let before = compute_agent_budget_metrics(&agent.agent_id, &original_items);

        let mut simulated: Vec<AuditSkillItem> = Vec::with_capacity(original_items.len());
        for orig in original_items {
            if let Some(planned) = action_by_mount.get(orig.mount_key.as_str()) {
                match planned.action {
                    AuditOptimizationAction::UnlinkCentralBacked
                    | AuditOptimizationAction::ArchiveAndRemove
                    | AuditOptimizationAction::CleanBrokenLink => {
                        continue;
                    }
                    AuditOptimizationAction::DeduplicateToSymlink => {
                        let mut clone = orig.clone();
                        clone.link_type = AuditLinkType::Symlink;
                        reset_for_collision_recalc(&agent.agent_id, &mut clone);
                        simulated.push(clone);
                    }
                    AuditOptimizationAction::RepairBrokenLinkToCentral => {
                        let mut clone = orig.clone();
                        clone.link_type = AuditLinkType::Symlink;
                        clone.broken_link_kind = None;
                        if let Some(preview) = &orig.repairable_central_preview {
                            clone.name = preview.name.clone();
                            clone.normalized_name = preview.normalized_name.clone();
                            clone.description_text = preview.description_text.clone();
                            clone.visibility = preview.visibility;
                            clone.raw_catalog_tokens = preview.raw_catalog_tokens;
                            clone.effective_catalog_tokens = preview.effective_catalog_tokens;
                            clone.estimated_catalog_bytes = preview.estimated_catalog_bytes;
                            clone.body_tokens = preview.body_tokens;
                            clone.physical_key = Some(preview.physical_key.clone());
                        }
                        reset_for_collision_recalc(&agent.agent_id, &mut clone);
                        simulated.push(clone);
                    }
                }
            } else {
                let mut clone = orig.clone();
                reset_for_collision_recalc(&agent.agent_id, &mut clone);
                simulated.push(clone);
            }
        }

        // Restore exact root scan order before re-running collision policy (FirstWins / LastWins).
        simulated.sort_by(|a, b| {
            let ra = agent
                .roots
                .iter()
                .position(|r| r == &a.root_path)
                .unwrap_or(usize::MAX);
            let rb = agent
                .roots
                .iter()
                .position(|r| r == &b.root_path)
                .unwrap_or(usize::MAX);
            ra.cmp(&rb)
                .then_with(|| a.slug.to_lowercase().cmp(&b.slug.to_lowercase()))
                .then_with(|| a.mount_key.cmp(&b.mount_key))
        });

        apply_agent_collisions(&mut simulated, agent.collision_policy);
        let sim_refs: Vec<&AuditSkillItem> = simulated.iter().collect();
        let after = compute_agent_budget_metrics(&agent.agent_id, &sim_refs);

        if after.catalog_tokens_estimate != before.catalog_tokens_estimate
            || after.estimated_catalog_bytes != before.estimated_catalog_bytes
            || after.host_truncation_risk != before.host_truncation_risk
            || after.budget_tier != before.budget_tier
        {
            deltas.push(AgentCatalogTokenDelta {
                agent_id: agent.agent_id.clone(),
                display_name: agent.display_name.clone(),
                before_catalog_tokens: before.catalog_tokens_estimate,
                after_catalog_tokens: after.catalog_tokens_estimate,
                net_catalog_tokens_delta: after.catalog_tokens_estimate
                    - before.catalog_tokens_estimate,
                before_catalog_bytes: before.estimated_catalog_bytes,
                after_catalog_bytes: after.estimated_catalog_bytes,
                before_truncation_risk: before.host_truncation_risk,
                after_truncation_risk: after.host_truncation_risk,
                before_budget_tier: before.budget_tier,
                after_budget_tier: after.budget_tier,
            });
        }
    }

    deltas.sort_by(|a, b| {
        b.net_catalog_tokens_delta
            .abs()
            .cmp(&a.net_catalog_tokens_delta.abs())
            .then_with(|| a.agent_id.cmp(&b.agent_id))
    });
    deltas
}

fn reset_for_collision_recalc(agent_id: &str, item: &mut AuditSkillItem) {
    item.shadowed_by = None;
    item.shadows.clear();
    if matches!(
        item.link_type,
        AuditLinkType::BrokenLink | AuditLinkType::UnreadableEntry
    ) {
        item.effective_catalog_tokens = 0;
        item.estimated_catalog_bytes = 0;
        return;
    }
    let raw = item.raw_catalog_tokens.unwrap_or(0);
    item.effective_catalog_tokens =
        effective_catalog_tokens_for_visibility(item.visibility, &item.name, raw);
    item.estimated_catalog_bytes = estimate_catalog_entry_bytes(
        agent_id,
        item.visibility,
        &item.name,
        &item.description_text,
        &item.path,
    );
}
