//! Read-only host configuration and plugin root discovery for Skill Audit
//! (TKR-06, TKR-09, TKR-13).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use thiserror::Error;

use super::types::AuditWarning;

#[derive(Debug, Error)]
enum TomlParseError {
    #[error("Invalid TOML string literal: {0}")]
    InvalidStringLiteral(String),
    #[error("Malformed TOML array table header at line {0}")]
    MalformedArrayTableHeader(usize),
    #[error("Malformed TOML table header at line {0}")]
    MalformedTableHeader(usize),
    #[error("Expected `key = value` in TOML at line {0}")]
    ExpectedKeyValue(usize),
}

#[derive(Debug, Default, Clone)]
pub(crate) struct HostOverrides {
    pub claude_skill_overrides: HashMap<String, String>,
    pub claude_enabled_plugins: Vec<String>,
    pub codex_disabled_paths: HashSet<String>,
    pub codex_disabled_names: HashSet<String>,
    pub codex_plugin_states: HashMap<String, bool>,
    pub codex_plugins_section_present: bool,
}

#[derive(Debug, Default, Deserialize)]
struct ClaudeSettingsRaw {
    #[serde(default, rename = "skillOverrides")]
    skill_overrides: HashMap<String, serde_json::Value>,
    #[serde(default, rename = "enabledPlugins")]
    enabled_plugins: HashMap<String, bool>,
}

#[derive(Debug, Default, Deserialize)]
struct ClaudeInstalledPluginsRaw {
    #[serde(default)]
    plugins: HashMap<String, Vec<ClaudePluginInstallRaw>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct ClaudePluginInstallRaw {
    #[serde(default)]
    scope: Option<String>,
    #[serde(rename = "installPath")]
    install_path: String,
    #[serde(default, rename = "installedAt")]
    installed_at: Option<String>,
    #[serde(default, rename = "lastUpdated")]
    last_updated: Option<String>,
}

pub(crate) fn normalize_identity(value: &str) -> String {
    value.trim().to_lowercase()
}

pub(crate) fn normalize_path_key(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let stripped = raw
        .strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\{rest}"))
        .or_else(|| raw.strip_prefix(r"\\?\").map(str::to_string))
        .unwrap_or_else(|| raw.into_owned());
    let slashes = stripped.replace('\\', "/");
    let trimmed = if slashes.len() > 1 && !slashes.ends_with(":/") {
        slashes.trim_end_matches('/').to_string()
    } else {
        slashes
    };
    #[cfg(windows)]
    {
        trimmed.to_lowercase()
    }
    #[cfg(not(windows))]
    {
        trimmed
    }
}

pub(crate) fn expand_home_path(raw: &str, home: &Path) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix(r"~\"))
    {
        return home.join(rest);
    }
    PathBuf::from(trimmed)
}

pub(crate) fn load_host_overrides(home: &Path, warnings: &mut Vec<AuditWarning>) -> HostOverrides {
    let mut out = HostOverrides::default();
    load_claude_settings(home, &mut out, warnings);
    load_codex_config(home, &mut out, warnings);
    out
}

fn load_claude_settings(home: &Path, out: &mut HostOverrides, warnings: &mut Vec<AuditWarning>) {
    let path = home.join(".claude").join("settings.json");
    if !path.exists() {
        return;
    }
    let content = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(err) => {
            warnings.push(AuditWarning {
                source: ".claude/settings.json".to_string(),
                code: "config_read_failed".to_string(),
                message: format!("Failed to read Claude settings.json: {err}"),
            });
            return;
        }
    };
    let parsed: ClaudeSettingsRaw = match serde_json::from_str(&content) {
        Ok(v) => v,
        Err(err) => {
            warnings.push(AuditWarning {
                source: ".claude/settings.json".to_string(),
                code: "config_parse_failed".to_string(),
                message: format!("Failed to parse Claude settings.json: {err}"),
            });
            return;
        }
    };
    for (k, v) in parsed.skill_overrides {
        if let Some(mode) = v.as_str() {
            out.claude_skill_overrides
                .insert(normalize_identity(&k), mode.trim().to_lowercase());
        }
    }
    let mut enabled: Vec<String> = parsed
        .enabled_plugins
        .into_iter()
        .filter_map(|(k, v)| v.then_some(k))
        .collect();
    enabled.sort();
    out.claude_enabled_plugins = enabled;
}

fn load_codex_config(home: &Path, out: &mut HostOverrides, warnings: &mut Vec<AuditWarning>) {
    let path = home.join(".codex").join("config.toml");
    if !path.exists() {
        return;
    }
    let content = match std::fs::read_to_string(&path) {
        Ok(c) => c,
        Err(err) => {
            warnings.push(AuditWarning {
                source: ".codex/config.toml".to_string(),
                code: "config_read_failed".to_string(),
                message: format!("Failed to read Codex config.toml: {err}"),
            });
            return;
        }
    };
    if let Err(err) = parse_codex_config_toml(&content, home, out) {
        warnings.push(AuditWarning {
            source: ".codex/config.toml".to_string(),
            code: "config_parse_failed".to_string(),
            message: err.to_string(),
        });
    }
}

#[derive(Debug, Default)]
struct PendingSkillCfg {
    path: Option<String>,
    name: Option<String>,
    enabled: Option<bool>,
}

fn flush_skill_cfg(cfg: &mut PendingSkillCfg, home: &Path, out: &mut HostOverrides) {
    if cfg.enabled == Some(false) {
        if let Some(p) = cfg.path.as_deref() {
            let expanded = expand_home_path(p, home);
            let resolved = std::fs::canonicalize(&expanded).unwrap_or(expanded);
            out.codex_disabled_paths
                .insert(normalize_path_key(&resolved));
        }
        if let Some(n) = cfg.name.as_deref() {
            out.codex_disabled_names.insert(normalize_identity(n));
        }
    }
    *cfg = PendingSkillCfg::default();
}

enum TomlSection {
    Root,
    SkillsConfig,
    PluginsRoot,
    PluginEntry(String),
    Other,
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '#' => return &line[..idx],
                _ => {}
            }
        }
    }
    line
}

fn parse_toml_string(raw: &str) -> Result<String, TomlParseError> {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return Ok(inner.replace(r#"\""#, "\"").replace(r"\\", r"\"));
    }
    if let Some(inner) = trimmed
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
    {
        return Ok(inner.to_string());
    }
    Err(TomlParseError::InvalidStringLiteral(trimmed.to_string()))
}

fn parse_toml_key_segment(raw: &str) -> String {
    let trimmed = raw.trim();
    parse_toml_string(trimmed).unwrap_or_else(|_| trimmed.to_string())
}

fn parse_codex_config_toml(
    content: &str,
    home: &Path,
    out: &mut HostOverrides,
) -> Result<(), TomlParseError> {
    let mut section = TomlSection::Root;
    let mut pending_skill = PendingSkillCfg::default();

    for (line_idx, raw_line) in content.lines().enumerate() {
        let line_no = line_idx + 1;
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("[[") {
            if !line.ends_with("]]") {
                return Err(TomlParseError::MalformedArrayTableHeader(line_no));
            }
            flush_skill_cfg(&mut pending_skill, home, out);
            let name = line[2..line.len() - 2].trim();
            section = if name == "skills.config" {
                TomlSection::SkillsConfig
            } else {
                TomlSection::Other
            };
            continue;
        }
        if line.starts_with('[') {
            if !line.ends_with(']') {
                return Err(TomlParseError::MalformedTableHeader(line_no));
            }
            flush_skill_cfg(&mut pending_skill, home, out);
            let header = line[1..line.len() - 1].trim();
            if header == "plugins" {
                out.codex_plugins_section_present = true;
                section = TomlSection::PluginsRoot;
            } else if let Some(rest) = header.strip_prefix("plugins.") {
                out.codex_plugins_section_present = true;
                section = TomlSection::PluginEntry(parse_toml_key_segment(rest));
            } else {
                section = TomlSection::Other;
            }
            continue;
        }

        let Some((lhs, rhs)) = line.split_once('=') else {
            return Err(TomlParseError::ExpectedKeyValue(line_no));
        };
        let key = parse_toml_key_segment(lhs);
        let val = rhs.trim();

        match &section {
            TomlSection::SkillsConfig => match key.as_str() {
                "enabled" => pending_skill.enabled = parse_bool_literal(val),
                "path" => pending_skill.path = Some(parse_toml_string(val)?),
                "name" => pending_skill.name = Some(parse_toml_string(val)?),
                _ => {}
            },
            TomlSection::PluginsRoot => {
                if let Some(enabled) = parse_bool_literal(val) {
                    out.codex_plugin_states.insert(key, enabled);
                } else if val.starts_with('{') && val.ends_with('}') {
                    let inner = &val[1..val.len() - 1];
                    for pair in inner.split(',') {
                        if let Some((ik, iv)) = pair.split_once('=') {
                            if ik.trim() == "enabled" {
                                if let Some(enabled) = parse_bool_literal(iv.trim()) {
                                    out.codex_plugin_states.insert(key.clone(), enabled);
                                }
                            }
                        }
                    }
                }
            }
            TomlSection::PluginEntry(plugin_name) => {
                if key == "enabled" {
                    if let Some(enabled) = parse_bool_literal(val) {
                        out.codex_plugin_states.insert(plugin_name.clone(), enabled);
                    }
                }
            }
            TomlSection::Root | TomlSection::Other => {}
        }
    }

    flush_skill_cfg(&mut pending_skill, home, out);
    Ok(())
}

fn parse_bool_literal(val: &str) -> Option<bool> {
    match val.trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

pub(crate) fn read_codex_openai_yaml_implicit(
    skill_dir: &Path,
    warnings: &mut Vec<AuditWarning>,
) -> Option<bool> {
    let yaml_path = skill_dir.join("agents").join("openai.yaml");
    if !yaml_path.is_file() {
        return None;
    }
    let text = match std::fs::read_to_string(&yaml_path) {
        Ok(t) => t,
        Err(err) => {
            warnings.push(AuditWarning {
                source: "agents/openai.yaml".to_string(),
                code: "openai_yaml_read_failed".to_string(),
                message: format!("Failed to read openai.yaml: {err}"),
            });
            return None;
        }
    };
    let doc: serde_norway::Value = match serde_norway::from_str(&text) {
        Ok(v) => v,
        Err(err) => {
            warnings.push(AuditWarning {
                source: "agents/openai.yaml".to_string(),
                code: "openai_yaml_parse_failed".to_string(),
                message: format!("Failed to parse openai.yaml: {err}"),
            });
            return None;
        }
    };
    doc.get("policy")
        .and_then(|p| p.get("allow_implicit_invocation"))
        .or_else(|| doc.get("allow_implicit_invocation"))
        .and_then(serde_norway::Value::as_bool)
}

pub(crate) fn discover_claude_plugin_roots(
    home: &Path,
    overrides: &HostOverrides,
    warnings: &mut Vec<AuditWarning>,
) -> Vec<PathBuf> {
    if overrides.claude_enabled_plugins.is_empty() {
        return Vec::new();
    }
    let installed_path = home
        .join(".claude")
        .join("plugins")
        .join("installed_plugins.json");
    if !installed_path.exists() {
        return Vec::new();
    }
    let content = match std::fs::read_to_string(&installed_path) {
        Ok(c) => c,
        Err(err) => {
            warnings.push(AuditWarning {
                source: ".claude/plugins/installed_plugins.json".to_string(),
                code: "plugin_manifest_read_failed".to_string(),
                message: format!("Failed to read installed_plugins.json: {err}"),
            });
            return Vec::new();
        }
    };
    let installed: ClaudeInstalledPluginsRaw = match serde_json::from_str(&content) {
        Ok(v) => v,
        Err(err) => {
            warnings.push(AuditWarning {
                source: ".claude/plugins/installed_plugins.json".to_string(),
                code: "plugin_manifest_parse_failed".to_string(),
                message: format!("Failed to parse installed_plugins.json: {err}"),
            });
            return Vec::new();
        }
    };

    let mut seen = HashSet::new();
    let mut roots = Vec::new();
    for plugin_id in &overrides.claude_enabled_plugins {
        let Some(installs) = installed.plugins.get(plugin_id) else {
            continue;
        };
        let prefer_user = installs.iter().any(|i| i.scope.as_deref() == Some("user"));
        let selected = installs
            .iter()
            .filter(|i| !prefer_user || i.scope.as_deref() == Some("user"))
            .max_by(|a, b| {
                let ak = a
                    .last_updated
                    .as_deref()
                    .or(a.installed_at.as_deref())
                    .unwrap_or("");
                let bk = b
                    .last_updated
                    .as_deref()
                    .or(b.installed_at.as_deref())
                    .unwrap_or("");
                ak.cmp(bk).then_with(|| a.install_path.cmp(&b.install_path))
            });
        let Some(install) = selected else {
            continue;
        };
        let root = PathBuf::from(&install.install_path);
        for candidate in [root.join("skills"), root.join(".claude").join("skills")] {
            if candidate.is_dir() && seen.insert(normalize_path_key(&candidate)) {
                roots.push(candidate);
            }
        }
    }
    roots
}

fn parse_version_key(version: &str) -> (Vec<u64>, String) {
    let trimmed = version.trim().trim_start_matches(['v', 'V']);
    let numeric: Vec<u64> = trimmed
        .split(['.', '-', '+'])
        .map_while(|seg| seg.parse::<u64>().ok())
        .collect();
    (numeric, trimmed.to_string())
}

#[derive(Debug, Clone)]
struct CodexPluginCandidate {
    plugin_name: String,
    version_label: String,
    skills_dir: PathBuf,
}

fn walk_codex_plugin_cache(
    cache_root: &Path,
    current: &Path,
    depth: usize,
    out: &mut Vec<CodexPluginCandidate>,
    warnings: &mut Vec<AuditWarning>,
) {
    if depth > 6 {
        return;
    }
    let entries = match std::fs::read_dir(current) {
        Ok(it) => it,
        Err(err) => {
            warnings.push(AuditWarning {
                source: ".codex/plugins/cache".to_string(),
                code: "plugin_dir_read_failed".to_string(),
                message: format!("Failed to read Codex plugin cache directory: {err}"),
            });
            return;
        }
    };
    let mut subdirs = Vec::new();
    for entry_res in entries {
        let entry = match entry_res {
            Ok(e) => e,
            Err(err) => {
                warnings.push(AuditWarning {
                    source: ".codex/plugins/cache".to_string(),
                    code: "plugin_entry_read_failed".to_string(),
                    message: format!("Failed to read Codex plugin cache entry: {err}"),
                });
                continue;
            }
        };
        let ft = match entry.file_type() {
            Ok(ft) => ft,
            Err(err) => {
                warnings.push(AuditWarning {
                    source: ".codex/plugins/cache".to_string(),
                    code: "plugin_entry_meta_failed".to_string(),
                    message: format!("Failed to inspect Codex plugin cache entry: {err}"),
                });
                continue;
            }
        };
        if !ft.is_dir() || ft.is_symlink() {
            continue;
        }
        let path = entry.path();
        if path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("skills"))
        {
            if let Some(cand) = extract_codex_plugin_candidate(cache_root, &path) {
                out.push(cand);
            }
            continue;
        }
        subdirs.push(path);
    }
    subdirs.sort();
    for sub in subdirs {
        walk_codex_plugin_cache(cache_root, &sub, depth + 1, out, warnings);
    }
}

fn extract_codex_plugin_candidate(
    cache_root: &Path,
    skills_dir: &Path,
) -> Option<CodexPluginCandidate> {
    let rel = skills_dir.strip_prefix(cache_root).ok()?;
    let mut trimmed: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if trimmed
        .last()
        .is_some_and(|s| s.eq_ignore_ascii_case("skills"))
    {
        trimmed.pop();
    }
    if trimmed
        .last()
        .is_some_and(|s| s.eq_ignore_ascii_case(".codex"))
    {
        trimmed.pop();
    }
    let (plugin_name, version_label) = match trimmed.as_slice() {
        [.., plugin, version] => (plugin.clone(), version.clone()),
        [plugin] => (plugin.clone(), String::new()),
        [] => return None,
    };
    Some(CodexPluginCandidate {
        plugin_name,
        version_label,
        skills_dir: skills_dir.to_path_buf(),
    })
}

pub(crate) fn discover_codex_plugin_roots(
    home: &Path,
    overrides: &HostOverrides,
    warnings: &mut Vec<AuditWarning>,
) -> Vec<PathBuf> {
    let cache_root = home.join(".codex").join("plugins").join("cache");
    if !cache_root.exists() {
        return Vec::new();
    }
    let mut candidates = Vec::new();
    walk_codex_plugin_cache(&cache_root, &cache_root, 0, &mut candidates, warnings);

    let mut by_plugin: BTreeMap<String, Vec<CodexPluginCandidate>> = BTreeMap::new();
    for cand in candidates {
        let enabled = if overrides.codex_plugins_section_present {
            overrides
                .codex_plugin_states
                .get(&cand.plugin_name)
                .copied()
                .unwrap_or(false)
        } else {
            true
        };
        if enabled {
            by_plugin
                .entry(cand.plugin_name.clone())
                .or_default()
                .push(cand);
        }
    }

    let mut roots = Vec::new();
    for (_plugin, group) in by_plugin {
        if let Some(best) = group.into_iter().max_by(|a, b| {
            parse_version_key(&a.version_label)
                .cmp(&parse_version_key(&b.version_label))
                .then_with(|| a.skills_dir.cmp(&b.skills_dir))
        }) {
            roots.push(best.skills_dir);
        }
    }
    roots
}
