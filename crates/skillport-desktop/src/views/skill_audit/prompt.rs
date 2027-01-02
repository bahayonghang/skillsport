//! Pure optimization prompt generator referencing `skillport-audit` workflow
//! (SkillPort 2.11, SA-05). Zero GPUI state, zero I/O, zero U+2014 em-dashes.

use std::path::Path;

use skillport_core::services::skill_audit::{
    AuditIssueKind, AuditLinkType, AuditSkillItem, SkillVisibility,
};

use super::export::{redact_home_in_text, redact_home_path};
use super::format::{format_bytes, format_count};
use crate::models::skill_audit::is_item_writable;

/// Whether the inspector should offer the "Copy Optimization Prompt" action.
///
/// Eligible when the skill triggers `HeavyCatalog`, `HeavyBody`, or
/// `DuplicateOrShadow`, OR is a healthy writable `Automatic` skill that can be
/// converted to zero-delete `ManualOnly` (`disable-model-invocation: true`).
pub fn is_prompt_eligible(item: &AuditSkillItem) -> bool {
    let has_content_issue = item.issues.iter().any(|kind| {
        matches!(
            kind,
            AuditIssueKind::HeavyCatalog
                | AuditIssueKind::HeavyBody
                | AuditIssueKind::DuplicateOrShadow
        )
    });
    if has_content_issue {
        return true;
    }
    item.visibility == SkillVisibility::Automatic
        && is_item_writable(item)
        && !matches!(
            item.link_type,
            AuditLinkType::BrokenLink | AuditLinkType::UnreadableEntry
        )
}

/// Build a structured, home-redacted optimization prompt referencing the
/// `skillport-audit` skill workflow.
pub fn build_optimization_prompt(item: &AuditSkillItem, home_dir: Option<&Path>) -> String {
    let redacted_path = redact_home_path(&item.path, home_dir);
    let agents = if item.affected_agents.is_empty() {
        item.agent_id.clone()
    } else {
        item.affected_agents.join(", ")
    };

    let mut goals = Vec::new();
    if item.issues.contains(&AuditIssueKind::HeavyCatalog) {
        goals.push(
            "- Trim YAML frontmatter `description` to <= 120 static est. tokens (<= 400 chars) while preserving routing accuracy.",
        );
    }
    if item.issues.contains(&AuditIssueKind::HeavyBody) {
        goals.push(
            "- Apply Progressive Disclosure: move long reference tables/examples from `SKILL.md` into `references/` so body stays <= 500 lines and <= 3,500 static est. tokens.",
        );
    }
    if item.issues.contains(&AuditIssueKind::DuplicateOrShadow) {
        goals.push(
            "- Inspect duplicate copies or name-shadowing roots and consolidate into one Central-managed source linked across agents.",
        );
    }
    if item.visibility == SkillVisibility::Automatic {
        goals.push(
            "- If this skill is only needed on explicit user invocation, consider zero-delete Manual-Only conversion (`disable-model-invocation: true` in frontmatter) to drop its always-on catalog cost to 0.",
        );
    }
    if goals.is_empty() {
        goals.push(
            "- Review frontmatter, body structure, and Progressive Disclosure split without deleting required behavior.",
        );
    }

    let body_line = match item.body_tokens {
        Some(tok) => format!(
            "~{} tok (static est.), {} lines",
            format_count(tok),
            format_count(item.body_lines as i64)
        ),
        None => "N/A".to_string(),
    };

    let mut lines = vec![
        format!(
            "Use the `skillport-audit` skill workflow to safely optimize the skill `{}` (`{}`).",
            item.name, item.slug
        ),
        String::new(),
        "## Audited Facts (Static Estimate)".to_string(),
        format!("- Affected agents: {agents}"),
        format!("- Mount path: `{redacted_path}`"),
        format!(
            "- Visibility: {:?} (source: {})",
            item.visibility, item.visibility_source
        ),
        format!(
            "- Effective always-on catalog: ~{} tok (static est., {} chars description)",
            format_count(item.effective_catalog_tokens),
            item.description_chars
        ),
        format!("- Triggered SKILL.md body: {body_line}"),
        format!(
            "- Directory disk footprint: {} ({} files)",
            format_bytes(item.disk_bytes),
            item.file_count
        ),
    ];

    if !item.issue_details.is_empty() {
        lines.push("- Triggered diagnostics:".to_string());
        for detail in &item.issue_details {
            let safe_detail = redact_home_in_text(detail, home_dir);
            lines.push(format!("  - {safe_detail}"));
        }
    }

    lines.push(String::new());
    lines.push("## Requested Optimization Steps".to_string());
    lines.push(
        "1. Capture a baseline snapshot first (`skillport-cli --json audit --output baseline.json`)."
            .to_string(),
    );
    lines.push("2. Propose a minimal, backup-first diff covering:".to_string());
    for g in goals {
        lines.push(format!("   {g}"));
    }
    lines.push(
        "3. Wait for my explicit confirmation before modifying any files, and keep third-party read-only plugins untouched."
            .to_string(),
    );
    lines.push(
        "4. After applying approved edits, generate an after-snapshot with the same backend and run `archive_and_diff.py compare` to report measured before/after deltas."
            .to_string(),
    );

    lines.join("\n")
}
