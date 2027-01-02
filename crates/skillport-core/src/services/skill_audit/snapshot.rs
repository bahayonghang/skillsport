//! Shared versioned `AuditSnapshot` DTO (`schema_version: 2`) and home-prefix
//! path/text redaction shared by `skillport-cli audit` and `skillport-desktop`
//! exports, compatible with `skills/skillport-audit/scripts/archive_and_diff.py compare`.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use crate::paths::strip_windows_extended_path_prefix;

use super::types::{
    AuditAgentSummary, AuditFileEntry, AuditGlobalInstruction, AuditIssueKind, AuditLinkType,
    AuditSkillItem, AuditSourceKind, AuditSummary, AuditWarning, BrokenLinkKind, BudgetTier,
    CollisionPolicy, SkillAuditReport, SkillOwnership, SkillVisibility, UsageCoverage,
};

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

/// Build the canonical versioned `AuditSnapshot` from a [`SkillAuditReport`].
///
/// When `redact_home` is `true`, all path fields, keys, `issue_details`, and
/// `warnings[].message` have `home_dir` prefixes replaced with `~`.
pub fn build_audit_snapshot(
    report: &SkillAuditReport,
    home_dir: &Path,
    backend: &str,
    redact_home: bool,
) -> AuditSnapshot {
    let prefixes = if redact_home {
        collect_home_prefixes(home_dir)
    } else {
        Vec::new()
    };
    let text_needles = if redact_home {
        collect_text_needles(&prefixes)
    } else {
        Vec::new()
    };

    AuditSnapshot {
        schema_version: report.schema_version,
        backend: backend.to_string(),
        generated_at_utc: format_utc_rfc3339(report.generated_at_ms),
        generated_at_ms: report.generated_at_ms,
        unused_threshold_days: report.unused_threshold_days,
        include_projects: report.include_projects,
        token_methodology: report.token_methodology.clone(),
        warnings: report
            .warnings
            .iter()
            .map(|w| convert_warning(w, &prefixes, &text_needles))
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
            .map(|s| convert_skill(s, &prefixes, &text_needles))
            .collect(),
        global_instructions: report
            .global_instructions
            .iter()
            .map(|g| convert_instruction(g, &prefixes))
            .collect(),
    }
}

/// Replace `home_dir` prefix in a path string with `~` (normalizing slashes).
pub fn redact_home_path(raw: &str, home_dir: &Path) -> String {
    let prefixes = collect_home_prefixes(home_dir);
    redact_path_with_prefixes(raw, &prefixes)
}

/// Replace all occurrences of `home_dir` (forward-slash, backslash, or Windows
/// extended-length variants) embedded inside freeform text with `~`.
pub fn redact_home_in_text(text: &str, home_dir: &Path) -> String {
    let prefixes = collect_home_prefixes(home_dir);
    let needles = collect_text_needles(&prefixes);
    redact_text_with_needles(text, &needles)
}

/// Format a Unix epoch millisecond timestamp as RFC 3339 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn format_utc_rfc3339(epoch_ms: i64) -> String {
    let total_secs = epoch_ms.div_euclid(1_000);
    let days = total_secs.div_euclid(86_400);
    let sec_of_day = total_secs.rem_euclid(86_400);
    let hour = sec_of_day / 3_600;
    let minute = (sec_of_day % 3_600) / 60;
    let second = sec_of_day % 60;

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
    if !raw.is_empty() && raw != "/" {
        prefixes.push(raw);
    }
    if !home_dir.as_os_str().is_empty() {
        if let Ok(canon) = std::fs::canonicalize(home_dir) {
            let canon_str = normalize_slash_path(&canon.to_string_lossy());
            if !canon_str.is_empty()
                && canon_str != "/"
                && !prefixes.iter().any(|p| p == &canon_str)
            {
                prefixes.push(canon_str);
            }
        }
    }
    prefixes.sort_by_key(|p| std::cmp::Reverse(p.len()));
    prefixes
}

fn collect_text_needles(prefixes: &[String]) -> Vec<(String, bool)> {
    let mut needles: Vec<(String, bool)> = Vec::new();
    let mut push_unique = |candidate: String, is_backslash: bool| {
        if !candidate.is_empty() && !needles.iter().any(|(existing, _)| existing == &candidate) {
            needles.push((candidate, is_backslash));
        }
    };

    for prefix in prefixes {
        push_unique(prefix.clone(), false);
        let is_drive = prefix.len() >= 2 && prefix.as_bytes()[1] == b':';
        if is_drive {
            push_unique(format!("//?/{prefix}"), false);
        }
        let backslash = prefix.replace('/', "\\");
        if backslash != *prefix {
            push_unique(backslash.clone(), true);
            if is_drive {
                push_unique(format!(r"\\?\{backslash}"), true);
            }
        }
    }
    needles.sort_by_key(|(s, _)| std::cmp::Reverse(s.len()));
    needles
}

fn redact_path_with_prefixes(raw: &str, prefixes: &[String]) -> String {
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

fn match_prefix_byte_len(haystack: &str, needle: &str) -> Option<usize> {
    #[cfg(windows)]
    {
        let mut h_iter = haystack.char_indices();
        let mut n_iter = needle.chars();
        let mut end = 0usize;
        loop {
            match n_iter.next() {
                None => return Some(end),
                Some(nc) => {
                    let (idx, hc) = h_iter.next()?;
                    if !hc.to_lowercase().eq(nc.to_lowercase()) {
                        return None;
                    }
                    end = idx + hc.len_utf8();
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        haystack.starts_with(needle).then_some(needle.len())
    }
}

fn is_text_path_boundary(ch: char) -> bool {
    matches!(
        ch,
        '/' | '\\'
            | '`'
            | '\''
            | '"'
            | ')'
            | ']'
            | '}'
            | ','
            | ';'
            | ':'
            | ' '
            | '\t'
            | '\n'
            | '\r'
    )
}

fn is_text_path_terminator(ch: char) -> bool {
    matches!(
        ch,
        '`' | '\'' | '"' | ')' | ']' | '}' | ',' | ';' | ' ' | '\t' | '\n' | '\r'
    )
}

fn redact_text_with_needles(text: &str, needles: &[(String, bool)]) -> String {
    if needles.is_empty() || text.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut pos = 0usize;
    while pos < text.len() {
        let rest = &text[pos..];
        let mut matched: Option<(usize, bool)> = None;
        for (needle, is_backslash) in needles {
            if let Some(len) = match_prefix_byte_len(rest, needle) {
                let after = &rest[len..];
                if after.is_empty() || after.chars().next().is_some_and(is_text_path_boundary) {
                    matched = Some((len, *is_backslash));
                    break;
                }
            }
        }
        if let Some((len, is_backslash)) = matched {
            out.push('~');
            pos += len;
            if is_backslash {
                // Normalize remaining Windows path separators inside the same path token.
                while pos < text.len() {
                    let ch = text[pos..].chars().next().unwrap();
                    if is_text_path_terminator(ch) {
                        break;
                    }
                    if ch == '\\' {
                        out.push('/');
                    } else {
                        out.push(ch);
                    }
                    pos += ch.len_utf8();
                }
            }
        } else {
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            pos += ch.len_utf8();
        }
    }
    out
}

fn convert_warning(
    w: &AuditWarning,
    prefixes: &[String],
    needles: &[(String, bool)],
) -> AuditWarningSnapshot {
    AuditWarningSnapshot {
        source: redact_path_with_prefixes(&w.source, prefixes),
        code: w.code.clone(),
        message: redact_text_with_needles(&w.message, needles),
    }
}

fn convert_summary(s: &AuditSummary) -> AuditSummarySnapshot {
    AuditSummarySnapshot {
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

fn convert_agent(a: &AuditAgentSummary, prefixes: &[String]) -> AuditAgentSnapshot {
    AuditAgentSnapshot {
        agent_id: a.agent_id.clone(),
        display_name: a.display_name.clone(),
        roots: a
            .roots
            .iter()
            .map(|r| redact_path_with_prefixes(r, prefixes))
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

fn convert_skill(
    s: &AuditSkillItem,
    prefixes: &[String],
    needles: &[(String, bool)],
) -> AuditSkillSnapshot {
    let mount_key = redact_path_with_prefixes(&s.mount_key, prefixes);
    let display_key = if prefixes.is_empty() {
        s.display_key.clone()
    } else {
        format!("{}::{mount_key}", s.agent_id)
    };
    let instance_key = display_key.clone();

    AuditSkillSnapshot {
        instance_key,
        display_key,
        mount_key,
        physical_key: s
            .physical_key
            .as_deref()
            .map(|p| redact_path_with_prefixes(p, prefixes)),
        agent_id: s.agent_id.clone(),
        agent_label: s.agent_label.clone(),
        affected_agents: s.affected_agents.clone(),
        source_kind: s.source_kind,
        is_project: s.is_project,
        project_name: s.project_name.clone(),
        slug: s.slug.clone(),
        name: s.name.clone(),
        normalized_name: s.normalized_name.clone(),
        path: redact_path_with_prefixes(&s.path, prefixes),
        root_path: redact_path_with_prefixes(&s.root_path, prefixes),
        link_type: s.link_type,
        broken_link_kind: s.broken_link_kind,
        symlink_target: s
            .symlink_target
            .as_deref()
            .map(|p| redact_path_with_prefixes(p, prefixes)),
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
            .map(|p| redact_path_with_prefixes(p, prefixes)),
        shadows: s
            .shadows
            .iter()
            .map(|p| redact_path_with_prefixes(p, prefixes))
            .collect(),
        disk_bytes: s.disk_bytes,
        file_count: s.file_count,
        disk_truncated: s.disk_truncated,
        top_files: s
            .top_files
            .iter()
            .map(|f: &AuditFileEntry| AuditFileEntrySnapshot {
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
        issue_details: s
            .issue_details
            .iter()
            .map(|d| redact_text_with_needles(d, needles))
            .collect(),
    }
}

fn convert_instruction(
    g: &AuditGlobalInstruction,
    prefixes: &[String],
) -> AuditGlobalInstructionSnapshot {
    AuditGlobalInstructionSnapshot {
        agent_id: g.agent_id.clone(),
        label: g.label.clone(),
        path: redact_path_with_prefixes(&g.path, prefixes),
        bytes: g.bytes,
        lines: g.lines,
        static_tokens_estimate: g.static_tokens_estimate,
        heavy_instruction: g.heavy_instruction,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::services::skill_audit::{AUDIT_SCHEMA_VERSION, TOKEN_METHODOLOGY};

    #[test]
    fn redact_home_in_text_redacts_embedded_paths_and_preserves_siblings() {
        let home = Path::new(r"C:\Users\secret_owner");
        let text = r"Shadowed by `C:\Users\secret_owner\.gemini\config\skills\demo` and \\?\C:\Users\secret_owner\.claude\skills\demo; sibling C:\Users\secret_owner2\keep stays intact";
        let redacted = redact_home_in_text(text, home);
        assert!(
            !redacted.contains("secret_owner\\") && !redacted.contains("secret_owner/"),
            "home path leaked in: {redacted}"
        );
        assert!(redacted.contains("`~/.gemini/config/skills/demo`"));
        assert!(redacted.contains("~/.claude/skills/demo"));
        assert!(redacted.contains(r"C:\Users\secret_owner2\keep"));
    }

    #[test]
    fn build_audit_snapshot_redacts_issue_details_and_warning_messages() {
        let home = Path::new("C:/Users/private_alice");
        let report = SkillAuditReport {
            schema_version: AUDIT_SCHEMA_VERSION,
            generated_at_ms: 1_760_000_000_000,
            unused_threshold_days: 30,
            include_projects: false,
            token_methodology: TOKEN_METHODOLOGY.to_string(),
            summary: AuditSummary::default(),
            agents: Vec::new(),
            skills: vec![AuditSkillItem {
                display_key: "antigravity::C:/Users/private_alice/.agents/skills/dup".into(),
                mount_key: "C:/Users/private_alice/.agents/skills/dup".into(),
                physical_key: Some("C:/Users/private_alice/.agents/skills/dup".into()),
                agent_id: "antigravity".into(),
                agent_label: "Antigravity".into(),
                affected_agents: vec!["antigravity".into()],
                source_kind: AuditSourceKind::User,
                is_project: false,
                project_name: None,
                slug: "dup".into(),
                name: "Dup".into(),
                normalized_name: "dup".into(),
                path: r"C:\Users\private_alice\.agents\skills\dup".into(),
                root_path: r"C:\Users\private_alice\.agents\skills".into(),
                link_type: AuditLinkType::Copy,
                broken_link_kind: None,
                symlink_target: Some(r"C:\Users\private_alice\central\dup".into()),
                ownership: SkillOwnership::ManagedLocal,
                writable: true,
                write_block_reason: None,
                central_skill_id: None,
                central_backed: false,
                central_content_matches: None,
                is_platform_leftover: false,
                has_pending_recovery: false,
                repairable_central_uid: None,
                repairable_central_preview: None,
                visibility: SkillVisibility::Automatic,
                visibility_source: "default".into(),
                shadowed_by: Some(r"C:\Users\private_alice\.gemini\config\skills\dup".into()),
                shadows: vec![r"C:\Users\private_alice\.codex\skills\dup".into()],
                disk_bytes: 512,
                file_count: 1,
                disk_truncated: false,
                top_files: Vec::new(),
                raw_catalog_tokens: Some(10),
                effective_catalog_tokens: 0,
                estimated_catalog_bytes: 0,
                description_chars: 10,
                description_text: "dup".into(),
                body_tokens: Some(10),
                body_lines: 3,
                skill_md_sha256: Some("abc".into()),
                usage_coverage: UsageCoverage::Unavailable,
                call_count: None,
                last_used_ms: None,
                unused_days_elapsed: None,
                issues: vec![AuditIssueKind::DuplicateOrShadow],
                issue_details: vec![
                    r"Shadowed by `C:\Users\private_alice\.gemini\config\skills\dup` (FirstWins)"
                        .into(),
                ],
                observation_row_id: None,
            }],
            global_instructions: Vec::new(),
            warnings: vec![AuditWarning {
                source: r"C:\Users\private_alice\.claude\skills".into(),
                code: "root_read_failed".into(),
                message: r"Failed to read C:\Users\private_alice\.claude\skills: denied".into(),
            }],
        };

        let snapshot = build_audit_snapshot(&report, home, "skillport-cli", true);
        let serialized = serde_json::to_string(&snapshot).unwrap();
        assert!(
            !serialized.contains("private_alice"),
            "home dir leaked in redacted snapshot JSON: {serialized}"
        );
        assert!(snapshot.skills[0].issue_details[0].contains("~/.gemini/config/skills/dup"));
        assert!(snapshot.warnings[0]
            .message
            .contains("~/.claude/skills: denied"));
    }
}
