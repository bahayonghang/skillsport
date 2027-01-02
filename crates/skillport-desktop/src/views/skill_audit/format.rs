//! Pure formatting helpers for Skill Audit numbers, sizes, timestamps, and
//! usage states. Strictly avoids U+2014 em-dashes in all outputs.

use skillport_core::services::skill_audit::{
    AuditGlobalInstruction, AuditSkillItem, UsageCoverage,
};

use crate::views::usage::grouped;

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
