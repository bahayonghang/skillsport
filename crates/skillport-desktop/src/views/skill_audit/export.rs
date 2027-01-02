//! Versioned AuditSnapshot JSON export (compatible with
//! `skills/skillport-audit/scripts/archive_and_diff.py compare`) and
//! human-readable Markdown report formatter (SkillPort 2.11, SA-05).
//!
//! Reuses `skillport_core::services::skill_audit::snapshot` as the single source
//! of truth for snapshot DTOs and home-prefix redaction, with zero U+2014.

use std::path::Path;

use skillport_core::services::skill_audit::{
    snapshot::{
        build_audit_snapshot, format_utc_rfc3339 as core_format_utc_rfc3339,
        redact_home_in_text as core_redact_home_in_text, redact_home_path as core_redact_home_path,
    },
    AuditSkillItem, SkillAuditReport,
};

use super::format::{format_bytes, format_count};

pub const DESKTOP_AUDIT_BACKEND: &str = "skillport-desktop";

/// Format a versioned `schema_version: 2` JSON snapshot matching
/// `skillport-cli audit --output` and `archive_and_diff.py compare`.
pub fn format_snapshot_json(
    report: &SkillAuditReport,
    home_dir: Option<&Path>,
) -> Result<String, serde_json::Error> {
    let export = match home_dir {
        Some(home) => build_audit_snapshot(report, home, DESKTOP_AUDIT_BACKEND, true),
        None => build_audit_snapshot(report, Path::new(""), DESKTOP_AUDIT_BACKEND, false),
    };
    let mut text = serde_json::to_string_pretty(&export)?;
    text.push('\n');
    Ok(text)
}

/// Format a clean Markdown audit report with home-prefix redaction and zero U+2014.
pub fn format_report_markdown(report: &SkillAuditReport, home_dir: Option<&Path>) -> String {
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
            let path = redact_home_path(&sk.path, home_dir);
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
            let path = redact_home_path(&inst.path, home_dir);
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
            let src = redact_home_path(&w.source, home_dir);
            let msg = redact_home_in_text(&w.message, home_dir);
            out.push(format!("- `[{}]` ({}): {}", src, w.code, msg));
        }
    }

    out.push(String::new());
    out.join("\n")
}

/// Replace `home_dir` prefix in `raw` with `~` (normalizing slashes).
pub fn redact_home_path(raw: &str, home_dir: Option<&Path>) -> String {
    match home_dir {
        Some(home) => core_redact_home_path(raw, home),
        None => raw.to_string(),
    }
}

/// Replace all embedded occurrences of `home_dir` in `text` with `~`.
pub fn redact_home_in_text(text: &str, home_dir: Option<&Path>) -> String {
    match home_dir {
        Some(home) => core_redact_home_in_text(text, home),
        None => text.to_string(),
    }
}

/// Format epoch milliseconds as RFC 3339 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn format_utc_rfc3339(epoch_ms: i64) -> String {
    core_format_utc_rfc3339(epoch_ms)
}
