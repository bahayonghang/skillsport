//! The 1.x Settings view-model rules, ported: AI provider settings
//! (`settingsStore.test.ts` AI cases, `aiProviderConfig.ts`) and the SSH /
//! WSL target forms (`settingsViewModel.ts`, `remoteTargetsSettingsLayout.ts`).

use std::collections::HashMap;

use skillport_core::targets::{SshAuthMethod, TargetCredentialStatus, TargetKind, TargetSummary};

use super::ai::{self, AiForm, Protocol, Region, TagPacing};
use super::targets::{credential_status, ssh_address, SshForm, WslForm};

fn values(pairs: &[(&str, &str)]) -> HashMap<String, Option<String>> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), Some(v.to_string())))
        .collect()
}

fn find<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

// ── AI provider ─────────────────────────────────────────────────────

#[test]
fn ai_settings_prefer_provider_scoped_values_over_legacy_keys() {
    let stored = values(&[
        ("ai_provider", "glm"),
        ("ai_region", "cn"),
        ("ai_model", "legacy-model"),
        ("ai_api_url", "https://legacy.example.com/v1/messages"),
        ("ai_model__glm", "glm-5"),
        ("ai_protocol__glm", "anthropic"),
        ("ai_tag_concurrency", "2"),
        ("ai_tag_interval_ms", "5000"),
        ("ai_tag_stop_on_rate_limit", "false"),
    ]);
    let form = AiForm::from_values(&stored);
    assert_eq!(form.provider, "glm");
    assert_eq!(form.region, Region::Cn);
    assert_eq!(form.model, "glm-5");
    assert_eq!(form.protocol, Protocol::Anthropic);
    assert_eq!(
        TagPacing::from_values(&stored),
        TagPacing {
            concurrency: 2,
            interval_ms: 5000,
            stop_on_rate_limit: false
        }
    );
    let keys = ai::read_keys();
    for key in [
        "ai_provider",
        "ai_region",
        "ai_model__glm",
        "ai_api_url__custom",
        "ai_protocol__custom",
        "ai_tag_concurrency",
    ] {
        assert!(keys.iter().any(|k| k == key), "{key}");
    }
    assert!(!keys.iter().any(|k| k.contains("api_key")), "no secret key");
}

#[test]
fn nothing_stored_gives_the_claude_defaults() {
    let form = AiForm::from_values(&HashMap::new());
    assert_eq!(form.provider, "claude");
    assert_eq!(form.region, Region::Intl);
    assert_eq!(form.model, "claude-sonnet-4-20250514");
    assert_eq!(form.api_url(), "https://api.anthropic.com/v1/messages");
    assert_eq!(
        TagPacing::from_values(&HashMap::new()),
        TagPacing::default()
    );
}

#[test]
fn switching_provider_restores_its_scoped_settings() {
    let stored = values(&[
        ("ai_model__deepseek", "deepseek-v4-flash"),
        ("ai_region__deepseek", "cn"),
        ("ai_custom_base_url__custom", "https://proxy.example.com/v1"),
        ("ai_protocol__custom", "openai"),
    ]);
    let form = AiForm::for_provider(&stored, "deepseek");
    assert_eq!(
        (
            form.provider.as_str(),
            form.region,
            form.model.as_str(),
            form.protocol
        ),
        ("deepseek", Region::Cn, "deepseek-v4-flash", Protocol::Auto)
    );
    let custom = AiForm::for_provider(&stored, "custom");
    assert_eq!(custom.custom_url, "https://proxy.example.com/v1");
    assert_eq!(custom.protocol, Protocol::OpenAi);
}

#[test]
fn openrouter_is_always_openai_compatible() {
    let form = AiForm::for_provider(&HashMap::new(), "openrouter");
    assert_eq!(form.region, Region::Intl);
    assert_eq!(form.model, "anthropic/claude-sonnet-4.6");
    assert_eq!(form.protocol, Protocol::OpenAi);
    let saved = form.to_values();
    assert_eq!(find(&saved, "ai_provider"), Some("openrouter"));
    assert_eq!(
        find(&saved, "ai_api_url__openrouter"),
        Some("https://openrouter.ai/api/v1/chat/completions")
    );
    assert_eq!(find(&saved, "ai_protocol__openrouter"), Some("openai"));

    let legacy = AiForm::from_values(&values(&[
        ("ai_provider", "openrouter"),
        (
            "ai_api_url__openrouter",
            "https://openrouter.ai/api/v1/messages",
        ),
        ("ai_protocol__openrouter", "anthropic"),
    ]));
    assert_eq!(
        legacy.custom_url,
        "https://openrouter.ai/api/v1/chat/completions"
    );
    assert_eq!(legacy.protocol, Protocol::OpenAi);
}

#[test]
fn a_custom_base_url_is_saved_apart_from_the_resolved_endpoint() {
    let form = AiForm {
        provider: "custom".into(),
        region: Region::Intl,
        model: "custom-model".into(),
        custom_url: "https://proxy.example.com/v1".into(),
        protocol: Protocol::OpenAi,
    };
    let saved = form.to_values();
    assert_eq!(
        find(&saved, "ai_api_url__custom"),
        Some("https://proxy.example.com/v1/chat/completions")
    );
    assert_eq!(
        find(&saved, "ai_custom_base_url__custom"),
        Some("https://proxy.example.com/v1")
    );
    assert_eq!(find(&saved, "ai_protocol__custom"), Some("openai"));
}

#[test]
fn custom_urls_resolve_to_the_protocol_endpoint() {
    let cases = [
        ("", Protocol::OpenAi, ""),
        (
            "https://x.test/v1",
            Protocol::OpenAi,
            "https://x.test/v1/chat/completions",
        ),
        (
            "https://x.test/",
            Protocol::OpenAi,
            "https://x.test/v1/chat/completions",
        ),
        (
            "https://x.test/v1",
            Protocol::Auto,
            "https://x.test/v1/messages",
        ),
        (
            "https://x.test",
            Protocol::Anthropic,
            "https://x.test/v1/messages",
        ),
        (
            "https://x.test/v1/messages/",
            Protocol::OpenAi,
            "https://x.test/v1/messages",
        ),
        (
            "https://x.test/v1/chat/completions",
            Protocol::Anthropic,
            "https://x.test/v1/chat/completions",
        ),
    ];
    for (raw, protocol, expected) in cases {
        assert_eq!(ai::resolve_custom_url(raw, protocol), expected, "{raw}");
    }
}

#[test]
fn key_links_follow_the_region_and_custom_has_none() {
    let glm = ai::provider("glm").unwrap();
    assert_eq!(
        glm.key_url(Region::Cn),
        Some("https://bigmodel.cn/usercenter/proj-mgmt/apikeys")
    );
    assert_eq!(
        glm.key_url(Region::Intl),
        Some("https://z.ai/manage-apikey/apikey-list")
    );
    let claude = ai::provider("claude").unwrap();
    assert_eq!(
        claude.key_url(Region::Cn),
        Some("https://platform.claude.com/settings/keys")
    );
    assert_eq!(ai::provider("custom").unwrap().key_url(Region::Intl), None);
    assert_eq!(ai::normalize_region("kimi", Some("intl")), Region::Cn);
}

// ── Targets ─────────────────────────────────────────────────────────

#[test]
fn only_a_sync_preview_with_at_least_one_change_can_be_applied() {
    use skillport_core::services::local_remote_sync::{
        LocalRemoteSyncItemKind, LocalRemoteSyncItemPreview as Item,
        LocalRemoteSyncItemStatus as Status, LocalRemoteSyncPreview,
    };
    let mut preview = LocalRemoteSyncPreview {
        target_id: "wsl-fixture".into(),
        target_label: "Fixture".into(),
        repo_root: String::new(),
        skills_root: String::new(),
        total_file_count: 0,
        total_byte_count: 0,
        repo: Item {
            id: "repo".into(),
            label: "Fixture".into(),
            kind: LocalRemoteSyncItemKind::Repo,
            local_path: String::new(),
            remote_path: String::new(),
            file_count: 0,
            byte_count: 0,
            local_hash: String::new(),
            remote_hash: None,
            status: Status::Skip,
            error: None,
        },
        skills: Vec::new(),
    };
    assert!(!super::targets::has_changes(&preview));
    preview.skills.push(Item {
        kind: LocalRemoteSyncItemKind::Skill,
        status: Status::Error,
        ..preview.repo.clone()
    });
    assert!(!super::targets::has_changes(&preview));
    preview.skills[0].status = Status::Update;
    assert!(super::targets::has_changes(&preview));
    preview.skills.clear();
    preview.repo.status = Status::Add;
    assert!(super::targets::has_changes(&preview));
}

fn ssh_target() -> TargetSummary {
    TargetSummary {
        id: "ssh-1".into(),
        kind: TargetKind::Ssh,
        label: "Build box".into(),
        host: Some("build.example".into()),
        username: Some("dev".into()),
        port: Some(2222),
        auth_method: Some(SshAuthMethod::Password),
        has_stored_password: Some(true),
        is_active: false,
        ..crate::models::target::local_target()
    }
}

#[test]
fn an_ssh_target_fills_the_form_without_its_password() {
    let form = SshForm::from_target(&ssh_target());
    assert_eq!(form.label, "Build box");
    assert_eq!(form.port, "2222");
    assert_eq!(form.auth, SshAuthMethod::Password);
    assert!(form.password.is_empty());
    assert_eq!(SshForm::default().port, "22");
}

#[test]
fn the_ssh_payload_trims_and_keeps_only_the_chosen_credential() {
    let form = SshForm {
        label: " Box ".into(),
        host: " h ".into(),
        username: " u ".into(),
        port: "".into(),
        auth: SshAuthMethod::Key,
        key_path: " ~/.ssh/id ".into(),
        password: "typed".into(),
    };
    let payload = form.payload(false);
    assert_eq!(
        (payload.label.as_str(), payload.host.as_str(), payload.port),
        ("Box", "h", 22)
    );
    assert_eq!(payload.key_path.as_deref(), Some("~/.ssh/id"));
    assert_eq!(payload.password, None, "key auth sends no password");

    let password = SshForm {
        auth: SshAuthMethod::Password,
        password: String::new(),
        ..form.clone()
    };
    assert_eq!(password.payload(false).password, None, "untouched");
    assert_eq!(password.payload(true).password.as_deref(), Some(""));
    assert_eq!(password.payload(false).key_path, None);
    let typed = SshForm {
        password: "s3cret".into(),
        ..password
    };
    let payload = typed.payload(false);
    assert_eq!(payload.password.as_deref(), Some("s3cret"));
    assert!(!format!("{payload:?} {typed:?}").contains("s3cret"));
}

#[test]
fn an_ssh_form_needs_label_host_user_and_a_valid_port() {
    let complete = SshForm {
        label: "a".into(),
        host: "h".into(),
        username: "u".into(),
        ..SshForm::default()
    };
    assert!(complete.is_complete());
    for port in ["0", "70000", "ssh"] {
        let form = SshForm {
            port: port.into(),
            ..complete.clone()
        };
        assert!(!form.is_complete(), "{port}");
    }
    assert!(!SshForm {
        host: " ".into(),
        ..complete
    }
    .is_complete());
}

#[test]
fn a_wsl_label_defaults_to_the_distribution() {
    let form = WslForm {
        label: " ".into(),
        distribution: " Ubuntu ".into(),
    };
    let request = form.create();
    assert_eq!(
        (request.label.as_str(), request.distribution.as_str()),
        ("Ubuntu", "Ubuntu")
    );
    assert!(!WslForm::default().is_complete());
}

#[test]
fn only_password_ssh_targets_have_a_credential_status() {
    let target = ssh_target();
    assert_eq!(
        credential_status(&target),
        Some(TargetCredentialStatus::Stored)
    );
    let missing = TargetSummary {
        has_stored_password: None,
        ..ssh_target()
    };
    assert_eq!(
        credential_status(&missing),
        Some(TargetCredentialStatus::Missing)
    );
    let key = TargetSummary {
        auth_method: Some(SshAuthMethod::Key),
        ..ssh_target()
    };
    assert_eq!(credential_status(&key), None);
    assert_eq!(ssh_address(&target), "dev@build.example:2222");
}
