use serde::Deserialize;
use std::collections::BTreeSet;

use super::SettingsError;
use crate::services::skills_cli::{parse_skill_source, SkillSource};

#[cfg(test)]
const SETTING_KEY_FORBIDDEN: &str =
    "setting_key_forbidden: This setting cannot be changed through the generic settings API.";
#[cfg(test)]
const SETTING_VALUE_INVALID: &str = "setting_value_invalid: The setting value is invalid.";
const WINDOW_MATERIAL_KEY: &str = "window_material_v1";
/// 2.0 theme (spec §6.2; 1.1.4 writes `light` / `dark`).
const THEME_V2_KEY: &str = "theme_v2";
/// 2.0 window material (spec D13); replaces `window_material_v1`.
const BACKDROP_KEY: &str = "backdrop";
const SKILLS_CLI_RECENT_SOURCES_KEY: &str = "skills_cli.recent_sources";
const RECENT_SOURCES_MAX_ITEMS: usize = 8;
const RECENT_SOURCES_MAX_SERIALIZED: usize = 16 * 1024;
const RECENT_SOURCES_MAX_ITEM: usize = 2048;

const AI_PROVIDERS: &[&str] = &[
    "claude",
    "glm",
    "minimax",
    "kimi",
    "deepseek",
    "openrouter",
    "custom",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SettingCategory {
    Ai,
    Appearance,
    Font,
    Platform,
    Update,
    SkillsCli,
}

impl SettingCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ai => "ai",
            Self::Appearance => "appearance",
            Self::Font => "font",
            Self::Platform => "platform",
            Self::Update => "update",
            Self::SkillsCli => "skills_cli",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlatformCategoryVisibility {
    coding: bool,
    lobster: bool,
}

pub fn category_for_key(key: &str) -> Option<SettingCategory> {
    match key {
        "platform_category_visibility" => Some(SettingCategory::Platform),
        "central_update_check_mode_v1" => Some(SettingCategory::Update),
        "font_scale_v1" => Some(SettingCategory::Font),
        WINDOW_MATERIAL_KEY | THEME_V2_KEY | BACKDROP_KEY => Some(SettingCategory::Appearance),
        SKILLS_CLI_RECENT_SOURCES_KEY => Some(SettingCategory::SkillsCli),
        "ai_provider"
        | "ai_tag_concurrency"
        | "ai_tag_interval_ms"
        | "ai_tag_stop_on_rate_limit" => Some(SettingCategory::Ai),
        _ if font_key_kind(key).is_some() => Some(SettingCategory::Font),
        _ if provider_scoped_ai_key(key).is_some() => Some(SettingCategory::Ai),
        _ => None,
    }
}

pub fn validate_setting(key: &str, value: &str) -> Result<SettingCategory, SettingsError> {
    let category = category_for_key(key).ok_or(SettingsError::KeyForbidden)?;

    let valid = match key {
        "platform_category_visibility" => validate_platform_visibility(value),
        "central_update_check_mode_v1" => matches!(value, "regular" | "sync"),
        "font_scale_v1" => matches!(value, "0.875" | "1" | "1.125"),
        WINDOW_MATERIAL_KEY => matches!(value, "mica" | "off"),
        THEME_V2_KEY => matches!(value, "system" | "light" | "dark"),
        BACKDROP_KEY => matches!(value, "mica" | "mica_alt" | "solid"),
        "ai_provider" => AI_PROVIDERS.contains(&value),
        "ai_tag_concurrency" => parse_integer_in_range(value, 1, 8),
        "ai_tag_interval_ms" => parse_integer_in_range(value, 0, 60_000),
        "ai_tag_stop_on_rate_limit" => matches!(value, "true" | "false"),
        SKILLS_CLI_RECENT_SOURCES_KEY => validate_recent_sources(value),
        _ => validate_family_value(key, value),
    };

    if valid {
        Ok(category)
    } else {
        Err(SettingsError::ValueInvalid)
    }
}

pub fn setting_audit_details<'a>(
    keys: impl Iterator<Item = &'a str>,
    value_stored: bool,
) -> serde_json::Value {
    let keys = keys.collect::<Vec<_>>();
    let categories = keys
        .iter()
        .filter_map(|key| category_for_key(key))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(SettingCategory::as_str)
        .collect::<Vec<_>>();
    serde_json::json!({
        "categories": categories,
        "keyCount": keys.len(),
        "valueStored": value_stored,
    })
}

fn validate_family_value(key: &str, value: &str) -> bool {
    if let Some(kind) = font_key_kind(key) {
        return match kind {
            FontKeyKind::UiFont | FontKeyKind::Display => {
                matches!(
                    value,
                    "geist" | "jetbrains" | "inter" | "serif" | "system" | "custom"
                )
            }
            FontKeyKind::Body => {
                matches!(value, "jetbrains" | "geist" | "inter" | "system" | "custom")
            }
            FontKeyKind::ChineseFallback => {
                matches!(value, "system" | "sourceHanSerif" | "custom")
            }
            FontKeyKind::Custom => validate_bounded_text(value, 256, true),
        };
    }

    let Some(name) = provider_scoped_ai_key(key) else {
        return false;
    };
    match name {
        "ai_region" => matches!(value, "cn" | "intl"),
        "ai_protocol" => matches!(value, "" | "anthropic" | "openai"),
        "ai_model" => validate_bounded_text(value, 512, true),
        "ai_api_url" | "ai_custom_base_url" => validate_http_url(value),
        _ => false,
    }
}

fn validate_recent_sources(value: &str) -> bool {
    if value.len() > RECENT_SOURCES_MAX_SERIALIZED {
        return false;
    }
    let Ok(items) = serde_json::from_str::<Vec<String>>(value) else {
        return false;
    };
    if items.len() > RECENT_SOURCES_MAX_ITEMS {
        return false;
    }
    let mut seen = BTreeSet::new();
    for item in &items {
        if item.is_empty() || item.len() > RECENT_SOURCES_MAX_ITEM {
            return false;
        }
        if item.trim() != item.as_str() {
            return false;
        }
        if item.chars().any(char::is_control) {
            return false;
        }
        if !seen.insert(item.as_str()) {
            return false;
        }
        if !is_allowed_recent_source(item) {
            return false;
        }
    }
    true
}

fn is_allowed_recent_source(item: &str) -> bool {
    let Ok(source) = parse_skill_source(item) else {
        return false;
    };
    match source {
        SkillSource::WebUrl { url } => reqwest::Url::parse(&url).is_ok_and(|parsed| {
            parsed.username().is_empty()
                && parsed.password().is_none()
                && parsed.query().is_none()
                && parsed.fragment().is_none()
        }),
        SkillSource::Shorthand { .. } | SkillSource::SshUrl { .. } => true,
    }
}

fn validate_platform_visibility(value: &str) -> bool {
    serde_json::from_str::<PlatformCategoryVisibility>(value)
        .is_ok_and(|visibility| visibility.coding || visibility.lobster)
}

fn parse_integer_in_range(value: &str, min: u32, max: u32) -> bool {
    value
        .parse::<u32>()
        .is_ok_and(|parsed| parsed >= min && parsed <= max)
}

fn validate_bounded_text(value: &str, max_len: usize, allow_empty: bool) -> bool {
    (allow_empty || !value.is_empty())
        && value.len() <= max_len
        && !value.chars().any(char::is_control)
}

fn validate_http_url(value: &str) -> bool {
    if value.is_empty() {
        return true;
    }
    if !validate_bounded_text(value, 2_048, false) {
        return false;
    }
    reqwest::Url::parse(value)
        .is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
}

fn provider_scoped_ai_key(key: &str) -> Option<&str> {
    const NAMES: &[&str] = &[
        "ai_region",
        "ai_model",
        "ai_api_url",
        "ai_custom_base_url",
        "ai_protocol",
    ];

    let (name, provider) = key.rsplit_once("__")?;
    (NAMES.contains(&name) && AI_PROVIDERS.contains(&provider)).then_some(name)
}

#[derive(Clone, Copy)]
enum FontKeyKind {
    UiFont,
    Display,
    Body,
    ChineseFallback,
    Custom,
}

fn font_key_kind(key: &str) -> Option<FontKeyKind> {
    match key {
        "ui_font_v3" => return Some(FontKeyKind::UiFont),
        "ui_font_fallback_v3" => return Some(FontKeyKind::ChineseFallback),
        "ui_font_custom_v3" | "ui_font_fallback_custom_v3" => return Some(FontKeyKind::Custom),
        _ => {}
    }
    const SUFFIXES: &[&str] = &["_v1", "_light_v2", "_dark_v2"];
    let base = SUFFIXES
        .iter()
        .find_map(|suffix| key.strip_suffix(suffix))?;
    match base {
        "display_font" => Some(FontKeyKind::Display),
        "body_font" => Some(FontKeyKind::Body),
        "display_chinese_fallback" | "body_chinese_fallback" => Some(FontKeyKind::ChineseFallback),
        "display_font_custom"
        | "body_font_custom"
        | "display_chinese_fallback_custom"
        | "body_chinese_fallback_custom" => Some(FontKeyKind::Custom),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_live_renderer_setting_families() {
        let cases = [
            (
                "platform_category_visibility",
                r#"{"coding":true,"lobster":false}"#,
            ),
            ("central_update_check_mode_v1", "sync"),
            ("ui_font_v3", "system"),
            ("ui_font_v3", "serif"),
            ("ui_font_custom_v3", "Segoe UI"),
            ("ui_font_fallback_v3", "system"),
            ("ui_font_fallback_v3", "sourceHanSerif"),
            ("ui_font_fallback_custom_v3", "Microsoft YaHei"),
            ("display_font_v1", "geist"),
            ("display_font_custom_dark_v2", "Segoe UI"),
            ("body_chinese_fallback_light_v2", "sourceHanSerif"),
            ("font_scale_v1", "1.125"),
            ("window_material_v1", "mica"),
            ("window_material_v1", "off"),
            ("ai_provider", "custom"),
            ("ai_tag_concurrency", "8"),
            ("ai_tag_interval_ms", "60000"),
            ("ai_tag_stop_on_rate_limit", "false"),
            ("ai_region__glm", "cn"),
            ("ai_model__custom", "local-model"),
            ("ai_api_url__custom", "https://example.com/v1/messages"),
            ("ai_custom_base_url__custom", ""),
            ("ai_protocol__custom", "openai"),
            (
                "skills_cli.recent_sources",
                r#"["owner/repo","https://github.com/owner/other"]"#,
            ),
        ];

        for (key, value) in cases {
            assert!(validate_setting(key, value).is_ok(), "{key}");
        }

        for mode in ["v1", "light_v2", "dark_v2"] {
            for (base, value) in [
                ("display_font", "geist"),
                ("display_font_custom", "Segoe UI"),
                ("display_chinese_fallback", "system"),
                ("display_chinese_fallback_custom", "Microsoft YaHei"),
                ("body_font", "jetbrains"),
                ("body_font_custom", "Inter"),
                ("body_chinese_fallback", "sourceHanSerif"),
                ("body_chinese_fallback_custom", "SimSun"),
            ] {
                let key = format!("{base}_{mode}");
                assert!(validate_setting(&key, value).is_ok(), "{key}");
            }
        }

        for provider in AI_PROVIDERS {
            for (name, value) in [
                ("ai_region", "intl"),
                ("ai_model", "model"),
                ("ai_api_url", "https://example.com/v1/messages"),
                ("ai_custom_base_url", ""),
                ("ai_protocol", "anthropic"),
            ] {
                let key = format!("{name}__{provider}");
                assert!(validate_setting(&key, value).is_ok(), "{key}");
            }
        }
    }

    #[test]
    fn rejects_forbidden_domains_and_unknown_keys_without_echoing_input() {
        for key in [
            "ssh_targets_v1",
            "wsl_targets_v1",
            "active_target_id_v1",
            "target_config_quarantine_v1",
            "github_pat",
            "ai_api_key__deepseek",
            "migration_completed_v1",
            "feature_preview_enabled",
            "attacker_key_password=secret",
        ] {
            let error = validate_setting(key, "credential-value")
                .unwrap_err()
                .to_string();
            assert_eq!(error, SETTING_KEY_FORBIDDEN);
            assert!(!error.contains(key));
            assert!(!error.contains("credential-value"));
        }
    }

    #[test]
    fn rejects_invalid_typed_values_without_echoing_input() {
        for (key, value) in [
            ("central_update_check_mode_v1", "always"),
            (
                "platform_category_visibility",
                r#"{"coding":false,"lobster":false}"#,
            ),
            ("font_scale_v1", "9"),
            ("window_material_v1", "acrylic"),
            ("window_material_v1", "Mica"),
            ("display_font_v1", "Comic Sans"),
            ("ui_font_v3", "Comic Sans"),
            ("ui_font_fallback_v3", "unknownFallback"),
            ("ui_font_custom_v3", "Bad\nFont"),
            ("ui_font_fallback_custom_v3", "Bad\tFallback"),
            ("ai_tag_concurrency", "9"),
            ("ai_tag_interval_ms", "-1"),
            ("ai_tag_stop_on_rate_limit", "1"),
            ("ai_protocol__custom", "raw"),
            ("ai_api_url__custom", "file:///secret"),
            ("ai_model__unknown", "model"),
            ("skills_cli.recent_sources", r#"[" owner/repo"]"#),
            (
                "skills_cli.recent_sources",
                r#"["https://user:token@github.com/owner/repo"]"#,
            ),
            (
                "skills_cli.recent_sources",
                r#"["owner/repo","owner/repo"]"#,
            ),
            ("skills_cli.recent_sources", r#"{"source":"owner/repo"}"#),
        ] {
            let error = validate_setting(key, value).unwrap_err().to_string();
            assert!(matches!(
                error.as_str(),
                SETTING_KEY_FORBIDDEN | SETTING_VALUE_INVALID
            ));
            assert!(!error.contains(value));
        }
    }

    #[test]
    fn window_material_audit_reports_appearance_category_only() {
        assert_eq!(
            validate_setting("window_material_v1", "off").ok(),
            Some(SettingCategory::Appearance)
        );
        let details = setting_audit_details(std::iter::once("window_material_v1"), true);
        let serialized = serde_json::to_string(&details).unwrap();
        assert_eq!(details["categories"], serde_json::json!(["appearance"]));
        assert!(!serialized.contains("window_material_v1"));
    }

    #[test]
    fn theme_and_backdrop_v2_accept_only_their_2_0_values() {
        for (key, value) in [
            ("theme_v2", "system"),
            ("theme_v2", "light"),
            ("theme_v2", "dark"),
            ("backdrop", "mica"),
            ("backdrop", "mica_alt"),
            ("backdrop", "solid"),
        ] {
            assert_eq!(
                validate_setting(key, value).ok(),
                Some(SettingCategory::Appearance),
                "{key}={value}"
            );
        }
        for (key, value) in [
            ("theme_v2", "black"),
            ("theme_v2", "glass-dark"),
            ("theme_v2", "Dark"),
            ("backdrop", "off"),
            ("backdrop", "acrylic"),
            ("backdrop", "Mica"),
        ] {
            let error = validate_setting(key, value).unwrap_err().to_string();
            assert_eq!(error, SETTING_VALUE_INVALID, "{key}={value}");
            assert!(!error.contains(value));
        }
    }

    #[test]
    fn skills_cli_recent_sources_audit_redacts_key_and_value() {
        let details = setting_audit_details(std::iter::once("skills_cli.recent_sources"), true);
        let serialized = serde_json::to_string(&details).unwrap();
        assert_eq!(details["categories"], serde_json::json!(["skills_cli"]));
        assert_eq!(details["keyCount"], 1);
        assert_eq!(details["valueStored"], true);
        assert!(!serialized.contains("skills_cli.recent_sources"));
        assert!(!serialized.contains("owner/repo"));
    }

    #[test]
    fn skills_cli_recent_sources_empty_array_and_bounds() {
        assert!(validate_setting("skills_cli.recent_sources", "[]").is_ok());
        let nine = (0..9)
            .map(|index| format!("owner/repo-{index}"))
            .collect::<Vec<_>>();
        let too_many = serde_json::to_string(&nine).unwrap();
        assert!(validate_setting("skills_cli.recent_sources", &too_many).is_err());
        let oversized_item = format!("[\"{}\"]", "a".repeat(2049));
        assert!(validate_setting("skills_cli.recent_sources", &oversized_item).is_err());
        let control = "[\"owner/repo\\nextra\"]";
        let error = validate_setting("skills_cli.recent_sources", control)
            .unwrap_err()
            .to_string();
        assert_eq!(error, SETTING_VALUE_INVALID);
        assert!(!error.contains("owner/repo"));
    }
}
