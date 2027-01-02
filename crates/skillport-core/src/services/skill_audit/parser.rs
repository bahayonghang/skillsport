//! Frontmatter & body splitting, five-state visibility precedence resolution,
//! and deterministic Claude/Codex 8 KB host catalog budget estimation
//! (TKR-06, TKR-10, TKR-11).

use std::path::Path;

use thiserror::Error;

use crate::services::usage::estimate_static_tokens;

use super::host_config::{normalize_identity, read_codex_openai_yaml_implicit, HostOverrides};
use super::types::{
    AuditLinkType, AuditSkillItem, AuditWarning, BudgetTier, SkillVisibility,
    CLAUDE_DESCRIPTION_TRUNCATE_CHARS, CODEX_CATALOG_WRAPPER_BYTES, DANGER_AGENT_AUTO_SKILLS,
    DANGER_AGENT_CATALOG_TOKENS, HEAVY_AGENT_AUTO_SKILLS, HEAVY_AGENT_CATALOG_TOKENS,
    HOST_CATALOG_BYTE_LIMIT,
};

#[derive(Debug, Error)]
pub(crate) enum FrontmatterParseError {
    #[error("Invalid YAML frontmatter: {0}")]
    InvalidYaml(#[from] serde_norway::Error),
    #[error("YAML frontmatter must be a mapping")]
    NotAMapping,
}

#[derive(Debug, Default, Clone)]
pub(crate) struct ParsedFrontmatter {
    pub name: Option<String>,
    pub description: Option<String>,
    pub when_to_use: Option<String>,
    pub disable_model_invocation: Option<bool>,
    pub has_paths: bool,
    pub enabled: Option<bool>,
    pub hide: Option<bool>,
    pub opencode_autoinvoke: Option<bool>,
}

/// Split `SKILL.md` into `(Some(frontmatter), body)` or `(None, body_without_bom)`.
/// Accepts UTF-8 BOM, leading blank lines, CRLF/LF, and EOF without trailing newline.
pub(crate) fn split_frontmatter_and_body(content: &str) -> (Option<&str>, &str) {
    let without_bom = content.strip_prefix('\u{feff}').unwrap_or(content);
    let trimmed_start = without_bom.trim_start();
    let Some(opening_end) = trimmed_start.find('\n') else {
        return (None, without_bom);
    };
    if trimmed_start[..opening_end].trim() != "---" {
        return (None, without_bom);
    }

    let rest = &trimmed_start[opening_end + 1..];
    let mut offset = 0usize;
    for line in rest.split_inclusive('\n') {
        if line.trim() == "---" {
            let fm = &rest[..offset];
            let body = &rest[offset + line.len()..];
            return (Some(fm), body);
        }
        offset += line.len();
    }
    (None, without_bom)
}

/// Count body lines strictly after stripping YAML frontmatter (TKR-11).
pub(crate) fn count_body_lines(body: &str) -> u64 {
    body.lines().count() as u64
}

fn value_as_non_empty_string(val: &serde_norway::Value) -> Option<String> {
    match val {
        serde_norway::Value::String(s) => {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_string())
        }
        serde_norway::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn value_as_bool(val: &serde_norway::Value) -> Option<bool> {
    match val {
        serde_norway::Value::Bool(b) => Some(*b),
        serde_norway::Value::String(s) => match s.trim().to_lowercase().as_str() {
            "true" | "yes" | "on" => Some(true),
            "false" | "no" | "off" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn value_has_non_empty_paths(val: &serde_norway::Value) -> bool {
    match val {
        serde_norway::Value::Sequence(seq) => {
            seq.iter().any(|v| value_as_non_empty_string(v).is_some())
        }
        serde_norway::Value::String(s) => {
            let t = s.trim();
            !t.is_empty() && t != "[]"
        }
        _ => false,
    }
}

pub(crate) fn parse_frontmatter(fm: &str) -> Result<ParsedFrontmatter, FrontmatterParseError> {
    let doc: serde_norway::Value = serde_norway::from_str(fm)?;
    let Some(map) = doc.as_mapping() else {
        return Err(FrontmatterParseError::NotAMapping);
    };

    let get = |key: &str| map.get(serde_norway::Value::String(key.to_string()));

    let name = get("name").and_then(value_as_non_empty_string);
    let description = get("description").and_then(value_as_non_empty_string);
    let when_to_use = get("when_to_use").and_then(value_as_non_empty_string);
    let disable_model_invocation = get("disable-model-invocation")
        .or_else(|| get("disableModelInvocation"))
        .and_then(value_as_bool);
    let has_paths = get("paths").is_some_and(value_has_non_empty_paths);
    let enabled = get("enabled").and_then(value_as_bool);
    let hide = get("hide").and_then(value_as_bool);
    let opencode_autoinvoke = get("metadata")
        .and_then(serde_norway::Value::as_mapping)
        .and_then(|meta| {
            meta.get(serde_norway::Value::String(
                "opencode/autoinvoke".to_string(),
            ))
        })
        .and_then(value_as_bool);

    Ok(ParsedFrontmatter {
        name,
        description,
        when_to_use,
        disable_model_invocation,
        has_paths,
        enabled,
        hide,
        opencode_autoinvoke,
    })
}

/// Resolve five-state visibility by evaluating ALL matching rules and picking
/// the highest precedence:
/// `DisabledByHost > ManualOnly > Conditional > NameOnly > Automatic`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_visibility(
    agent_id: &str,
    slug: &str,
    skill_name: &str,
    physical_key: Option<&str>,
    resolved_dir: &Path,
    fm: &ParsedFrontmatter,
    host_overrides: &HostOverrides,
    warnings: &mut Vec<AuditWarning>,
) -> (SkillVisibility, String) {
    let mut candidates: Vec<(SkillVisibility, String)> = Vec::new();
    let norm_slug = normalize_identity(slug);
    let norm_name = normalize_identity(skill_name);

    // 1. Host config overrides (Claude Code)
    if agent_id == "claude-code" {
        let ov = host_overrides
            .claude_skill_overrides
            .get(&norm_slug)
            .or_else(|| host_overrides.claude_skill_overrides.get(&norm_name));
        if let Some(mode) = ov {
            match mode.as_str() {
                "off" => candidates.push((
                    SkillVisibility::DisabledByHost,
                    "claude:settings.skillOverrides=off".to_string(),
                )),
                "user-invocable-only" => candidates.push((
                    SkillVisibility::ManualOnly,
                    "claude:settings.skillOverrides=user-invocable-only".to_string(),
                )),
                "name-only" => candidates.push((
                    SkillVisibility::NameOnly,
                    "claude:settings.skillOverrides=name-only".to_string(),
                )),
                _ => {}
            }
        }
    }

    // 2. Host config overrides (Codex)
    if agent_id == "codex" {
        let disabled_by_path =
            physical_key.is_some_and(|pk| host_overrides.codex_disabled_paths.contains(pk));
        if disabled_by_path
            || host_overrides.codex_disabled_names.contains(&norm_slug)
            || host_overrides.codex_disabled_names.contains(&norm_name)
        {
            candidates.push((
                SkillVisibility::DisabledByHost,
                "codex:config.toml:enabled=false".to_string(),
            ));
        }
        if read_codex_openai_yaml_implicit(resolved_dir, warnings) == Some(false) {
            candidates.push((
                SkillVisibility::ManualOnly,
                "codex:agents/openai.yaml:allow_implicit_invocation=false".to_string(),
            ));
        }
    }

    // 3. Frontmatter flags (OMP / generic / OpenCode)
    if fm.enabled == Some(false) {
        candidates.push((
            SkillVisibility::DisabledByHost,
            "frontmatter:enabled=false".to_string(),
        ));
    }
    if fm.disable_model_invocation == Some(true) {
        candidates.push((
            SkillVisibility::ManualOnly,
            "frontmatter:disable-model-invocation".to_string(),
        ));
    }
    if fm.hide == Some(true) {
        candidates.push((
            SkillVisibility::ManualOnly,
            "frontmatter:hide=true".to_string(),
        ));
    }
    if agent_id == "opencode" && fm.opencode_autoinvoke == Some(false) {
        candidates.push((
            SkillVisibility::ManualOnly,
            "frontmatter:metadata.opencode/autoinvoke=false".to_string(),
        ));
    }
    if fm.has_paths {
        candidates.push((
            SkillVisibility::Conditional,
            "frontmatter:paths".to_string(),
        ));
    }

    candidates
        .into_iter()
        .max_by_key(|(vis, _)| vis.precedence())
        .unwrap_or_else(|| (SkillVisibility::Automatic, "default".to_string()))
}

pub(crate) fn effective_description_for_agent(agent_id: &str, fm: &ParsedFrontmatter) -> String {
    let desc = fm.description.as_deref().unwrap_or("").trim();
    if agent_id == "claude-code" {
        if let Some(when) = fm
            .when_to_use
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if desc.is_empty() {
                return when.to_string();
            }
            return format!("{desc} {when}");
        }
    }
    desc.to_string()
}

pub(crate) fn truncate_chars(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

pub(crate) fn estimate_catalog_entry_bytes(
    agent_id: &str,
    visibility: SkillVisibility,
    name: &str,
    description: &str,
    path: &str,
) -> u64 {
    match (agent_id, visibility) {
        ("claude-code", SkillVisibility::Automatic) => {
            let trunc = truncate_chars(description, CLAUDE_DESCRIPTION_TRUNCATE_CHARS);
            format!("- {name}: {trunc}\n").len() as u64
        }
        ("claude-code", SkillVisibility::NameOnly) => format!("- {name}\n").len() as u64,
        ("codex", SkillVisibility::Automatic) => {
            format!("- {name}: {description} (file: {path})\n").len() as u64
        }
        ("codex", SkillVisibility::NameOnly) => format!("- {name} (file: {path})\n").len() as u64,
        (_, SkillVisibility::Automatic) => format!("- {name}: {description}\n").len() as u64,
        (_, SkillVisibility::NameOnly) => format!("- {name}\n").len() as u64,
        _ => 0,
    }
}

pub(crate) fn effective_catalog_tokens_for_visibility(
    visibility: SkillVisibility,
    name: &str,
    raw_catalog_tokens: i64,
) -> i64 {
    match visibility {
        SkillVisibility::Automatic => raw_catalog_tokens,
        SkillVisibility::NameOnly => estimate_static_tokens(name),
        SkillVisibility::Conditional
        | SkillVisibility::ManualOnly
        | SkillVisibility::DisabledByHost => 0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AgentBudgetMetrics {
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
}

/// Deterministic per-agent catalog budget, four-group visibility counts, and
/// Claude/Codex 8 KB host truncation cliff calculation (TKR-06, TKR-10).
pub(crate) fn compute_agent_budget_metrics(
    agent_id: &str,
    items: &[&AuditSkillItem],
) -> AgentBudgetMetrics {
    let mut automatic_count = 0usize;
    let mut name_only_count = 0usize;
    let mut manual_or_conditional_count = 0usize;
    let mut disabled_count = 0usize;
    let mut catalog_tokens_estimate = 0i64;
    let mut body_tokens_sum_estimate = 0i64;
    let mut logical_disk_bytes = 0u64;

    let mut active_catalog_items: Vec<&AuditSkillItem> = Vec::new();

    for item in items {
        logical_disk_bytes = logical_disk_bytes.saturating_add(item.disk_bytes);
        body_tokens_sum_estimate += item.body_tokens.unwrap_or(0);

        let is_broken = matches!(
            item.link_type,
            AuditLinkType::BrokenLink | AuditLinkType::UnreadableEntry
        );
        if is_broken || item.shadowed_by.is_some() {
            continue;
        }

        match item.visibility {
            SkillVisibility::Automatic => {
                automatic_count += 1;
                catalog_tokens_estimate += item.effective_catalog_tokens;
                active_catalog_items.push(item);
            }
            SkillVisibility::NameOnly => {
                name_only_count += 1;
                catalog_tokens_estimate += item.effective_catalog_tokens;
                active_catalog_items.push(item);
            }
            SkillVisibility::ManualOnly | SkillVisibility::Conditional => {
                manual_or_conditional_count += 1;
            }
            SkillVisibility::DisabledByHost => {
                disabled_count += 1;
            }
        }
    }

    // Deterministic sort: normalized name ASC, tie-break mount_key ASC (TKR-10)
    active_catalog_items.sort_by(|a, b| {
        a.normalized_name
            .cmp(&b.normalized_name)
            .then_with(|| a.mount_key.cmp(&b.mount_key))
    });

    let host_catalog_byte_limit = match agent_id {
        "claude-code" | "codex" => Some(HOST_CATALOG_BYTE_LIMIT),
        _ => None,
    };
    let wrapper_bytes = if agent_id == "codex" && !active_catalog_items.is_empty() {
        CODEX_CATALOG_WRAPPER_BYTES
    } else {
        0
    };

    let mut total_bytes = wrapper_bytes;
    let mut running_bytes = wrapper_bytes;
    let mut included = 0usize;
    let mut truncated = false;

    for item in &active_catalog_items {
        let entry_bytes = estimate_catalog_entry_bytes(
            agent_id,
            item.visibility,
            &item.name,
            &item.description_text,
            &item.path,
        );
        total_bytes = total_bytes.saturating_add(entry_bytes);
        if let Some(limit) = host_catalog_byte_limit {
            if !truncated {
                if running_bytes.saturating_add(entry_bytes) <= limit {
                    running_bytes = running_bytes.saturating_add(entry_bytes);
                    included += 1;
                } else {
                    truncated = true;
                }
            }
        }
    }

    let host_truncation_risk = host_catalog_byte_limit.is_some_and(|limit| total_bytes > limit);
    let included_count = host_catalog_byte_limit.map(|_| included);

    let budget_tier = if catalog_tokens_estimate >= DANGER_AGENT_CATALOG_TOKENS
        || automatic_count >= DANGER_AGENT_AUTO_SKILLS
        || host_truncation_risk
    {
        BudgetTier::Danger
    } else if catalog_tokens_estimate > HEAVY_AGENT_CATALOG_TOKENS
        || automatic_count > HEAVY_AGENT_AUTO_SKILLS
    {
        BudgetTier::Warning
    } else {
        BudgetTier::Ok
    };

    AgentBudgetMetrics {
        automatic_count,
        name_only_count,
        manual_or_conditional_count,
        disabled_count,
        catalog_tokens_estimate,
        estimated_catalog_bytes: total_bytes,
        host_catalog_byte_limit,
        included_count,
        host_truncation_risk,
        budget_tier,
        body_tokens_sum_estimate,
        logical_disk_bytes,
    }
}
