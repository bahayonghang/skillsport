//! Public types for Skill Audit optimization planning, execution,
//! TOCTOU fingerprinting, and two-layer Skill Archive records (SA-02).

use serde::{Deserialize, Serialize};

use super::types::{AuditLinkType, BrokenLinkKind, BudgetTier, SkillOwnership, SkillVisibility};

pub const ARCHIVE_SCHEMA_VERSION: u32 = 1;

/// Read-only preview of the matching Central skill for a repairable broken link,
/// enabling deterministic positive `+N` catalog delta simulation (TKR-15).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairableCentralPreview {
    pub name: String,
    pub normalized_name: String,
    pub description_text: String,
    pub visibility: SkillVisibility,
    pub raw_catalog_tokens: Option<i64>,
    pub effective_catalog_tokens: i64,
    pub estimated_catalog_bytes: u64,
    pub body_tokens: Option<i64>,
    pub physical_key: String,
}

/// Five mutually exclusive, safety-graded optimization actions (TKR-01, TKR-12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditOptimizationAction {
    RepairBrokenLinkToCentral,
    UnlinkCentralBacked,
    ArchiveAndRemove,
    DeduplicateToSymlink,
    CleanBrokenLink,
}

/// Selection input to `simulate_batch_plan`.
///
/// Accepts either a `mount_key` or a `display_key` (resolved to its canonical
/// `mount_key` and deduplicated). When `requested_action` is `None`, the
/// recommended safety-graded action is chosen automatically.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditBatchSelection {
    pub mount_key: String,
    #[serde(default)]
    pub requested_action: Option<AuditOptimizationAction>,
}

impl AuditBatchSelection {
    pub fn default_action(mount_key: impl Into<String>) -> Self {
        Self {
            mount_key: mount_key.into(),
            requested_action: None,
        }
    }

    pub fn with_action(mount_key: impl Into<String>, action: AuditOptimizationAction) -> Self {
        Self {
            mount_key: mount_key.into(),
            requested_action: Some(action),
        }
    }
}

/// Snapshot fingerprint captured during simulation and re-verified under
/// `CentralMutationLock` before mutating the slot (TKR-02).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditExpectedFingerprint {
    pub link_type: AuditLinkType,
    pub broken_link_kind: Option<BrokenLinkKind>,
    pub symlink_target: Option<String>,
    pub content_sha256: Option<String>,
    pub central_skill_id: Option<String>,
    pub repairable_central_uid: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditBatchPlanItem {
    pub mount_key: String,
    pub path: String,
    pub slug: String,
    pub skill_name: String,
    pub primary_agent_id: String,
    pub affected_agents: Vec<String>,
    pub action: AuditOptimizationAction,
    pub physical_key: Option<String>,
    pub disk_bytes: u64,
    pub catalog_tokens: i64,
    pub body_tokens: i64,
    pub central_skill_id: Option<String>,
    pub repairable_central_uid: Option<String>,
    pub is_platform_leftover: bool,
    pub observation_row_ids: Vec<(String, String)>,
    pub reason: String,
    pub expected_fingerprint: AuditExpectedFingerprint,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditBlockedPlanItem {
    pub mount_key: String,
    pub path: String,
    pub slug: String,
    pub affected_agents: Vec<String>,
    pub ownership: SkillOwnership,
    pub reason_code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCatalogTokenDelta {
    pub agent_id: String,
    pub display_name: String,
    pub before_catalog_tokens: i64,
    pub after_catalog_tokens: i64,
    pub net_catalog_tokens_delta: i64,
    pub before_catalog_bytes: u64,
    pub after_catalog_bytes: u64,
    pub before_truncation_risk: bool,
    pub after_truncation_risk: bool,
    pub before_budget_tier: BudgetTier,
    pub after_budget_tier: BudgetTier,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditBatchPlan {
    pub items: Vec<AuditBatchPlanItem>,
    pub blocked: Vec<AuditBlockedPlanItem>,
    pub removed_mount_bytes: u64,
    pub archive_added_bytes: u64,
    pub net_physical_disk_delta_bytes: i64,
    pub agent_catalog_deltas: Vec<AgentCatalogTokenDelta>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditExecutionStatus {
    Succeeded,
    SkippedDrift,
    Blocked,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditExecutionItemResult {
    pub mount_key: String,
    pub path: String,
    pub slug: String,
    pub affected_agents: Vec<String>,
    pub action: AuditOptimizationAction,
    pub status: AuditExecutionStatus,
    pub archive_id: Option<String>,
    pub reason_code: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditBatchResult {
    pub items: Vec<AuditExecutionItemResult>,
    pub succeeded_count: usize,
    pub skipped_drift_count: usize,
    pub blocked_count: usize,
    pub failed_count: usize,
}

/// On-disk archive manifest stored atomically at
/// `<app_data_dir>/archive/skills/<archive_id>/manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SkillArchiveManifest {
    pub schema_version: u32,
    pub archive_id: String,
    pub archived_at_ms: i64,
    pub mount_key: String,
    pub affected_agents: Vec<String>,
    pub skill_id: String,
    pub skill_name: String,
    pub original_path: String,
    pub original_link_type: AuditLinkType,
    pub symlink_target: Option<String>,
    pub reason: String,
    pub content_sha256: String,
    pub byte_size: u64,
    pub catalog_tokens: i64,
    pub body_tokens: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillArchiveRecord {
    pub manifest: SkillArchiveManifest,
    pub archive_dir: String,
    pub payload_exists: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillArchiveRestoreResult {
    pub archive_id: String,
    pub restored_path: String,
    pub content_sha256: String,
    pub byte_size: u64,
}
