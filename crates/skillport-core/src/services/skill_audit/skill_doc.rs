//! SKILL.md inspection and read-only global instruction file scanning.

use std::path::Path;

use crate::services::usage::estimate_static_tokens;

use super::disk::{is_regular_skill_md, sha256_bytes_hex};
use super::host_config::HostOverrides;
use super::parser::{
    count_body_lines, effective_catalog_tokens_for_visibility, effective_description_for_agent,
    estimate_catalog_entry_bytes, parse_frontmatter, resolve_visibility,
    split_frontmatter_and_body,
};
use super::roots::default_global_instruction_specs;
use super::types::{
    AuditGlobalInstruction, AuditIssueKind, AuditWarning, SkillVisibility, HEAVY_BODY_LINES,
    HEAVY_BODY_TOKENS, HEAVY_CATALOG_CHARS, HEAVY_CATALOG_TOKENS, HEAVY_INSTRUCTION_TOKENS,
    MAX_SKILL_MD_BYTES,
};

pub(crate) struct ParsedSkillDoc {
    pub name: String,
    pub description_text: String,
    pub description_chars: usize,
    pub raw_catalog_tokens: Option<i64>,
    pub effective_catalog_tokens: i64,
    pub estimated_catalog_bytes: u64,
    pub body_tokens: Option<i64>,
    pub body_lines: u64,
    pub skill_md_sha256: Option<String>,
    pub visibility: SkillVisibility,
    pub visibility_source: String,
    pub issues: Vec<AuditIssueKind>,
    pub issue_details: Vec<String>,
}

pub(crate) fn inspect_skill_md(
    resolved_dir: &Path,
    entry_path: &Path,
    slug: &str,
    agent_id: &str,
    physical_key: &str,
    host_overrides: &HostOverrides,
    warnings: &mut Vec<AuditWarning>,
) -> ParsedSkillDoc {
    let mut doc = ParsedSkillDoc {
        name: slug.to_string(),
        description_text: String::new(),
        description_chars: 0,
        raw_catalog_tokens: None,
        effective_catalog_tokens: 0,
        estimated_catalog_bytes: 0,
        body_tokens: None,
        body_lines: 0,
        skill_md_sha256: None,
        visibility: SkillVisibility::Automatic,
        visibility_source: "default".to_string(),
        issues: Vec::new(),
        issue_details: Vec::new(),
    };

    let skill_md_path = resolved_dir.join("SKILL.md");
    if !is_regular_skill_md(&skill_md_path) {
        doc.issues.push(AuditIssueKind::BrokenOrLeftover);
        doc.issue_details
            .push("Missing regular SKILL.md in skill directory".to_string());
        return doc;
    }

    let raw_bytes = match std::fs::read(&skill_md_path) {
        Ok(b) => b,
        Err(err) => {
            doc.issues.push(AuditIssueKind::BrokenOrLeftover);
            doc.issue_details
                .push(format!("Unreadable SKILL.md: {err}"));
            warnings.push(AuditWarning {
                source: skill_md_path.to_string_lossy().into_owned(),
                code: "skill_md_read_failed".to_string(),
                message: format!("Failed to read SKILL.md: {err}"),
            });
            return doc;
        }
    };

    if (raw_bytes.len() as u64) > MAX_SKILL_MD_BYTES {
        doc.issues.push(AuditIssueKind::HeavyBody);
        doc.issue_details.push(format!(
            "SKILL.md exceeds {MAX_SKILL_MD_BYTES} bytes read safety cap"
        ));
        return doc;
    }

    doc.skill_md_sha256 = Some(sha256_bytes_hex(&raw_bytes));
    let text = String::from_utf8_lossy(&raw_bytes);
    let (fm_block, body) = split_frontmatter_and_body(&text);
    doc.body_lines = count_body_lines(body);
    doc.body_tokens = Some(estimate_static_tokens(body));

    match fm_block {
        None => {
            doc.issues.push(AuditIssueKind::BrokenOrLeftover);
            doc.issue_details
                .push("SKILL.md missing YAML frontmatter block".to_string());
        }
        Some(fm_raw) => match parse_frontmatter(fm_raw) {
            Err(err) => {
                doc.issues.push(AuditIssueKind::BrokenOrLeftover);
                doc.issue_details.push(err.to_string());
            }
            Ok(parsed) => {
                if let Some(parsed_name) = parsed.name.clone() {
                    doc.name = parsed_name;
                } else {
                    doc.issues.push(AuditIssueKind::BrokenOrLeftover);
                    doc.issue_details
                        .push("SKILL.md frontmatter missing required `name` field".to_string());
                }
                let (vis, vis_src) = resolve_visibility(
                    agent_id,
                    slug,
                    &doc.name,
                    Some(physical_key),
                    resolved_dir,
                    &parsed,
                    host_overrides,
                    warnings,
                );
                doc.visibility = vis;
                doc.visibility_source = vis_src;
                doc.description_text = effective_description_for_agent(agent_id, &parsed);
                doc.description_chars = doc.description_text.chars().count();
                let combined = if doc.description_text.is_empty() {
                    doc.name.clone()
                } else {
                    format!("{} {}", doc.name, doc.description_text)
                };
                let full_tokens = estimate_static_tokens(&combined);
                doc.raw_catalog_tokens = Some(full_tokens);
                doc.effective_catalog_tokens =
                    effective_catalog_tokens_for_visibility(vis, &doc.name, full_tokens);
                doc.estimated_catalog_bytes = estimate_catalog_entry_bytes(
                    agent_id,
                    vis,
                    &doc.name,
                    &doc.description_text,
                    &entry_path.to_string_lossy(),
                );
                if vis == SkillVisibility::Automatic
                    && (full_tokens > HEAVY_CATALOG_TOKENS
                        || doc.description_chars > HEAVY_CATALOG_CHARS)
                {
                    doc.issues.push(AuditIssueKind::HeavyCatalog);
                    doc.issue_details.push(format!(
                        "Always-on frontmatter static estimate ~{full_tokens} tokens ({} chars)",
                        doc.description_chars
                    ));
                }
            }
        },
    }

    if doc.body_lines > HEAVY_BODY_LINES || doc.body_tokens.is_some_and(|t| t > HEAVY_BODY_TOKENS) {
        doc.issues.push(AuditIssueKind::HeavyBody);
        doc.issue_details.push(format!(
            "SKILL.md body is {} lines (~{} static tokens)",
            doc.body_lines,
            doc.body_tokens.unwrap_or(0)
        ));
    }

    doc
}

pub(crate) fn scan_global_instructions(
    home: &Path,
    warnings: &mut Vec<AuditWarning>,
) -> Vec<AuditGlobalInstruction> {
    let mut out = Vec::new();
    for spec in default_global_instruction_specs(home) {
        if !spec.path.is_file() {
            continue;
        }
        match std::fs::read(&spec.path) {
            Ok(raw) => {
                let bytes = raw.len() as u64;
                let cap = raw.len().min(MAX_SKILL_MD_BYTES as usize);
                let text = String::from_utf8_lossy(&raw[..cap]);
                let lines = text.lines().count() as u64;
                let tokens = estimate_static_tokens(&text);
                out.push(AuditGlobalInstruction {
                    agent_id: spec.agent_id.to_string(),
                    label: spec.label.to_string(),
                    path: spec.path.to_string_lossy().into_owned(),
                    bytes,
                    lines,
                    static_tokens_estimate: tokens,
                    heavy_instruction: tokens > HEAVY_INSTRUCTION_TOKENS,
                });
            }
            Err(err) => {
                warnings.push(AuditWarning {
                    source: spec.path.to_string_lossy().into_owned(),
                    code: "instruction_read_failed".to_string(),
                    message: format!("Failed to read global instruction file: {err}"),
                });
            }
        }
    }
    out
}
