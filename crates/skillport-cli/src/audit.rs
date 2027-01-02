//! Zero-side-effect read-only `skillport-cli audit` subcommand and versioned
//! `AuditSnapshot` serialization compatible with `archive_and_diff.py compare`
//! (TKR-04, TKR-13, TKR-14).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use clap::{Args, ValueEnum};

use skillport_core::cli_api::CliApiError;
use skillport_core::db;
use skillport_core::paths;
use skillport_core::services::skill_audit::snapshot::build_audit_snapshot;
#[cfg(test)]
pub(crate) use skillport_core::services::skill_audit::snapshot::format_utc_rfc3339;
pub use skillport_core::services::skill_audit::snapshot::AuditSnapshot;
use skillport_core::services::skill_audit::{
    run_local_skill_audit, AuditEnvironmentConfig, AuditIssueKind, AuditOptions, AuditSourceKind,
    SkillAuditError, SkillAuditReport, DEFAULT_UNUSED_THRESHOLD_DAYS,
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

    let snapshot =
        build_audit_snapshot(&report, &env.home_dir, AUDIT_BACKEND, !args.no_redact_home);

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
