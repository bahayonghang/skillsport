use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::optimize_types::RepairableCentralPreview;

pub const AUDIT_SCHEMA_VERSION: u32 = 2;
pub const TOKEN_METHODOLOGY: &str = "static_estimate_cjk_1_1_other_3_8_ceil";

pub const HEAVY_CATALOG_TOKENS: i64 = 120;
pub const HEAVY_CATALOG_CHARS: usize = 400;
pub const HEAVY_AGENT_CATALOG_TOKENS: i64 = 2_000;
pub const DANGER_AGENT_CATALOG_TOKENS: i64 = 5_000;
pub const HEAVY_AGENT_AUTO_SKILLS: usize = 20;
pub const DANGER_AGENT_AUTO_SKILLS: usize = 50;
pub const HOST_CATALOG_BYTE_LIMIT: u64 = 8_000;
pub const CLAUDE_DESCRIPTION_TRUNCATE_CHARS: usize = 250;
pub const CODEX_CATALOG_WRAPPER_BYTES: u64 =
    "<skills_instructions>\n</skills_instructions>\n".len() as u64;
pub const HEAVY_BODY_LINES: u64 = 500;
pub const HEAVY_BODY_TOKENS: i64 = 3_500;
pub const HEAVY_DISK_BYTES: u64 = 1_048_576;
pub const HEAVY_INSTRUCTION_TOKENS: i64 = 1_500;
pub const MAX_SKILL_MD_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_WALK_FILES: u64 = 10_000;
pub const MAX_WALK_DEPTH: usize = 32;
pub const DEFAULT_UNUSED_THRESHOLD_DAYS: u32 = 30;

#[derive(Debug, Error)]
pub enum SkillAuditError {
    #[error("Skill audit is only supported on the Local target")]
    LocalOnly,
    #[error("Invalid unused threshold days: {0} (expected 30, 60, or 90)")]
    InvalidUnusedDays(u32),
    #[error("Another local skill operation is running")]
    LockBusy,
    #[error("Skill archive not found: {0}")]
    ArchiveNotFound(String),
    #[error("Invalid skill archive identifier: {0}")]
    InvalidArchiveId(String),
    #[error("Invalid or corrupted skill archive manifest: {0}")]
    InvalidArchiveManifest(String),
    #[error("Restore destination already exists: {0}")]
    DestinationExists(String),
    #[error("Unsafe target path outside allowed skill or archive root: {0}")]
    UnsafePath(String),
    #[error("Failed to move archive to system trash: {0}")]
    TrashFailed(String),
    #[error("Database query failed: {0}")]
    Db(#[from] sqlx::Error),
    #[error("JSON serialization failed: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Audit task execution failed: {0}")]
    TaskJoin(String),
    #[error("I/O error during skill audit: {0}")]
    Io(#[from] std::io::Error),
}

impl SkillAuditError {
    pub const fn ipc_code(&self) -> &'static str {
        match self {
            Self::LocalOnly => "skill_audit.local_only",
            Self::InvalidUnusedDays(_) => "skill_audit.invalid_unused_days",
            Self::LockBusy => "skill_audit.lock_busy",
            Self::ArchiveNotFound(_) => "skill_audit.archive_not_found",
            Self::InvalidArchiveId(_) => "skill_audit.invalid_archive_id",
            Self::InvalidArchiveManifest(_) => "skill_audit.invalid_archive_manifest",
            Self::DestinationExists(_) => "skill_audit.destination_exists",
            Self::UnsafePath(_) => "skill_audit.unsafe_path",
            Self::TrashFailed(_) => "skill_audit.trash_failed",
            Self::Db(_) => "skill_audit.db",
            Self::Json(_) | Self::TaskJoin(_) | Self::Io(_) => "skill_audit.io",
        }
    }

    pub const fn retryable(&self) -> bool {
        matches!(self, Self::LockBusy)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillVisibility {
    Automatic,
    NameOnly,
    Conditional,
    ManualOnly,
    DisabledByHost,
}

impl SkillVisibility {
    /// Deterministic precedence:
    /// `DisabledByHost > ManualOnly > Conditional > NameOnly > Automatic`.
    pub const fn precedence(self) -> u8 {
        match self {
            Self::Automatic => 0,
            Self::NameOnly => 1,
            Self::Conditional => 2,
            Self::ManualOnly => 3,
            Self::DisabledByHost => 4,
        }
    }

    pub const fn counts_toward_catalog(self) -> bool {
        matches!(self, Self::Automatic | Self::NameOnly)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillOwnership {
    ManagedCentral,
    ManagedLocal,
    SkillsCliManaged,
    ReadOnlyPlugin,
    ParentAlias,
    Unknown,
}

impl SkillOwnership {
    pub const fn allows_mutation(self) -> bool {
        matches!(self, Self::ManagedCentral | Self::ManagedLocal)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditLinkType {
    Symlink,
    Copy,
    Alias,
    BrokenLink,
    UnreadableEntry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrokenLinkKind {
    DanglingTarget,
    TargetMissingSkillMd,
    UnreadableEntry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollisionPolicy {
    FirstWins,
    LastWins,
    KeepAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageCoverage {
    Available,
    Unavailable,
    Ambiguous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetTier {
    Ok,
    Warning,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditIssueKind {
    Stale,
    HeavyCatalog,
    HeavyBody,
    HeavyDisk,
    DuplicateOrShadow,
    BrokenOrLeftover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditSourceKind {
    User,
    Plugin,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditWarning {
    pub source: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditFileEntry {
    pub rel_path: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditSkillItem {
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repairable_central_preview: Option<RepairableCentralPreview>,
    pub visibility: SkillVisibility,
    pub visibility_source: String,
    pub shadowed_by: Option<String>,
    pub shadows: Vec<String>,
    pub disk_bytes: u64,
    pub file_count: u64,
    pub disk_truncated: bool,
    pub top_files: Vec<AuditFileEntry>,
    pub raw_catalog_tokens: Option<i64>,
    pub effective_catalog_tokens: i64,
    pub estimated_catalog_bytes: u64,
    pub description_chars: usize,
    pub description_text: String,
    pub body_tokens: Option<i64>,
    pub body_lines: u64,
    pub skill_md_sha256: Option<String>,
    pub usage_coverage: UsageCoverage,
    pub call_count: Option<i64>,
    pub last_used_ms: Option<i64>,
    pub unused_days_elapsed: Option<i64>,
    pub issues: Vec<AuditIssueKind>,
    pub issue_details: Vec<String>,
    pub observation_row_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditAgentSummary {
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditGlobalInstruction {
    pub agent_id: String,
    pub label: String,
    pub path: String,
    pub bytes: u64,
    pub lines: u64,
    pub static_tokens_estimate: i64,
    pub heavy_instruction: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditSummary {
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillAuditReport {
    pub schema_version: u32,
    pub generated_at_ms: i64,
    pub unused_threshold_days: u32,
    pub include_projects: bool,
    pub token_methodology: String,
    pub summary: AuditSummary,
    pub agents: Vec<AuditAgentSummary>,
    pub skills: Vec<AuditSkillItem>,
    pub global_instructions: Vec<AuditGlobalInstruction>,
    pub warnings: Vec<AuditWarning>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditOptions {
    pub unused_threshold_days: u32,
    pub include_projects: bool,
    pub agent_filter: Vec<String>,
    pub source_filter: Option<AuditSourceKind>,
    pub now_ms: Option<i64>,
}

impl Default for AuditOptions {
    fn default() -> Self {
        Self {
            unused_threshold_days: DEFAULT_UNUSED_THRESHOLD_DAYS,
            include_projects: false,
            agent_filter: Vec::new(),
            source_filter: None,
            now_ms: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEnvironmentConfig {
    pub home_dir: PathBuf,
    pub app_data_dir: PathBuf,
    pub xdg_state_home: Option<String>,
}

impl AuditEnvironmentConfig {
    pub fn from_process() -> Self {
        Self {
            home_dir: crate::paths::resolve_home_dir(),
            app_data_dir: crate::paths::app_data_dir(),
            xdg_state_home: std::env::var("XDG_STATE_HOME").ok(),
        }
    }

    pub fn central_skills_dir(&self) -> PathBuf {
        self.app_data_dir.join("skills")
    }

    pub fn universal_skills_dir(&self) -> PathBuf {
        self.home_dir
            .join(crate::paths::UNIVERSAL_AGENTS_DIR_NAME)
            .join("skills")
    }

    pub fn archive_skills_dir(&self) -> PathBuf {
        self.app_data_dir.join("archive").join("skills")
    }
}
