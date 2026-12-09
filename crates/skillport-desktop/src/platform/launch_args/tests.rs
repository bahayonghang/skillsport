use skillport_core::services::deep_link::DeepLinkError;

use super::{classify_args, LaunchRequest};

const EXE: &str = r"C:\Users\example\AppData\Local\SkillPort\skillport.exe";
const REPO_URI: &str = "skillport://import?source=https%3A%2F%2Fgithub.com%2FOwner%2FRepo";

fn argv(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

fn imported(request: LaunchRequest) -> String {
    match request {
        LaunchRequest::Import(Ok(intent)) => intent.source,
        other => panic!("expected an accepted import, got {other:?}"),
    }
}

#[test]
fn a_plain_launch_only_activates() {
    assert_eq!(classify_args(&argv(&[EXE])), LaunchRequest::Activate);
    assert_eq!(classify_args(&[]), LaunchRequest::Activate);
    assert_eq!(
        classify_args(&argv(&[EXE, "--data-dir", r"D:\isolated"])),
        LaunchRequest::Activate
    );
}

#[test]
fn the_registry_command_shape_yields_the_normalized_source() {
    // `"exe" "%1"` from HKCU\Software\Classes\skillport\shell\open\command.
    assert_eq!(
        imported(classify_args(&argv(&[EXE, REPO_URI]))),
        "https://github.com/owner/repo"
    );
}

#[test]
fn the_windows_transport_root_slash_is_accepted_at_the_os_boundary() {
    let uri =
        "skillport://import/?source=https%3A%2F%2Fgithub.com%2Fowner%2Frepo%2Ftree%2Fmain%2Fskills";
    assert_eq!(
        imported(classify_args(&argv(&[EXE, uri]))),
        "https://github.com/owner/repo/tree/main/skills"
    );
}

#[test]
fn the_scheme_is_matched_case_insensitively() {
    let uri = "SkillPort://import?source=https%3A%2F%2Fgithub.com%2Fowner%2Frepo";
    assert_eq!(
        imported(classify_args(&argv(&[EXE, uri]))),
        "https://github.com/owner/repo"
    );
}

#[test]
fn shell_flags_before_the_uri_are_ignored() {
    assert_eq!(
        imported(classify_args(&argv(&[
            EXE,
            "--data-dir",
            r"D:\isolated",
            REPO_URI
        ]))),
        "https://github.com/owner/repo"
    );
}

#[test]
fn more_than_one_uri_or_trailing_arguments_fail_closed() {
    assert_eq!(
        classify_args(&argv(&[EXE, REPO_URI, REPO_URI])),
        LaunchRequest::Import(Err(DeepLinkError::UnexpectedImportArguments))
    );
    assert_eq!(
        classify_args(&argv(&[EXE, REPO_URI, "--extra"])),
        LaunchRequest::Import(Err(DeepLinkError::UnexpectedImportArguments))
    );
}

#[test]
fn invalid_uris_are_rejected_with_the_core_error() {
    let cases = [
        (
            "skillport://import?source=http%3A%2F%2Fgithub.com%2Fowner%2Frepo",
            DeepLinkError::SourceNotHttps,
        ),
        (
            "skillport://import?source=https%3A%2F%2Fgitlab.com%2Fowner%2Frepo",
            DeepLinkError::SourceNotGithub,
        ),
        (
            "skillport://import?source=https%3A%2F%2Fgithub.com%2Fowner%2Frepo&token=secret",
            DeepLinkError::SensitiveParameter,
        ),
        (
            "skillport://share?source=https%3A%2F%2Fgithub.com%2Fowner%2Frepo",
            DeepLinkError::UnknownAction,
        ),
        ("skillport://import", DeepLinkError::MissingSource),
        (
            "skillport://import?source=https://github.com/owner/repo",
            DeepLinkError::SourceNotPercentEncoded,
        ),
    ];
    for (uri, expected) in cases {
        assert_eq!(
            classify_args(&argv(&[EXE, uri])),
            LaunchRequest::Import(Err(expected)),
            "uri: {uri}"
        );
    }
}

#[test]
fn an_oversized_uri_is_rejected() {
    let uri = format!(
        "skillport://import?source=https%3A%2F%2Fgithub.com%2Fowner%2F{}",
        "a".repeat(5000)
    );
    assert!(matches!(
        classify_args(&argv(&[EXE, &uri])),
        LaunchRequest::Import(Err(_))
    ));
}

#[test]
fn urls_from_the_platform_are_classified_one_by_one() {
    // macOS `on_open_urls` hands over URLs without an executable path.
    let requests = super::classify_urls(&argv(&[REPO_URI, "https://example.com"]));
    assert_eq!(requests.len(), 2);
    assert_eq!(
        imported(requests[0].clone()),
        "https://github.com/owner/repo"
    );
    assert_eq!(
        requests[1],
        LaunchRequest::Import(Err(DeepLinkError::UnsupportedScheme))
    );
}
