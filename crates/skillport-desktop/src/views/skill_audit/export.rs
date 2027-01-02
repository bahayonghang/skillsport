//! Versioned AuditSnapshot JSON export (compatible with
//! `skills/skillport-audit/scripts/archive_and_diff.py compare`) and
//! human-readable Markdown report formatter (SkillPort 2.11, SA-05).
//!
//! Pure formatting with home-prefix redaction and zero U+2014 em-dashes.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;
use skillport_core::paths::strip_windows_extended_path_prefix;
use skillport_core::services::skill_audit::{
    AuditAgentSummary, AuditFileEntry, AuditGlobalInstruction, AuditIssueKind, AuditLinkType,
    AuditSkillItem, AuditSourceKind, AuditSummary, AuditWarning, BrokenLinkKind, BudgetTier,
    CollisionPolicy, SkillAuditReport, SkillOwnership, SkillVisibility, UsageCoverage,
};

use super::format::{format_bytes, format_count};

pub const DESKTOP_AUDIT_BACKEND: &str = "skillport-desktop";

#[derive(Debug, Clone, Serialize)]
struct WarningSnapshot {
    source: String,
    code: String,
    message: String,
}

#[derive(Debug, Clone, Serialize)]
struct FileEntrySnapshot {
    rel_path: String,
    bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
struct SummarySnapshot {
    scanned_roots: usize,
    active_agents: usize,
    total_skill_instances: usize,
    unique_mounts: usize,
    unique_physical_skills: usize,
    total_physical_disk_bytes: u64,
    max_agent_catalog_tokens_estimate: i64,
    max_agent_id: Option<String>,
    skills_with_issues: usize,
    optimizable_mounts: usize,
    automatic_count: usize,
    name_only_count: usize,
    manual_or_conditional_count: usize,
    disabled_count: usize,
    issue_counts: BTreeMap<AuditIssueKind, usize>,
}

#[derive(Debug, Clone, Serialize)]
struct AgentSnapshot {
    agent_id: String,
    display_name: String,
    roots: Vec<String>,
    collision_policy: CollisionPolicy,
    skill_count: usize,
    automatic_count: usize,
    name_only_count: usize,
    manual_or_conditional_count: usize,
    disabled_count: usize,
    catalog_tokens_estimate: i64,
    estimated_catalog_bytes: u64,
    host_catalog_byte_limit: Option<u64>,
    included_count: Option<usize>,
    host_truncation_risk: bool,
    budget_tier: BudgetTier,
    body_tokens_sum_estimate: i64,
    logical_disk_bytes: u64,
    usage_coverage: UsageCoverage,
}

#[derive(Debug, Clone, Serialize)]
struct SkillSnapshot {
    instance_key: String,
    display_key: String,
    mount_key: String,
    physical_key: Option<String>,
    agent_id: String,
    agent_label: String,
    affected_agents: Vec<String>,
    source_kind: AuditSourceKind,
    is_project: bool,
    project_name: Option<String>,
    slug: String,
    name: String,
    normalized_name: String,
    path: String,
    root_path: String,
    link_type: AuditLinkType,
    broken_link_kind: Option<BrokenLinkKind>,
    symlink_target: Option<String>,
    ownership: SkillOwnership,
    writable: bool,
    write_block_reason: Option<String>,
    central_skill_id: Option<String>,
    central_backed: bool,
    central_content_matches: Option<bool>,
    is_platform_leftover: bool,
    has_pending_recovery: bool,
    repairable_central_uid: Option<String>,
    visibility: SkillVisibility,
    visibility_source: String,
    shadowed_by: Option<String>,
    shadows: Vec<String>,
    disk_bytes: u64,
    file_count: u64,
    disk_truncated: bool,
    top_files: Vec<FileEntrySnapshot>,
    raw_catalog_tokens: Option<i64>,
    effective_catalog_tokens: i64,
    estimated_catalog_bytes: u64,
    description_chars: usize,
    body_tokens: Option<i64>,
    body_lines: u64,
    skill_md_sha256: Option<String>,
    usage_coverage: UsageCoverage,
    call_count: Option<i64>,
    last_used_ms: Option<i64>,
    unused_days_elapsed: Option<i64>,
    issues: Vec<AuditIssueKind>,
    issue_details: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
struct GlobalInstructionSnapshot {
    agent_id: String,
    label: String,
    path: String,
    bytes: u64,
    lines: u64,
    static_tokens_estimate: i64,
    heavy_instruction: bool,
}

#[derive(Debug, Clone, Serialize)]
struct AuditSnapshotExport {
    schema_version: u32,
    backend: String,
    generated_at_utc: String,
    generated_at_ms: i64,
    unused_threshold_days: u32,
    include_projects: bool,
    token_methodology: String,
    warnings: Vec<WarningSnapshot>,
    summary: SummarySnapshot,
    agents: Vec<AgentSnapshot>,
    skills: Vec<SkillSnapshot>,
    global_instructions: Vec<GlobalInstructionSnapshot>,
}

/// Format a versioned `schema_version: 2` JSON snapshot matching
/// `skillport-cli audit --output` and `archive_and_diff.py compare`.
pub fn format_snapshot_json(
    report: &SkillAuditReport,
    home_dir: Option<&Path>,
) -> Result<String, serde_json::Error> {
    let prefixes = home_dir.map(collect_home_prefixes).unwrap_or_default();
    let export = AuditSnapshotExport {
        schema_version: report.schema_version,
        backend: DESKTOP_AUDIT_BACKEND.to_string(),
        generated_at_utc: format_utc_rfc3339(report.generated_at_ms),
        generated_at_ms: report.generated_at_ms,
        unused_threshold_days: report.unused_threshold_days,
        include_projects: report.include_projects,
        token_methodology: report.token_methodology.clone(),
        warnings: report
            .warnings
            .iter()
            .map(|w| convert_warning(w, &prefixes))
            .collect(),
        summary: convert_summary(&report.summary),
        agents: report
            .agents
            .iter()
            .map(|a| convert_agent(a, &prefixes))
            .collect(),
        skills: report
            .skills
            .iter()
            .map(|s| convert_skill(s, &prefixes))
            .collect(),
        global_instructions: report
            .global_instructions
            .iter()
            .map(|g| convert_instruction(g, &prefixes))
            .collect(),
    };
    let mut text = serde_json::to_string_pretty(&export)?;
    text.push('\n');
    Ok(text)
}

/// Format a clean Markdown audit report with home-prefix redaction and zero U+2014.
pub fn format_report_markdown(report: &SkillAuditReport, home_dir: Option<&Path>) -> String {
    let prefixes = home_dir.map(collect_home_prefixes).unwrap_or_default();
    let utc = format_utc_rfc3339(report.generated_at_ms);
    let s = &report.summary;

    let mut out = vec![
        "# Skill Audit Report".to_string(),
        String::new(),
        format!("- Generated (UTC): `{utc}`"),
        format!("- Schema version: `{}`", report.schema_version),
        format!("- Unused threshold: {} days", report.unused_threshold_days),
        format!(
            "- Token methodology: `{}` (static estimate, not live billed tokens)",
            report.token_methodology
        ),
        String::new(),
        "## Summary".to_string(),
        String::new(),
        format!(
            "- Physical disk (deduplicated): {} ({} unique physical dirs)",
            format_bytes(s.total_physical_disk_bytes),
            format_count(s.unique_physical_skills as i64)
        ),
        format!(
            "- Skill instances / unique mounts: {} / {}",
            format_count(s.total_skill_instances as i64),
            format_count(s.unique_mounts as i64)
        ),
        format!(
            "- Highest single-agent always-on catalog (est.): ~{} tokens ({})",
            format_count(s.max_agent_catalog_tokens_estimate),
            s.max_agent_id.as_deref().unwrap_or("none")
        ),
        format!(
            "- Visibility distribution: Auto {}, NameOnly {}, Manual/Conditional {}, Disabled {}",
            s.automatic_count, s.name_only_count, s.manual_or_conditional_count, s.disabled_count
        ),
        format!(
            "- Flagged skills / optimizable mounts: {} / {}",
            format_count(s.skills_with_issues as i64),
            format_count(s.optimizable_mounts as i64)
        ),
        String::new(),
        "## Per-Agent Always-On Catalog (Static Estimate)".to_string(),
        String::new(),
        "| Agent | Skills | Auto / Name / Manual / Disabled | Catalog Tokens (est.) | Est. Bytes | 8 KB Risk |"
            .to_string(),
        "| --- | ---: | --- | ---: | ---: | --- |".to_string(),
    ];

    for agent in &report.agents {
        let risk = if agent.host_truncation_risk {
            "YES (> 8 KB)"
        } else {
            "OK"
        };
        out.push(format!(
            "| {} (`{}`) | {} | {} / {} / {} / {} | ~{} | {} | {} |",
            agent.display_name,
            agent.agent_id,
            agent.skill_count,
            agent.automatic_count,
            agent.name_only_count,
            agent.manual_or_conditional_count,
            agent.disabled_count,
            format_count(agent.catalog_tokens_estimate),
            format_bytes(agent.estimated_catalog_bytes),
            risk
        ));
    }

    let flagged: Vec<&AuditSkillItem> = report
        .skills
        .iter()
        .filter(|sk| !sk.issues.is_empty())
        .collect();
    out.push(String::new());
    out.push(format!("## Flagged Skills ({})", flagged.len()));
    out.push(String::new());
    if flagged.is_empty() {
        out.push("No diagnostic issues triggered.".to_string());
    } else {
        out.push(
            "| Skill | Agent | Visibility | Catalog (est.) | Body (est.) | Disk | Issues | Path |"
                .to_string(),
        );
        out.push("| --- | --- | --- | ---: | ---: | ---: | --- | --- |".to_string());
        for sk in flagged {
            let body = sk
                .body_tokens
                .map(|n| format!("~{} ({}L)", format_count(n), sk.body_lines))
                .unwrap_or_else(|| "N/A".to_string());
            let issues = sk
                .issues
                .iter()
                .map(|k| format!("{k:?}"))
                .collect::<Vec<_>>()
                .join(", ");
            let path = redact_with_prefixes(&sk.path, &prefixes);
            out.push(format!(
                "| {} | `{}` | {:?} | ~{} | {} | {} | {} | `{}` |",
                sk.name,
                sk.agent_id,
                sk.visibility,
                format_count(sk.effective_catalog_tokens),
                body,
                format_bytes(sk.disk_bytes),
                issues,
                path
            ));
        }
    }

    if !report.global_instructions.is_empty() {
        out.push(String::new());
        out.push("## Global Instructions (Read-Only)".to_string());
        out.push(String::new());
        for inst in &report.global_instructions {
            let path = redact_with_prefixes(&inst.path, &prefixes);
            out.push(format!(
                "- **{}** (`{}`): {}, {} lines, ~{} tok (est.)",
                inst.label,
                path,
                format_bytes(inst.bytes),
                format_count(inst.lines as i64),
                format_count(inst.static_tokens_estimate)
            ));
        }
    }

    if !report.warnings.is_empty() {
        out.push(String::new());
        out.push("## Non-Fatal Scan Notices".to_string());
        out.push(String::new());
        for w in &report.warnings {
            let src = redact_with_prefixes(&w.source, &prefixes);
            out.push(format!("- `[{}]` ({}): {}", src, w.code, w.message));
        }
    }

    out.push(String::new());
    out.join("\n")
}

/// Replace `home_dir` prefix in `raw` with `~` (normalizing slashes).
pub fn redact_home_path(raw: &str, home_dir: Option<&Path>) -> String {
    let prefixes = home_dir.map(collect_home_prefixes).unwrap_or_default();
    redact_with_prefixes(raw, &prefixes)
}

fn normalize_slash_path(raw: &str) -> String {
    let stripped = strip_windows_extended_path_prefix(raw);
    if stripped.len() > 1 && !stripped.ends_with(":/") {
        stripped.trim_end_matches('/').to_string()
    } else {
        stripped
    }
}

fn collect_home_prefixes(home_dir: &Path) -> Vec<String> {
    let mut prefixes = Vec::new();
    let raw = normalize_slash_path(&home_dir.to_string_lossy());
    if !raw.is_empty() {
        prefixes.push(raw);
    }
    if let Ok(canon) = std::fs::canonicalize(home_dir) {
        let canon_str = normalize_slash_path(&canon.to_string_lossy());
        if !canon_str.is_empty() && !prefixes.iter().any(|p| p == &canon_str) {
            prefixes.push(canon_str);
        }
    }
    prefixes.sort_by_key(|p| std::cmp::Reverse(p.len()));
    prefixes
}

fn redact_with_prefixes(raw: &str, prefixes: &[String]) -> String {
    if prefixes.is_empty() {
        return raw.to_string();
    }
    let norm = normalize_slash_path(raw);
    #[cfg(windows)]
    let norm_cmp = norm.to_lowercase();
    #[cfg(not(windows))]
    let norm_cmp = norm.clone();

    for prefix in prefixes {
        #[cfg(windows)]
        let prefix_cmp = prefix.to_lowercase();
        #[cfg(not(windows))]
        let prefix_cmp = prefix.as_str();

        if norm_cmp == prefix_cmp {
            return "~".to_string();
        }
        let with_sep = format!("{prefix_cmp}/");
        if norm_cmp.starts_with(&with_sep) {
            let rest = &norm[prefix.len() + 1..];
            return format!("~/{rest}");
        }
    }
    raw.to_string()
}

fn convert_warning(w: &AuditWarning, prefixes: &[String]) -> WarningSnapshot {
    WarningSnapshot {
        source: redact_with_prefixes(&w.source, prefixes),
        code: w.code.clone(),
        message: w.message.clone(),
    }
}

fn convert_summary(s: &AuditSummary) -> SummarySnapshot {
    SummarySnapshot {
        scanned_roots: s.scanned_roots,
        active_agents: s.active_agents,
        total_skill_instances: s.total_skill_instances,
        unique_mounts: s.unique_mounts,
        unique_physical_skills: s.unique_physical_skills,
        total_physical_disk_bytes: s.total_physical_disk_bytes,
        max_agent_catalog_tokens_estimate: s.max_agent_catalog_tokens_estimate,
        max_agent_id: s.max_agent_id.clone(),
        skills_with_issues: s.skills_with_issues,
        optimizable_mounts: s.optimizable_mounts,
        automatic_count: s.automatic_count,
        name_only_count: s.name_only_count,
        manual_or_conditional_count: s.manual_or_conditional_count,
        disabled_count: s.disabled_count,
        issue_counts: s.issue_counts.clone(),
    }
}

fn convert_agent(a: &AuditAgentSummary, prefixes: &[String]) -> AgentSnapshot {
    AgentSnapshot {
        agent_id: a.agent_id.clone(),
        display_name: a.display_name.clone(),
        roots: a
            .roots
            .iter()
            .map(|r| redact_with_prefixes(r, prefixes))
            .collect(),
        collision_policy: a.collision_policy,
        skill_count: a.skill_count,
        automatic_count: a.automatic_count,
        name_only_count: a.name_only_count,
        manual_or_conditional_count: a.manual_or_conditional_count,
        disabled_count: a.disabled_count,
        catalog_tokens_estimate: a.catalog_tokens_estimate,
        estimated_catalog_bytes: a.estimated_catalog_bytes,
        host_catalog_byte_limit: a.host_catalog_byte_limit,
        included_count: a.included_count,
        host_truncation_risk: a.host_truncation_risk,
        budget_tier: a.budget_tier,
        body_tokens_sum_estimate: a.body_tokens_sum_estimate,
        logical_disk_bytes: a.logical_disk_bytes,
        usage_coverage: a.usage_coverage,
    }
}

fn convert_skill(s: &AuditSkillItem, prefixes: &[String]) -> SkillSnapshot {
    let mount_key = redact_with_prefixes(&s.mount_key, prefixes);
    let display_key = if prefixes.is_empty() {
        s.display_key.clone()
    } else {
        format!("{}::{mount_key}", s.agent_id)
    };
    let instance_key = display_key.clone();

    SkillSnapshot {
        instance_key,
        display_key,
        mount_key,
        physical_key: s
            .physical_key
            .as_deref()
            .map(|p| redact_with_prefixes(p, prefixes)),
        agent_id: s.agent_id.clone(),
        agent_label: s.agent_label.clone(),
        affected_agents: s.affected_agents.clone(),
        source_kind: s.source_kind,
        is_project: s.is_project,
        project_name: s.project_name.clone(),
        slug: s.slug.clone(),
        name: s.name.clone(),
        normalized_name: s.normalized_name.clone(),
        path: redact_with_prefixes(&s.path, prefixes),
        root_path: redact_with_prefixes(&s.root_path, prefixes),
        link_type: s.link_type,
        broken_link_kind: s.broken_link_kind,
        symlink_target: s
            .symlink_target
            .as_deref()
            .map(|p| redact_with_prefixes(p, prefixes)),
        ownership: s.ownership,
        writable: s.writable,
        write_block_reason: s.write_block_reason.clone(),
        central_skill_id: s.central_skill_id.clone(),
        central_backed: s.central_backed,
        central_content_matches: s.central_content_matches,
        is_platform_leftover: s.is_platform_leftover,
        has_pending_recovery: s.has_pending_recovery,
        repairable_central_uid: s.repairable_central_uid.clone(),
        visibility: s.visibility,
        visibility_source: s.visibility_source.clone(),
        shadowed_by: s
            .shadowed_by
            .as_deref()
            .map(|p| redact_with_prefixes(p, prefixes)),
        shadows: s
            .shadows
            .iter()
            .map(|p| redact_with_prefixes(p, prefixes))
            .collect(),
        disk_bytes: s.disk_bytes,
        file_count: s.file_count,
        disk_truncated: s.disk_truncated,
        top_files: s
            .top_files
            .iter()
            .map(|f: &AuditFileEntry| FileEntrySnapshot {
                rel_path: f.rel_path.clone(),
                bytes: f.bytes,
            })
            .collect(),
        raw_catalog_tokens: s.raw_catalog_tokens,
        effective_catalog_tokens: s.effective_catalog_tokens,
        estimated_catalog_bytes: s.estimated_catalog_bytes,
        description_chars: s.description_chars,
        body_tokens: s.body_tokens,
        body_lines: s.body_lines,
        skill_md_sha256: s.skill_md_sha256.clone(),
        usage_coverage: s.usage_coverage,
        call_count: s.call_count,
        last_used_ms: s.last_used_ms,
        unused_days_elapsed: s.unused_days_elapsed,
        issues: s.issues.clone(),
        issue_details: s.issue_details.clone(),
    }
}

fn convert_instruction(
    g: &AuditGlobalInstruction,
    prefixes: &[String],
) -> GlobalInstructionSnapshot {
    GlobalInstructionSnapshot {
        agent_id: g.agent_id.clone(),
        label: g.label.clone(),
        path: redact_with_prefixes(&g.path, prefixes),
        bytes: g.bytes,
        lines: g.lines,
        static_tokens_estimate: g.static_tokens_estimate,
        heavy_instruction: g.heavy_instruction,
    }
}

/// Format epoch milliseconds as RFC 3339 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn format_utc_rfc3339(epoch_ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(epoch_ms)
        .map(|dt| dt.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(|| "1970-01-01T00:00:00Z".to_string())
}
