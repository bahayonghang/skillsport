//! Zero-side-effect read-only `skillport-cli audit` subcommand and versioned
//! `AuditSnapshot` serialization compatible with `archive_and_diff.py compare`
//! (TKR-04, TKR-13, TKR-14).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use clap::{Args, ValueEnum};
use serde::Serialize;

use skillport_core::cli_api::CliApiError;
use skillport_core::db;
use skillport_core::paths;
use skillport_core::services::skill_audit::{
    run_local_skill_audit, AuditAgentSummary, AuditEnvironmentConfig, AuditFileEntry,
    AuditGlobalInstruction, AuditIssueKind, AuditLinkType, AuditOptions, AuditSkillItem,
    AuditSourceKind, AuditSummary, AuditWarning, BrokenLinkKind, BudgetTier, CollisionPolicy,
    SkillAuditError, SkillAuditReport, SkillOwnership, SkillVisibility, UsageCoverage,
    DEFAULT_UNUSED_THRESHOLD_DAYS,
};

const DATA_DIR_ENV: &str = "SKILLPORT_DATA_DIR";
const APP_DATABASE_FILE_NAME: &str = "db.sqlite";
pub const AUDIT_BACKEND: &str = "skillport-cli";

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AuditSourceFilter {
    All,
    User,
    Plugin,
}

impl AuditSourceFilter {
    fn into_core(self) -> Option<AuditSourceKind> {
        match self {
            Self::All => None,
            Self::User => Some(AuditSourceKind::User),
            Self::Plugin => Some(AuditSourceKind::Plugin),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AuditIssueFilter {
    #[value(name = "stale")]
    Stale,
    #[value(name = "heavy-catalog")]
    HeavyCatalog,
    #[value(name = "heavy-body")]
    HeavyBody,
    #[value(name = "heavy-disk")]
    HeavyDisk,
    #[value(name = "duplicate")]
    Duplicate,
    #[value(name = "broken")]
    Broken,
}

impl AuditIssueFilter {
    fn into_core(self) -> AuditIssueKind {
        match self {
            Self::Stale => AuditIssueKind::Stale,
            Self::HeavyCatalog => AuditIssueKind::HeavyCatalog,
            Self::HeavyBody => AuditIssueKind::HeavyBody,
            Self::HeavyDisk => AuditIssueKind::HeavyDisk,
            Self::Duplicate => AuditIssueKind::DuplicateOrShadow,
            Self::Broken => AuditIssueKind::BrokenOrLeftover,
        }
    }
}

fn parse_unused_days(raw: &str) -> Result<u32, String> {
    let parsed = raw
        .trim()
        .parse::<u32>()
        .map_err(|_| format!("invalid unused-days value '{raw}' (expected 30, 60, or 90)"))?;
    match parsed {
        30 | 60 | 90 => Ok(parsed),
        other => Err(format!(
            "invalid unused-days value '{other}' (expected 30, 60, or 90)"
        )),
    }
}

#[derive(Debug, Args)]
pub struct AuditArgs {
    /// Filter scanned agents by agent ID (repeatable).
    #[arg(long = "agent")]
    pub agents: Vec<String>,
    /// Filter scanned skill roots by source kind.
    #[arg(long, value_enum, default_value_t = AuditSourceFilter::All)]
    pub source: AuditSourceFilter,
    /// Filter reported skills to deterministic issue kinds (repeatable).
    #[arg(long = "issue", value_enum)]
    pub issues: Vec<AuditIssueFilter>,
    /// Inactivity threshold in days for stale skill detection (30, 60, or 90).
    #[arg(
        long = "unused-days",
        default_value_t = DEFAULT_UNUSED_THRESHOLD_DAYS,
        value_parser = parse_unused_days
    )]
    pub unused_days: u32,
    /// Include registered project-scoped skill directories (read-only).
    #[arg(long = "include-projects")]
    pub include_projects: bool,
    /// Optional path to write versioned AuditSnapshot JSON.
    #[arg(long, value_name = "PATH")]
    pub output: Option<PathBuf>,
    /// Keep absolute home directory paths instead of redacting the home prefix to `~`.
    #[arg(long = "no-redact-home")]
    pub no_redact_home: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditWarningSnapshot {
    pub source: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditFileEntrySnapshot {
    pub rel_path: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditSummarySnapshot {
    pub scanned_roots: usize,
    pub active_agents: usize,
    pub total_skill_instances: usize,
    pub unique_mounts: usize,
    pub unique_physical_skills: usize,
    pub total_physical_disk_bytes: u64,
    pub max_agent_catalog_tokens_estimate: i64,
    pub max_agent_id: Option<String>,
    pub skills_with_issues: usize,
    pub optimizable_mounts: usize,
    pub automatic_count: usize,
    pub name_only_count: usize,
    pub manual_or_conditional_count: usize,
    pub disabled_count: usize,
    pub issue_counts: BTreeMap<AuditIssueKind, usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditAgentSnapshot {
    pub agent_id: String,
    pub display_name: String,
    pub roots: Vec<String>,
    pub collision_policy: CollisionPolicy,
    pub skill_count: usize,
    pub automatic_count: usize,
    pub name_only_count: usize,
    pub manual_or_conditional_count: usize,
    pub disabled_count: usize,
    pub catalog_tokens_estimate: i64,
    pub estimated_catalog_bytes: u64,
    pub host_catalog_byte_limit: Option<u64>,
    pub included_count: Option<usize>,
    pub host_truncation_risk: bool,
    pub budget_tier: BudgetTier,
    pub body_tokens_sum_estimate: i64,
    pub logical_disk_bytes: u64,
    pub usage_coverage: UsageCoverage,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditSkillSnapshot {
    pub instance_key: String,
    pub display_key: String,
    pub mount_key: String,
    pub physical_key: Option<String>,
    pub agent_id: String,
    pub agent_label: String,
    pub affected_agents: Vec<String>,
    pub source_kind: AuditSourceKind,
    pub is_project: bool,
    pub project_name: Option<String>,
    pub slug: String,
    pub name: String,
    pub normalized_name: String,
    pub path: String,
    pub root_path: String,
    pub link_type: AuditLinkType,
    pub broken_link_kind: Option<BrokenLinkKind>,
    pub symlink_target: Option<String>,
    pub ownership: SkillOwnership,
    pub writable: bool,
    pub write_block_reason: Option<String>,
    pub central_skill_id: Option<String>,
    pub central_backed: bool,
    pub central_content_matches: Option<bool>,
    pub is_platform_leftover: bool,
    pub has_pending_recovery: bool,
    pub repairable_central_uid: Option<String>,
    pub visibility: SkillVisibility,
    pub visibility_source: String,
    pub shadowed_by: Option<String>,
    pub shadows: Vec<String>,
    pub disk_bytes: u64,
    pub file_count: u64,
    pub disk_truncated: bool,
    pub top_files: Vec<AuditFileEntrySnapshot>,
    pub raw_catalog_tokens: Option<i64>,
    pub effective_catalog_tokens: i64,
    pub estimated_catalog_bytes: u64,
    pub description_chars: usize,
    pub body_tokens: Option<i64>,
    pub body_lines: u64,
    pub skill_md_sha256: Option<String>,
    pub usage_coverage: UsageCoverage,
    pub call_count: Option<i64>,
    pub last_used_ms: Option<i64>,
    pub unused_days_elapsed: Option<i64>,
    pub issues: Vec<AuditIssueKind>,
    pub issue_details: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditGlobalInstructionSnapshot {
    pub agent_id: String,
    pub label: String,
    pub path: String,
    pub bytes: u64,
    pub lines: u64,
    pub static_tokens_estimate: i64,
    pub heavy_instruction: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditSnapshot {
    pub schema_version: u32,
    pub backend: String,
    pub generated_at_utc: String,
    pub generated_at_ms: i64,
    pub unused_threshold_days: u32,
    pub include_projects: bool,
    pub token_methodology: String,
    pub warnings: Vec<AuditWarningSnapshot>,
    pub summary: AuditSummarySnapshot,
    pub agents: Vec<AuditAgentSnapshot>,
    pub skills: Vec<AuditSkillSnapshot>,
    pub global_instructions: Vec<AuditGlobalInstructionSnapshot>,
}

pub async fn execute_audit(
    data_dir_arg: Option<&Path>,
    args: &AuditArgs,
) -> Result<(AuditSnapshot, Vec<String>), CliApiError> {
    if let Some(output_path) = args.output.as_ref() {
        if output_path.as_os_str().is_empty() {
            return Err(CliApiError::InvalidInput(
                "--output must not be empty".to_string(),
            ));
        }
    }

    let env = resolve_audit_env(data_dir_arg)?;
    let options = AuditOptions {
        unused_threshold_days: args.unused_days,
        include_projects: args.include_projects,
        agent_filter: args.agents.clone(),
        source_filter: args.source.into_core(),
        now_ms: None,
    };

    let db_path = env.app_data_dir.join(APP_DATABASE_FILE_NAME);
    let mut report = if db_path.is_file() {
        let pool = db::open_database(&db_path).await?;
        let res = run_local_skill_audit(Some(&pool), env.clone(), options).await;
        pool.close().await;
        res.map_err(map_audit_error)?
    } else {
        run_local_skill_audit(None, env.clone(), options)
            .await
            .map_err(map_audit_error)?
    };

    if !args.issues.is_empty() {
        apply_issue_filter(&mut report, &args.issues);
    }

    let redact_prefixes = if args.no_redact_home {
        Vec::new()
    } else {
        collect_home_prefixes(&env.home_dir)
    };
    let snapshot = build_snapshot(report, &redact_prefixes);

    if let Some(output_path) = args.output.as_deref() {
        write_snapshot_file(output_path, &snapshot)?;
    }

    let envelope_warnings = snapshot
        .warnings
        .iter()
        .map(|w| format!("[{}] ({}) {}", w.source, w.code, w.message))
        .collect();

    Ok((snapshot, envelope_warnings))
}

fn resolve_audit_env(data_dir_arg: Option<&Path>) -> Result<AuditEnvironmentConfig, CliApiError> {
    let home_dir = paths::resolve_home_dir();
    let app_data_dir = match data_dir_arg {
        Some(dir) => {
            if dir.as_os_str().is_empty() {
                return Err(CliApiError::InvalidInput(
                    "--data-dir must not be empty".to_string(),
                ));
            }
            dir.to_path_buf()
        }
        None => match std::env::var_os(DATA_DIR_ENV).filter(|v| !v.is_empty()) {
            Some(val) => PathBuf::from(val),
            None => paths::app_data_dir_override()
                .map(Path::to_path_buf)
                .unwrap_or_else(paths::default_app_data_dir),
        },
    };
    let xdg_state_home = std::env::var("XDG_STATE_HOME")
        .ok()
        .filter(|v| !v.trim().is_empty());

    Ok(AuditEnvironmentConfig {
        home_dir,
        app_data_dir,
        xdg_state_home,
    })
}

fn map_audit_error(error: SkillAuditError) -> CliApiError {
    match error {
        SkillAuditError::InvalidUnusedDays(_) => CliApiError::InvalidInput(error.to_string()),
        other => CliApiError::Internal(other.to_string()),
    }
}

fn apply_issue_filter(report: &mut SkillAuditReport, filters: &[AuditIssueFilter]) {
    let wanted: HashSet<AuditIssueKind> = filters
        .iter()
        .copied()
        .map(AuditIssueFilter::into_core)
        .collect();
    report
        .skills
        .retain(|item| item.issues.iter().any(|kind| wanted.contains(kind)));

    let mut unique_mounts: HashSet<&str> = HashSet::new();
    let mut unique_physical_bytes: HashMap<&str, u64> = HashMap::new();
    let mut optimizable_mounts: HashSet<&str> = HashSet::new();
    let mut issue_counts: BTreeMap<AuditIssueKind, usize> = BTreeMap::new();
    let mut skills_with_issues = 0usize;

    for item in &report.skills {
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

    report.summary.total_skill_instances = report.skills.len();
    report.summary.unique_mounts = unique_mounts.len();
    report.summary.unique_physical_skills = unique_physical_bytes.len();
    report.summary.total_physical_disk_bytes = unique_physical_bytes.values().copied().sum();
    report.summary.skills_with_issues = skills_with_issues;
    report.summary.optimizable_mounts = optimizable_mounts.len();
    report.summary.issue_counts = issue_counts;
}

fn write_snapshot_file(path: &Path, snapshot: &AuditSnapshot) -> Result<(), CliApiError> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|err| {
            CliApiError::InvalidPath(format!(
                "Failed to create snapshot parent directory '{}': {err}",
                parent.display()
            ))
        })?;
    }
    let mut encoded = serde_json::to_string_pretty(snapshot)
        .map_err(|err| CliApiError::Internal(err.to_string()))?;
    encoded.push('\n');
    std::fs::write(path, encoded).map_err(|err| {
        CliApiError::InvalidPath(format!(
            "Failed to write audit snapshot '{}': {err}",
            path.display()
        ))
    })
}

fn build_snapshot(report: SkillAuditReport, prefixes: &[String]) -> AuditSnapshot {
    let generated_at_utc = format_utc_rfc3339(report.generated_at_ms);
    let warnings = report
        .warnings
        .into_iter()
        .map(|w| convert_warning(w, prefixes))
        .collect();
    let summary = convert_summary(report.summary);
    let agents = report
        .agents
        .into_iter()
        .map(|a| convert_agent(a, prefixes))
        .collect();
    let skills = report
        .skills
        .into_iter()
        .map(|s| convert_skill(s, prefixes))
        .collect();
    let global_instructions = report
        .global_instructions
        .into_iter()
        .map(|g| convert_instruction(g, prefixes))
        .collect();

    AuditSnapshot {
        schema_version: report.schema_version,
        backend: AUDIT_BACKEND.to_string(),
        generated_at_utc,
        generated_at_ms: report.generated_at_ms,
        unused_threshold_days: report.unused_threshold_days,
        include_projects: report.include_projects,
        token_methodology: report.token_methodology,
        warnings,
        summary,
        agents,
        skills,
        global_instructions,
    }
}

fn convert_warning(w: AuditWarning, prefixes: &[String]) -> AuditWarningSnapshot {
    AuditWarningSnapshot {
        source: redact_home_path(&w.source, prefixes),
        code: w.code,
        message: w.message,
    }
}

fn convert_summary(s: AuditSummary) -> AuditSummarySnapshot {
    AuditSummarySnapshot {
        scanned_roots: s.scanned_roots,
        active_agents: s.active_agents,
        total_skill_instances: s.total_skill_instances,
        unique_mounts: s.unique_mounts,
        unique_physical_skills: s.unique_physical_skills,
        total_physical_disk_bytes: s.total_physical_disk_bytes,
        max_agent_catalog_tokens_estimate: s.max_agent_catalog_tokens_estimate,
        max_agent_id: s.max_agent_id,
        skills_with_issues: s.skills_with_issues,
        optimizable_mounts: s.optimizable_mounts,
        automatic_count: s.automatic_count,
        name_only_count: s.name_only_count,
        manual_or_conditional_count: s.manual_or_conditional_count,
        disabled_count: s.disabled_count,
        issue_counts: s.issue_counts,
    }
}

fn convert_agent(a: AuditAgentSummary, prefixes: &[String]) -> AuditAgentSnapshot {
    AuditAgentSnapshot {
        agent_id: a.agent_id,
        display_name: a.display_name,
        roots: a
            .roots
            .into_iter()
            .map(|r| redact_home_path(&r, prefixes))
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

fn convert_skill(s: AuditSkillItem, prefixes: &[String]) -> AuditSkillSnapshot {
    let mount_key = redact_home_path(&s.mount_key, prefixes);
    let display_key = if prefixes.is_empty() {
        s.display_key
    } else {
        format!("{}::{mount_key}", s.agent_id)
    };
    let instance_key = display_key.clone();

    AuditSkillSnapshot {
        instance_key,
        display_key,
        mount_key,
        physical_key: s.physical_key.map(|p| redact_home_path(&p, prefixes)),
        agent_id: s.agent_id,
        agent_label: s.agent_label,
        affected_agents: s.affected_agents,
        source_kind: s.source_kind,
        is_project: s.is_project,
        project_name: s.project_name,
        slug: s.slug,
        name: s.name,
        normalized_name: s.normalized_name,
        path: redact_home_path(&s.path, prefixes),
        root_path: redact_home_path(&s.root_path, prefixes),
        link_type: s.link_type,
        broken_link_kind: s.broken_link_kind,
        symlink_target: s.symlink_target.map(|p| redact_home_path(&p, prefixes)),
        ownership: s.ownership,
        writable: s.writable,
        write_block_reason: s.write_block_reason,
        central_skill_id: s.central_skill_id,
        central_backed: s.central_backed,
        central_content_matches: s.central_content_matches,
        is_platform_leftover: s.is_platform_leftover,
        has_pending_recovery: s.has_pending_recovery,
        repairable_central_uid: s.repairable_central_uid,
        visibility: s.visibility,
        visibility_source: s.visibility_source,
        shadowed_by: s.shadowed_by.map(|p| redact_home_path(&p, prefixes)),
        shadows: s
            .shadows
            .into_iter()
            .map(|p| redact_home_path(&p, prefixes))
            .collect(),
        disk_bytes: s.disk_bytes,
        file_count: s.file_count,
        disk_truncated: s.disk_truncated,
        top_files: s
            .top_files
            .into_iter()
            .map(|f: AuditFileEntry| AuditFileEntrySnapshot {
                rel_path: f.rel_path,
                bytes: f.bytes,
            })
            .collect(),
        raw_catalog_tokens: s.raw_catalog_tokens,
        effective_catalog_tokens: s.effective_catalog_tokens,
        estimated_catalog_bytes: s.estimated_catalog_bytes,
        description_chars: s.description_chars,
        body_tokens: s.body_tokens,
        body_lines: s.body_lines,
        skill_md_sha256: s.skill_md_sha256,
        usage_coverage: s.usage_coverage,
        call_count: s.call_count,
        last_used_ms: s.last_used_ms,
        unused_days_elapsed: s.unused_days_elapsed,
        issues: s.issues,
        issue_details: s.issue_details,
    }
}

fn convert_instruction(
    g: AuditGlobalInstruction,
    prefixes: &[String],
) -> AuditGlobalInstructionSnapshot {
    AuditGlobalInstructionSnapshot {
        agent_id: g.agent_id,
        label: g.label,
        path: redact_home_path(&g.path, prefixes),
        bytes: g.bytes,
        lines: g.lines,
        static_tokens_estimate: g.static_tokens_estimate,
        heavy_instruction: g.heavy_instruction,
    }
}

fn normalize_slash_path(raw: &str) -> String {
    let stripped = paths::strip_windows_extended_path_prefix(raw);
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

fn redact_home_path(raw: &str, prefixes: &[String]) -> String {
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

/// Format a Unix epoch millisecond timestamp as RFC 3339 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
pub(crate) fn format_utc_rfc3339(epoch_ms: i64) -> String {
    let total_secs = epoch_ms.div_euclid(1_000);
    let days = total_secs.div_euclid(86_400);
    let sec_of_day = total_secs.rem_euclid(86_400);
    let hour = sec_of_day / 3_600;
    let minute = (sec_of_day % 3_600) / 60;
    let second = sec_of_day % 60;

    // Howard Hinnant's civil_from_days algorithm (exact across the proleptic Gregorian calendar).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}
