//! Local multi-agent Skill Audit engine: three-key separation, five-state
//! visibility precedence, deterministic three-tier static budget & 8 KB
//! truncation cliff, and strict Agent <-> Usage source attribution.

pub mod archive;
pub mod disk;
pub mod fs_scan;
pub mod host_config;
pub mod optimize;
mod optimize_actions;
mod optimize_db;
pub mod optimize_types;
pub mod parser;
pub mod roots;
pub mod simulate;
pub mod skill_doc;
pub mod snapshot;
pub mod types;
pub mod usage_map;

#[cfg(test)]
mod archive_tests;
#[cfg(test)]
mod optimize_edge_tests;
#[cfg(test)]
mod optimize_tests;
#[cfg(test)]
mod tests;

pub use archive::{list_archives, restore_archive, trash_archive};
pub use disk::compute_directory_content_sha256;
pub use optimize::execute_batch_plan;
pub use optimize_types::*;
pub use simulate::{simulate_batch_plan, simulate_batch_plan_for_mounts};
pub use snapshot::{
    build_audit_snapshot, format_utc_rfc3339, redact_home_in_text, redact_home_path,
    AuditAgentSnapshot, AuditFileEntrySnapshot, AuditGlobalInstructionSnapshot, AuditSkillSnapshot,
    AuditSnapshot, AuditSummarySnapshot, AuditWarningSnapshot,
};
pub use types::*;
pub use usage_map::usage_source_for_agent;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::Utc;

use crate::db::DbPool;

use self::fs_scan::scan_filesystem_snapshot;
use self::host_config::normalize_identity;
use self::parser::compute_agent_budget_metrics;
use self::usage_map::{apply_usage_and_stale, load_db_audit_context, DbAuditContext};

/// Run a deterministic, strictly read-only Local Skill Audit.
///
/// - When `pool` is `Some`, reads agent/project/Central/pending-recovery/usage
///   facts strictly via `crate::db::repos::*_repo`.
/// - When `pool` is `None` (e.g., zero-side-effect CLI mode without a database),
///   performs filesystem-only auditing with `UsageCoverage::Unavailable`.
pub async fn run_local_skill_audit(
    pool: Option<&DbPool>,
    env: AuditEnvironmentConfig,
    options: AuditOptions,
) -> Result<SkillAuditReport, SkillAuditError> {
    if !matches!(options.unused_threshold_days, 30 | 60 | 90) {
        return Err(SkillAuditError::InvalidUnusedDays(
            options.unused_threshold_days,
        ));
    }

    let db_ctx = match pool {
        Some(p) => load_db_audit_context(p).await?,
        None => DbAuditContext::default(),
    };

    let now_ms = options
        .now_ms
        .unwrap_or_else(|| Utc::now().timestamp_millis());
    let env_for_scan = env.clone();
    let opts_for_scan = options.clone();

    let (raw, db_ctx) = crate::fs_util::run_blocking_fs_with(
        "skill audit scan",
        move || {
            let output = scan_filesystem_snapshot(&env_for_scan, &opts_for_scan, &db_ctx);
            Ok((output, db_ctx))
        },
        |_, msg| SkillAuditError::TaskJoin(msg),
    )
    .await?;

    let mut all_skills: Vec<AuditSkillItem> = Vec::new();
    let spec_by_id: HashMap<String, &roots::AgentScanSpec> =
        raw.specs.iter().map(|s| (s.agent_id.clone(), s)).collect();

    // 1. Apply per-agent same-name collision policy (TKR-09)
    for (agent_id, mut agent_items) in raw.items_by_agent {
        let policy = spec_by_id
            .get(&agent_id)
            .map(|s| s.collision_policy)
            .unwrap_or(CollisionPolicy::FirstWins);
        apply_agent_collisions(&mut agent_items, policy);
        all_skills.extend(agent_items);
    }

    // 2. Populate `affected_agents` across shared mounts (TKR-03)
    populate_affected_agents(&mut all_skills);

    // 3. Detect cross-agent duplicate physical copies (excluding aliases & shared symlinks)
    detect_cross_agent_duplicates(&mut all_skills);

    // 4. Attribute Usage history and `stale` issue (TKR-08)
    let agent_usage_coverage = apply_usage_and_stale(
        &mut all_skills,
        &db_ctx,
        options.unused_threshold_days,
        now_ms,
    );

    // 5. Build per-agent summaries with 4-group visibility counts & 8 KB budget (TKR-06, TKR-10)
    let mut items_by_agent_idx: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (idx, item) in all_skills.iter().enumerate() {
        items_by_agent_idx
            .entry(item.agent_id.clone())
            .or_default()
            .push(idx);
    }

    let mut agents: Vec<AuditAgentSummary> = Vec::new();
    for (agent_id, roots) in raw.active_roots_by_agent {
        let spec = spec_by_id.get(&agent_id);
        let display_name = spec
            .map(|s| s.display_name.clone())
            .unwrap_or_else(|| agent_id.clone());
        let collision_policy = spec
            .map(|s| s.collision_policy)
            .unwrap_or(CollisionPolicy::FirstWins);
        let item_refs: Vec<&AuditSkillItem> = items_by_agent_idx
            .get(&agent_id)
            .map(|indices| indices.iter().map(|&i| &all_skills[i]).collect())
            .unwrap_or_default();
        let metrics = compute_agent_budget_metrics(&agent_id, &item_refs);
        let usage_coverage = agent_usage_coverage
            .get(&agent_id)
            .copied()
            .unwrap_or(UsageCoverage::Unavailable);

        agents.push(AuditAgentSummary {
            agent_id,
            display_name,
            roots,
            collision_policy,
            skill_count: item_refs.len(),
            automatic_count: metrics.automatic_count,
            name_only_count: metrics.name_only_count,
            manual_or_conditional_count: metrics.manual_or_conditional_count,
            disabled_count: metrics.disabled_count,
            catalog_tokens_estimate: metrics.catalog_tokens_estimate,
            estimated_catalog_bytes: metrics.estimated_catalog_bytes,
            host_catalog_byte_limit: metrics.host_catalog_byte_limit,
            included_count: metrics.included_count,
            host_truncation_risk: metrics.host_truncation_risk,
            budget_tier: metrics.budget_tier,
            body_tokens_sum_estimate: metrics.body_tokens_sum_estimate,
            logical_disk_bytes: metrics.logical_disk_bytes,
            usage_coverage,
        });
    }

    agents.sort_by(|a, b| {
        b.catalog_tokens_estimate
            .cmp(&a.catalog_tokens_estimate)
            .then_with(|| a.agent_id.cmp(&b.agent_id))
    });

    all_skills.sort_by(|a, b| {
        b.effective_catalog_tokens
            .cmp(&a.effective_catalog_tokens)
            .then_with(|| b.disk_bytes.cmp(&a.disk_bytes))
            .then_with(|| a.agent_id.cmp(&b.agent_id))
            .then_with(|| a.slug.cmp(&b.slug))
    });

    let summary = build_audit_summary(raw.scanned_roots, &agents, &all_skills);

    Ok(SkillAuditReport {
        schema_version: AUDIT_SCHEMA_VERSION,
        generated_at_ms: now_ms,
        unused_threshold_days: options.unused_threshold_days,
        include_projects: options.include_projects,
        token_methodology: TOKEN_METHODOLOGY.to_string(),
        summary,
        agents,
        skills: all_skills,
        global_instructions: raw.global_instructions,
        warnings: raw.warnings,
    })
}

pub(crate) fn apply_agent_collisions(items: &mut [AuditSkillItem], policy: CollisionPolicy) {
    if policy == CollisionPolicy::KeepAll {
        return;
    }
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (idx, item) in items.iter().enumerate() {
        if matches!(
            item.link_type,
            AuditLinkType::BrokenLink | AuditLinkType::UnreadableEntry
        ) {
            continue;
        }
        groups
            .entry(normalize_identity(&item.slug))
            .or_default()
            .push(idx);
    }

    for indices in groups.into_values() {
        if indices.len() <= 1 {
            continue;
        }
        let winner_idx = match policy {
            CollisionPolicy::FirstWins => indices[0],
            CollisionPolicy::LastWins => *indices.last().unwrap(),
            CollisionPolicy::KeepAll => continue,
        };
        let winner_path = items[winner_idx].path.clone();
        let winner_agent = items[winner_idx].agent_id.clone();
        let mut shadowed_paths = Vec::new();

        for &idx in &indices {
            if idx == winner_idx {
                continue;
            }
            let peer = &mut items[idx];
            shadowed_paths.push(peer.path.clone());
            peer.shadowed_by = Some(winner_path.clone());
            peer.effective_catalog_tokens = 0;
            peer.estimated_catalog_bytes = 0;
            peer.issues.retain(|i| *i != AuditIssueKind::HeavyCatalog);
            if !peer.issues.contains(&AuditIssueKind::DuplicateOrShadow) {
                peer.issues.push(AuditIssueKind::DuplicateOrShadow);
            }
            peer.issue_details
                .push(format!("Shadowed by `{winner_path}` ({policy:?})"));
        }

        let winner = &mut items[winner_idx];
        winner.shadows.extend(shadowed_paths);
        if !winner.issues.contains(&AuditIssueKind::DuplicateOrShadow) {
            winner.issues.push(AuditIssueKind::DuplicateOrShadow);
        }
        winner.issue_details.push(format!(
            "Shadows lower-priority `{}` under `{winner_agent}`",
            winner.slug
        ));
    }
}

fn populate_affected_agents(items: &mut [AuditSkillItem]) {
    let mut by_mount: HashMap<String, BTreeSet<String>> = HashMap::new();
    for item in items.iter() {
        by_mount
            .entry(item.mount_key.clone())
            .or_default()
            .insert(item.agent_id.clone());
    }
    for item in items.iter_mut() {
        if let Some(set) = by_mount.get(&item.mount_key) {
            item.affected_agents = set.iter().cloned().collect();
        }
    }
}

fn detect_cross_agent_duplicates(items: &mut [AuditSkillItem]) {
    let mut by_norm: HashMap<String, Vec<usize>> = HashMap::new();
    for (idx, item) in items.iter().enumerate() {
        if item.is_project
            || matches!(
                item.link_type,
                AuditLinkType::BrokenLink | AuditLinkType::UnreadableEntry | AuditLinkType::Alias
            )
        {
            continue;
        }
        by_norm
            .entry(item.normalized_name.clone())
            .or_default()
            .push(idx);
    }

    for indices in by_norm.into_values() {
        let phys_keys: HashSet<&str> = indices
            .iter()
            .filter_map(|&i| items[i].physical_key.as_deref())
            .collect();
        if phys_keys.len() > 1 {
            let count = phys_keys.len();
            for idx in indices {
                let item = &mut items[idx];
                if !item.issues.contains(&AuditIssueKind::DuplicateOrShadow) {
                    item.issues.push(AuditIssueKind::DuplicateOrShadow);
                }
                let msg = format!(
                    "Duplicate physical copies across {count} locations for `{}`",
                    item.name
                );
                if !item.issue_details.contains(&msg) {
                    item.issue_details.push(msg);
                }
            }
        }
    }
}

fn build_audit_summary(
    scanned_roots: usize,
    agents: &[AuditAgentSummary],
    skills: &[AuditSkillItem],
) -> AuditSummary {
    let mut unique_mounts: HashSet<&str> = HashSet::new();
    let mut unique_physical_bytes: HashMap<&str, u64> = HashMap::new();
    let mut optimizable_mounts: HashSet<&str> = HashSet::new();
    let mut issue_counts: BTreeMap<AuditIssueKind, usize> = BTreeMap::new();
    let mut skills_with_issues = 0usize;

    for item in skills {
        unique_mounts.insert(item.mount_key.as_str());
        if let Some(pk) = item.physical_key.as_deref() {
            unique_physical_bytes.entry(pk).or_insert(item.disk_bytes);
        }
        if !item.issues.is_empty() {
            skills_with_issues += 1;
            if item.writable {
                optimizable_mounts.insert(item.mount_key.as_str());
            }
            for &issue in &item.issues {
                *issue_counts.entry(issue).or_insert(0) += 1;
            }
        }
    }

    let total_physical_disk_bytes = unique_physical_bytes.values().copied().sum();
    let (max_agent_id, max_agent_catalog_tokens_estimate) = agents
        .iter()
        .max_by_key(|a| a.catalog_tokens_estimate)
        .map(|a| (Some(a.agent_id.clone()), a.catalog_tokens_estimate))
        .unwrap_or((None, 0));

    let automatic_count = agents.iter().map(|a| a.automatic_count).sum();
    let name_only_count = agents.iter().map(|a| a.name_only_count).sum();
    let manual_or_conditional_count = agents.iter().map(|a| a.manual_or_conditional_count).sum();
    let disabled_count = agents.iter().map(|a| a.disabled_count).sum();

    AuditSummary {
        scanned_roots,
        active_agents: agents.len(),
        total_skill_instances: skills.len(),
        unique_mounts: unique_mounts.len(),
        unique_physical_skills: unique_physical_bytes.len(),
        total_physical_disk_bytes,
        max_agent_catalog_tokens_estimate,
        max_agent_id,
        skills_with_issues,
        optimizable_mounts: optimizable_mounts.len(),
        automatic_count,
        name_only_count,
        manual_or_conditional_count,
        disabled_count,
        issue_counts,
    }
}
