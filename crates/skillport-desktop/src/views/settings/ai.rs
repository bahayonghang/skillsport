//! The AI provider catalog and the provider form rules (1.x
//! `data/aiProviders.ts`, `lib/aiProviderConfig.ts`, the AI part of
//! `settingsStore.aiSlice.ts` and `settingsViewModel.ts`).
//!
//! Provider-scoped values are stored as `<name>__<provider>` and fall back to
//! the 1.x unscoped key; the core resolves them the same way
//! (`services::ai_provider::config`). The API key is not part of these
//! settings: it lives in the `SecretStore` behind `set_ai_api_key`.

use crate::i18n::{keys::settings::aiProviders as names, Key};
use std::collections::HashMap;

/// A provider's API region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    Cn,
    Intl,
}

impl Region {
    pub fn id(self) -> &'static str {
        match self {
            Region::Cn => "cn",
            Region::Intl => "intl",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "cn" => Some(Region::Cn),
            "intl" => Some(Region::Intl),
            _ => None,
        }
    }
}

/// The API dialect (`""` lets the URL decide).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Protocol {
    #[default]
    Auto,
    Anthropic,
    OpenAi,
}

impl Protocol {
    pub const ALL: [Protocol; 3] = [Protocol::Auto, Protocol::Anthropic, Protocol::OpenAi];

    pub fn id(self) -> &'static str {
        match self {
            Protocol::Auto => "",
            Protocol::Anthropic => "anthropic",
            Protocol::OpenAi => "openai",
        }
    }

    /// 1.x `normalizeApiProtocol`.
    pub fn from_id(id: &str) -> Self {
        match id {
            "anthropic" => Protocol::Anthropic,
            "openai" => Protocol::OpenAi,
            _ => Protocol::Auto,
        }
    }
}

/// One provider (1.x `AiProvider`).
#[derive(Debug)]
pub struct Provider {
    pub id: &'static str,
    pub name: Key,
    pub regions: &'static [Region],
    pub endpoints: &'static [(Region, &'static str)],
    pub key_urls: &'static [(Region, &'static str)],
    pub default_model: &'static str,
    pub default_protocol: Option<Protocol>,
}

impl Provider {
    pub fn endpoint(&self, region: Region) -> Option<&'static str> {
        lookup(self.endpoints, region)
    }

    /// 1.x `resolveProviderApiKeyUrl`: a single URL serves every region.
    pub fn key_url(&self, region: Region) -> Option<&'static str> {
        match self.key_urls {
            [(_, url)] => Some(url),
            urls => lookup(urls, region),
        }
    }

    pub fn is_custom(&self) -> bool {
        self.id == CUSTOM
    }
}

fn lookup(table: &[(Region, &'static str)], region: Region) -> Option<&'static str> {
    table
        .iter()
        .find(|(r, _)| *r == region)
        .map(|(_, url)| *url)
}

pub const CUSTOM: &str = "custom";
pub const DEFAULT_PROVIDER: &str = "claude";

pub static PROVIDERS: [Provider; 7] = [
    Provider {
        id: "claude",
        name: names::claude,
        regions: &[Region::Intl],
        endpoints: &[(Region::Intl, "https://api.anthropic.com/v1/messages")],
        key_urls: &[(Region::Intl, "https://platform.claude.com/settings/keys")],
        default_model: "claude-sonnet-4-20250514",
        default_protocol: None,
    },
    Provider {
        id: "glm",
        name: names::glm,
        regions: &[Region::Cn, Region::Intl],
        endpoints: &[
            (
                Region::Cn,
                "https://open.bigmodel.cn/api/anthropic/v1/messages",
            ),
            (Region::Intl, "https://api.z.ai/api/anthropic/v1/messages"),
        ],
        key_urls: &[
            (
                Region::Cn,
                "https://bigmodel.cn/usercenter/proj-mgmt/apikeys",
            ),
            (Region::Intl, "https://z.ai/manage-apikey/apikey-list"),
        ],
        default_model: "glm-5",
        default_protocol: None,
    },
    Provider {
        id: "minimax",
        name: names::minimax,
        regions: &[Region::Cn, Region::Intl],
        endpoints: &[
            (Region::Cn, "https://api.minimaxi.com/anthropic/v1/messages"),
            (Region::Intl, "https://api.minimax.io/anthropic/v1/messages"),
        ],
        key_urls: &[
            (
                Region::Cn,
                "https://platform.minimaxi.com/user-center/basic-information/interface-key",
            ),
            (
                Region::Intl,
                "https://platform.minimax.io/user-center/basic-information/interface-key",
            ),
        ],
        default_model: "MiniMax-M2.7",
        default_protocol: None,
    },
    Provider {
        id: "kimi",
        name: names::kimi,
        regions: &[Region::Cn],
        endpoints: &[(Region::Cn, "https://api.moonshot.cn/anthropic/v1/messages")],
        key_urls: &[(Region::Cn, "https://platform.moonshot.cn/console/api-keys")],
        default_model: "kimi-k2.5",
        default_protocol: None,
    },
    Provider {
        id: "deepseek",
        name: names::deepseek,
        regions: &[Region::Cn],
        endpoints: &[(Region::Cn, "https://api.deepseek.com/anthropic/v1/messages")],
        key_urls: &[(Region::Cn, "https://platform.deepseek.com/api_keys")],
        default_model: "deepseek-v4-flash",
        default_protocol: None,
    },
    Provider {
        id: "openrouter",
        name: names::openrouter,
        regions: &[Region::Intl],
        endpoints: &[(
            Region::Intl,
            "https://openrouter.ai/api/v1/chat/completions",
        )],
        key_urls: &[(Region::Intl, "https://openrouter.ai/keys")],
        default_model: "anthropic/claude-sonnet-4.6",
        default_protocol: Some(Protocol::OpenAi),
    },
    Provider {
        id: CUSTOM,
        name: names::custom,
        regions: &[Region::Cn, Region::Intl],
        endpoints: &[],
        key_urls: &[],
        default_model: "",
        default_protocol: None,
    },
];

pub fn provider(id: &str) -> Option<&'static Provider> {
    PROVIDERS.iter().find(|provider| provider.id == id)
}

/// The provider form (1.x `AiSettings` without the key and tag pacing).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiForm {
    pub provider: String,
    pub region: Region,
    pub model: String,
    pub custom_url: String,
    pub protocol: Protocol,
}

impl Default for AiForm {
    fn default() -> Self {
        Self {
            provider: DEFAULT_PROVIDER.to_string(),
            region: Region::Intl,
            model: String::new(),
            custom_url: String::new(),
            protocol: Protocol::Auto,
        }
    }
}

const SCOPED: [&str; 5] = [
    "ai_region",
    "ai_model",
    "ai_api_url",
    "ai_custom_base_url",
    "ai_protocol",
];

pub fn scoped_key(name: &str, provider: &str) -> String {
    format!("{name}__{provider}")
}

/// Every key [`AiForm::from_values`] reads (1.x `AI_SETTING_KEYS` minus the
/// tag pacing keys, which [`TagPacing`] reads).
pub fn read_keys() -> Vec<String> {
    let mut keys = vec!["ai_provider".to_string()];
    keys.extend(["ai_region", "ai_model", "ai_api_url", "ai_protocol"].map(String::from));
    for provider in &PROVIDERS {
        keys.extend(SCOPED.iter().map(|name| scoped_key(name, provider.id)));
    }
    keys.extend(TagPacing::KEYS.map(String::from));
    keys
}

type Values = HashMap<String, Option<String>>;

fn value<'a>(values: &'a Values, key: &str) -> Option<&'a str> {
    values.get(key).and_then(|v| v.as_deref())
}

fn scoped<'a>(values: &'a Values, provider: &str, name: &str) -> Option<&'a str> {
    value(values, &scoped_key(name, provider)).or_else(|| value(values, name))
}

/// 1.x `normalizeProviderRegion`.
pub fn normalize_region(provider_id: &str, raw: Option<&str>) -> Region {
    let fallback = provider(provider_id)
        .and_then(|p| p.regions.first().copied())
        .unwrap_or(Region::Intl);
    match (provider(provider_id), raw.and_then(Region::from_id)) {
        (Some(p), Some(region)) if p.regions.contains(&region) => region,
        _ => fallback,
    }
}

fn normalize_provider_url(provider: &str, value: &str) -> String {
    let trimmed = value.trim().trim_end_matches('/');
    if provider == "openrouter" && trimmed == "https://openrouter.ai/api/v1/messages" {
        return "https://openrouter.ai/api/v1/chat/completions".to_string();
    }
    value.to_string()
}

impl AiForm {
    /// 1.x `normalizeAiSettings`.
    pub fn from_values(values: &Values) -> Self {
        let provider_id = value(values, "ai_provider")
            .filter(|v| !v.is_empty())
            .unwrap_or(DEFAULT_PROVIDER)
            .to_string();
        let meta = provider(&provider_id);
        let region = normalize_region(&provider_id, scoped(values, &provider_id, "ai_region"));
        let custom_url = scoped(values, &provider_id, "ai_custom_base_url")
            .or_else(|| scoped(values, &provider_id, "ai_api_url"))
            .unwrap_or_default();
        let protocol = meta.and_then(|p| p.default_protocol).unwrap_or_else(|| {
            Protocol::from_id(scoped(values, &provider_id, "ai_protocol").unwrap_or_default())
        });
        let model = scoped(values, &provider_id, "ai_model")
            .map(str::to_string)
            .or_else(|| meta.map(|p| p.default_model.to_string()))
            .unwrap_or_default();
        Self {
            custom_url: normalize_provider_url(&provider_id, custom_url),
            provider: provider_id,
            region,
            model,
            protocol,
        }
    }

    /// 1.x `serializeAiSettings` (provider fields only).
    pub fn to_values(&self) -> Vec<(String, String)> {
        let p = self.provider.as_str();
        vec![
            ("ai_provider".to_string(), p.to_string()),
            (scoped_key("ai_region", p), self.region.id().to_string()),
            (scoped_key("ai_model", p), self.model.clone()),
            (scoped_key("ai_api_url", p), self.api_url()),
            (scoped_key("ai_custom_base_url", p), self.custom_url.clone()),
            (scoped_key("ai_protocol", p), self.protocol.id().to_string()),
        ]
    }

    /// 1.x `switchAiProvider`: the stored values scoped to `id` (its
    /// defaults where none are stored).
    pub fn for_provider(values: &Values, id: &str) -> Self {
        let mut values = values.clone();
        values.insert("ai_provider".to_string(), Some(id.to_string()));
        Self::from_values(&values)
    }

    /// 1.x `resolveProviderApiUrl`.
    pub fn api_url(&self) -> String {
        if self.provider == CUSTOM {
            return resolve_custom_url(&self.custom_url, self.protocol);
        }
        provider(&self.provider)
            .and_then(|p| p.endpoint(self.region))
            .unwrap_or_default()
            .to_string()
    }
}

/// 1.x `resolveCustomUrl`: a base URL becomes the messages / chat endpoint.
pub fn resolve_custom_url(raw: &str, protocol: Protocol) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let normalized = trimmed.trim_end_matches('/');
    let lower = normalized.to_lowercase();
    if lower.ends_with("/v1/messages")
        || lower.contains("/anthropic/v1/messages")
        || lower.ends_with("/v1/chat/completions")
    {
        return normalized.to_string();
    }
    let suffix = match (protocol, lower.ends_with("/v1")) {
        (Protocol::OpenAi, true) => "/chat/completions",
        (Protocol::OpenAi, false) => "/v1/chat/completions",
        (_, true) => "/messages",
        (_, false) => "/v1/messages",
    };
    format!("{normalized}{suffix}")
}

/// AI tagging pace (1.x `ai_tag_*`; core policy ranges).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TagPacing {
    pub concurrency: u8,
    pub interval_ms: u32,
    pub stop_on_rate_limit: bool,
}

impl Default for TagPacing {
    fn default() -> Self {
        Self {
            concurrency: 1,
            interval_ms: 4000,
            stop_on_rate_limit: true,
        }
    }
}

impl TagPacing {
    pub const KEYS: [&'static str; 3] = [
        "ai_tag_concurrency",
        "ai_tag_interval_ms",
        "ai_tag_stop_on_rate_limit",
    ];
    pub const CONCURRENCY: [u8; 4] = [1, 2, 4, 8];
    pub const INTERVALS_MS: [u32; 6] = [0, 1000, 2000, 4000, 10_000, 30_000];

    pub fn from_values(values: &Values) -> Self {
        let defaults = Self::default();
        Self {
            concurrency: value(values, Self::KEYS[0])
                .and_then(|v| v.parse().ok())
                .filter(|v| (1..=8).contains(v))
                .unwrap_or(defaults.concurrency),
            interval_ms: value(values, Self::KEYS[1])
                .and_then(|v| v.parse().ok())
                .filter(|v| *v <= 60_000)
                .unwrap_or(defaults.interval_ms),
            stop_on_rate_limit: value(values, Self::KEYS[2])
                .map_or(defaults.stop_on_rate_limit, |v| v != "false" && v != "0"),
        }
    }

    pub fn to_values(self) -> Vec<(String, String)> {
        vec![
            (Self::KEYS[0].to_string(), self.concurrency.to_string()),
            (Self::KEYS[1].to_string(), self.interval_ms.to_string()),
            (
                Self::KEYS[2].to_string(),
                self.stop_on_rate_limit.to_string(),
            ),
        ]
    }
}
