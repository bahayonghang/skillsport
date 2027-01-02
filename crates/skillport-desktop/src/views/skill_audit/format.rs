//! Pure formatting helpers for Skill Audit numbers, sizes, timestamps, and
//! usage states. Strictly avoids U+2014 em-dashes in all outputs.

use skillport_core::services::skill_audit::{
    AuditBatchPlan, AuditGlobalInstruction, AuditOptimizationAction, AuditSkillItem, UsageCoverage,
};

use crate::views::usage::grouped;

/// Canonical display order for the 5 safety-graded optimization action groups.
pub const ACTION_GROUP_ORDER: [AuditOptimizationAction; 5] = [
    AuditOptimizationAction::RepairBrokenLinkToCentral,
    AuditOptimizationAction::UnlinkCentralBacked,
    AuditOptimizationAction::ArchiveAndRemove,
    AuditOptimizationAction::DeduplicateToSymlink,
    AuditOptimizationAction::CleanBrokenLink,
];

/// Human-readable binary byte size for tabular display (e.g. `0 B`, `4.0 KB`, `2.0 MB`).
pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / KIB)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / MIB)
    } else {
        format!("{:.2} GB", bytes as f64 / GIB)
    }
}

/// Group an integer token / count value with thousands separators (`tnum`-ready).
pub fn format_count(n: i64) -> String {
    grouped(n)
}

/// Format a signed integer delta with explicit `+N` for positive values (`TKR-15`).
pub fn format_signed_count(delta: i64) -> String {
    if delta > 0 {
        format!("+{}", grouped(delta))
    } else if delta < 0 {
        format!("-{}", grouped(delta.unsigned_abs() as i64))
    } else {
        "0".to_string()
    }
}

/// Format a signed byte delta with explicit `+` / `-` prefix (`TKR-15`).
pub fn format_signed_bytes(delta: i64) -> String {
    if delta > 0 {
        format!("+{}", format_bytes(delta as u64))
    } else if delta < 0 {
        format!("-{}", format_bytes(delta.unsigned_abs()))
    } else {
        "0 B".to_string()
    }
}

/// Sum of net catalog token deltas across all affected agents in a simulated plan.
pub fn total_catalog_delta(plan: &AuditBatchPlan) -> i64 {
    plan.agent_catalog_deltas
        .iter()
        .map(|d| d.net_catalog_tokens_delta)
        .sum()
}

/// Format a millisecond UNIX timestamp in local time (`YYYY-MM-DD HH:MM`),
/// falling back to `"--"` (never U+2014).
pub fn format_timestamp(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| "--".into())
}

/// Classified unused-days display state for a skill row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnusedDisplay {
    Days(i64),
    NeverUsed,
    Unavailable,
    Ambiguous,
}

/// Derive the honest unused-days classification respecting `UsageCoverage`.
pub fn classify_unused(item: &AuditSkillItem) -> UnusedDisplay {
    match item.usage_coverage {
        UsageCoverage::Unavailable => UnusedDisplay::Unavailable,
        UsageCoverage::Ambiguous => UnusedDisplay::Ambiguous,
        UsageCoverage::Available => match (item.call_count, item.unused_days_elapsed) {
            (Some(0), _) | (None, None) => UnusedDisplay::NeverUsed,
            (_, Some(days)) => UnusedDisplay::Days(days.max(0)),
            (Some(_), None) => UnusedDisplay::Days(0),
        },
    }
}

/// Total `(file_count, total_bytes, total_static_tokens)` across global instruction files.
pub fn global_instructions_totals(items: &[AuditGlobalInstruction]) -> (usize, u64, i64) {
    let bytes = items.iter().map(|i| i.bytes).sum();
    let tokens = items.iter().map(|i| i.static_tokens_estimate).sum();
    (items.len(), bytes, tokens)
}
