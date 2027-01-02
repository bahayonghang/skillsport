//! Agent <-> Usage `source` mapping, read-only `db::repos` context loading,
//! and stale-skill attribution with `unavailable` / `ambiguous` exemptions
//! (TKR-08).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::db::repos::{
    agents_repo, fs_db_operations_repo, installations_repo, projects_repo, skills_repo, usage_repo,
    usage_unused_repo,
};
use crate::db::{Agent, DbPool};

use super::host_config::{normalize_identity, normalize_path_key};
use super::types::{AuditIssueKind, AuditLinkType, AuditSkillItem, SkillAuditError, UsageCoverage};

const MS_PER_DAY: i64 = 86_400_000;

/// Explicit mapping from SkillPort `agent_id` to `skill_calls.source` display name.
pub fn usage_source_for_agent(agent_id: &str) -> Option<&'static str> {
    match agent_id {
        "claude-code" => Some("Claude Code"),
        "codex" => Some("Codex CLI"),
        "factory-droid" | "droid" => Some("Droid CLI"),
        "opencode" => Some("OpenCode"),
        "grok" => Some("Grok CLI"),
        _ => None,
    }
}

#[derive(Debug, Default)]
pub(crate) struct UsageCallStat {
    pub call_count: i64,
    pub last_used_ms: Option<i64>,
}

#[derive(Debug, Default)]
pub(crate) struct DbAuditContext {
    pub agents: Vec<Agent>,
    pub projects: Vec<(String, PathBuf)>,
    pub central_ids_by_norm: HashMap<String, String>,
    pub pending_recovery_skill_ids: HashSet<String>,
    pub leftover_mount_keys: HashSet<String>,
    pub leftover_agent_slugs: HashSet<(String, String)>,
    pub observation_row_ids: HashMap<(String, String), String>,
    pub available_sources: HashSet<String>,
    pub ambiguous_usage_names: HashSet<String>,
    pub calls_by_source: HashMap<String, HashMap<String, UsageCallStat>>,
}

impl DbAuditContext {
    pub(crate) fn has_pending_recovery(&self, slug: &str, central_id: Option<&str>) -> bool {
        if self
            .pending_recovery_skill_ids
            .contains(&normalize_identity(slug))
        {
            return true;
        }
        central_id.is_some_and(|cid| {
            self.pending_recovery_skill_ids
                .contains(&normalize_identity(cid))
        })
    }

    pub(crate) fn is_known_leftover(&self, agent_id: &str, slug: &str, mount_key: &str) -> bool {
        self.leftover_mount_keys.contains(mount_key)
            || self
                .leftover_agent_slugs
                .contains(&(agent_id.to_string(), normalize_identity(slug)))
    }
}

pub(crate) async fn load_db_audit_context(
    pool: &DbPool,
) -> Result<DbAuditContext, SkillAuditError> {
    let agents = agents_repo::get_all_agents(pool).await?;
    let mut ctx = DbAuditContext {
        agents,
        ..DbAuditContext::default()
    };

    let projects = projects_repo::list_projects(pool).await?;
    ctx.projects = projects
        .into_iter()
        .map(|p| (p.name, PathBuf::from(p.path)))
        .collect();

    let central_skills = skills_repo::get_central_skills(pool).await?;
    let mut central_id_set = HashSet::new();
    for skill in &central_skills {
        central_id_set.insert(skill.id.clone());
        ctx.central_ids_by_norm
            .insert(normalize_identity(&skill.id), skill.id.clone());
        ctx.central_ids_by_norm
            .entry(normalize_identity(&skill.name))
            .or_insert_with(|| skill.id.clone());
    }

    let pending_ops = fs_db_operations_repo::list_pending_fs_db_operations(pool, "local").await?;
    for op in pending_ops {
        ctx.pending_recovery_skill_ids
            .insert(normalize_identity(&op.skill_id));
    }

    // Platform observations -> row_id mapping + leftover detection when linked skill_id is gone from Central
    let observations = usage_unused_repo::list_platform_skill_observations(pool).await?;
    for obs in observations {
        let mount_key = normalize_path_key(&PathBuf::from(&obs.dir_path));
        ctx.observation_row_ids
            .insert((obs.agent_id.clone(), mount_key.clone()), obs.row_id);
        if obs.source_kind == "user" && !obs.is_read_only && !central_id_set.contains(&obs.skill_id)
        {
            let installs = installations_repo::get_skill_installations(pool, &obs.skill_id).await?;
            if !installs.is_empty() {
                ctx.leftover_mount_keys.insert(mount_key);
                ctx.leftover_agent_slugs
                    .insert((obs.agent_id, normalize_identity(&obs.skill_id)));
            }
        }
    }

    // Usage provider readiness + ambiguous metadata
    let providers = usage_repo::list_provider_rows(pool, "local").await?;
    for prov in providers {
        if prov.available || prov.call_count > 0 {
            ctx.available_sources.insert(prov.display_name);
        }
    }

    let metadata_rows = usage_repo::list_usage_metadata(pool, "local").await?;
    for meta in metadata_rows {
        if meta.match_status.eq_ignore_ascii_case("ambiguous") {
            ctx.ambiguous_usage_names
                .insert(normalize_identity(&meta.skill));
        }
    }

    for source in [
        "Claude Code",
        "Codex CLI",
        "Droid CLI",
        "OpenCode",
        "Grok CLI",
    ] {
        let aggs =
            usage_unused_repo::list_normalized_call_aggregates(pool, "local", Some(source)).await?;
        if !aggs.is_empty() {
            ctx.available_sources.insert(source.to_string());
        }
        let mut by_skill = HashMap::new();
        for row in aggs {
            by_skill.insert(
                row.normalized_skill,
                UsageCallStat {
                    call_count: row.call_count,
                    last_used_ms: row.last_used_ms,
                },
            );
        }
        ctx.calls_by_source.insert(source.to_string(), by_skill);
    }

    Ok(ctx)
}

pub(crate) fn apply_usage_and_stale(
    items: &mut [AuditSkillItem],
    db_ctx: &DbAuditContext,
    unused_threshold_days: u32,
    now_ms: i64,
) -> HashMap<String, UsageCoverage> {
    // Detect same-agent multi-root same-name ambiguity (TKR-08)
    let mut name_counts_per_agent: HashMap<(String, String), usize> = HashMap::new();
    for item in items.iter() {
        if item.is_project
            || matches!(
                item.link_type,
                AuditLinkType::BrokenLink | AuditLinkType::UnreadableEntry
            )
        {
            continue;
        }
        *name_counts_per_agent
            .entry((item.agent_id.clone(), item.normalized_name.clone()))
            .or_insert(0) += 1;
        let norm_slug = normalize_identity(&item.slug);
        if norm_slug != item.normalized_name {
            *name_counts_per_agent
                .entry((item.agent_id.clone(), norm_slug))
                .or_insert(0) += 1;
        }
    }

    let threshold_ms = i64::from(unused_threshold_days) * MS_PER_DAY;
    let mut agent_coverage: HashMap<String, UsageCoverage> = HashMap::new();

    for item in items.iter_mut() {
        let Some(source) = (!item.is_project)
            .then(|| usage_source_for_agent(&item.agent_id))
            .flatten()
        else {
            item.usage_coverage = UsageCoverage::Unavailable;
            agent_coverage
                .entry(item.agent_id.clone())
                .or_insert(UsageCoverage::Unavailable);
            continue;
        };

        if !db_ctx.available_sources.contains(source) {
            item.usage_coverage = UsageCoverage::Unavailable;
            agent_coverage
                .entry(item.agent_id.clone())
                .or_insert(UsageCoverage::Unavailable);
            continue;
        }

        agent_coverage.insert(item.agent_id.clone(), UsageCoverage::Available);

        if matches!(
            item.link_type,
            AuditLinkType::BrokenLink | AuditLinkType::UnreadableEntry
        ) {
            item.usage_coverage = UsageCoverage::Available;
            continue;
        }

        let norm_slug = normalize_identity(&item.slug);
        let duplicate_in_agent = name_counts_per_agent
            .get(&(item.agent_id.clone(), item.normalized_name.clone()))
            .copied()
            .unwrap_or(0)
            > 1
            || name_counts_per_agent
                .get(&(item.agent_id.clone(), norm_slug.clone()))
                .copied()
                .unwrap_or(0)
                > 1;
        let metadata_ambiguous = db_ctx.ambiguous_usage_names.contains(&item.normalized_name)
            || db_ctx.ambiguous_usage_names.contains(&norm_slug)
            || item.central_skill_id.as_deref().is_some_and(|cid| {
                db_ctx
                    .ambiguous_usage_names
                    .contains(&normalize_identity(cid))
            });

        if duplicate_in_agent || metadata_ambiguous {
            item.usage_coverage = UsageCoverage::Ambiguous;
            continue;
        }

        item.usage_coverage = UsageCoverage::Available;
        let stat = db_ctx.calls_by_source.get(source).and_then(|map| {
            map.get(&norm_slug)
                .or_else(|| map.get(&item.normalized_name))
                .or_else(|| {
                    item.central_skill_id
                        .as_deref()
                        .and_then(|cid| map.get(&normalize_identity(cid)))
                })
        });

        let (call_count, last_used_ms) = match stat {
            Some(s) => (s.call_count, s.last_used_ms),
            None => (0, None),
        };
        item.call_count = Some(call_count);
        item.last_used_ms = last_used_ms;
        item.unused_days_elapsed =
            last_used_ms.map(|ts| now_ms.saturating_sub(ts).max(0) / MS_PER_DAY);

        let is_stale = match last_used_ms {
            None => true,
            Some(ts) => now_ms.saturating_sub(ts) > threshold_ms,
        };
        if is_stale {
            if !item.issues.contains(&AuditIssueKind::Stale) {
                item.issues.push(AuditIssueKind::Stale);
            }
            let detail = match item.unused_days_elapsed {
                Some(days) => format!(
                    "No recorded calls under {source} for {days} days (threshold {unused_threshold_days}d)"
                ),
                None => format!(
                    "Never called under {source} (threshold {unused_threshold_days}d)"
                ),
            };
            item.issue_details.push(detail);
        }
    }

    agent_coverage
}
