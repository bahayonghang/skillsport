use super::*;

#[tokio::test]
async fn manual_check_on_unsigned_windows_still_shows_release_and_key_problem() {
    let mut updater = local_server(|repo| {
        let feed = local_release(repo, WRAPPED_SIGNATURE);
        vec![format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{feed}",
            feed.len()
        )
        .into_bytes()]
    });
    updater.key = None;
    assert!(!automatic(updater.windows, updater.key.as_deref()));
    let release = updater.check().await.unwrap().unwrap();
    assert_eq!(release.version, "2.10.0");
    assert_eq!(release.delivery, Delivery::MissingKey);
    updater.key = Some(WRAPPED_PUBLIC_KEY.into());
    assert!(automatic(updater.windows, updater.key.as_deref()));
    updater.windows = false;
    updater.key = None;
    assert!(automatic(updater.windows, updater.key.as_deref()));
}

#[cfg(windows)]
mod nsis;

#[tokio::test]
async fn untrusted_download_never_stages_an_installer_even_without_content_length() {
    let updater = serve(vec![
        b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nTest".to_vec()
    ]);
    let release = parse_release(
        &local_release(&updater.repo, WRAPPED_SIGNATURE),
        "2.0.0",
        true,
        &updater.repo,
    )
    .unwrap()
    .unwrap();
    let stage = tempfile::tempdir().unwrap();
    let mut progress = Vec::new();
    let result = updater
        .install(&release, stage.path(), |value| progress.push(value))
        .await;
    assert!(matches!(result, Err(UpdateError::Signature)));
    assert_eq!(
        progress.last(),
        Some(&Progress {
            downloaded: 4,
            total: None
        })
    );
    assert_eq!(stage.path().read_dir().unwrap().count(), 0);
}

fn local_release(repo: &str, signature: &str) -> String {
    serde_json::json!({
        "version": "2.10.0",
        "platforms": {"windows-x86_64-nsis": {
            "url": URL.replace(REPO_URL, repo),
            "signature": signature
        }}
    })
    .to_string()
}

#[tokio::test]
async fn interrupted_download_does_not_reach_verification() {
    let updater = serve(vec![
        b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\n\r\ntest".to_vec()
    ]);
    let release = parse_release(
        &local_release(&updater.repo, WRAPPED_SIGNATURE),
        "2.0.0",
        true,
        &updater.repo,
    )
    .unwrap()
    .unwrap();
    let mut progress = Vec::new();
    let result = updater
        .download(&release, |value| progress.push(value))
        .await;
    assert!(matches!(result, Err(UpdateError::Interrupted)));
    assert_eq!(
        progress.last(),
        Some(&Progress {
            downloaded: 4,
            total: Some(20)
        })
    );
}

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;

fn serve(responses: Vec<Vec<u8>>) -> Updater {
    local_server(|_| responses)
}

fn local_server(responses: impl FnOnce(&str) -> Vec<Vec<u8>>) -> Updater {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let repo = format!("http://{}", listener.local_addr().unwrap());
    let responses = responses(&repo);
    std::thread::spawn(move || {
        for response in responses {
            let (mut socket, _) = listener.accept().unwrap();
            for line in BufReader::new(&socket).lines() {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            socket.write_all(&response).unwrap();
        }
    });
    Updater {
        client: reqwest::Client::builder().no_proxy().build().unwrap(),
        repo,
        windows: true,
        key: Some(WRAPPED_PUBLIC_KEY.into()),
    }
}

#[tokio::test]
async fn offline_check_reports_network_failure_instead_of_current() {
    let updater = serve(vec![
        b"HTTP/1.1 503 Unavailable\r\nContent-Length: 0\r\n\r\n".to_vec(),
    ]);
    assert_eq!(updater.check().await, Err(UpdateError::Network));
}

// Public 1.x verifier interoperability sample for the four bytes "test".
const WRAPPED_SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIG1pbmlzaWduIHNlY3JldCBrZXkKUldRZjZMUkNHQTlpNTlTTE9GeHo2Tnh2QVNYREplUnR1Wnlrd1FlcGJERUd0ODdpZzFCTnBXYVZXdU5ybTczWWlJaUpicTcxV2krZFA5ZUtMOE9DMzUxdndJYXNTU2JYeHdBPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNTU1Nzc5OTY2CWZpbGU6dGVzdApRdEtNWFd5WWN3ZHBaQWxQRjd0RTJFTkprUmQxdWp2S2psajFtOVJ0SFRCblpQYTVXS1U1dVdSczVHb1A1TS9WcUU4MVFGdU1LSTVrL1NmTlFVYU9BQT09";
const WRAPPED_PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXkgRTc2MjBGMTg0MkI0RTgxRgpSV1FmNkxSQ0dBOWk1M21sWWVjTzRJelQ1MVRHUHB2V3VjTlNDaDFDQk0wUVRhTG43M1k3R0ZPMw==";

#[test]
fn wrapped_minisign_rejects_changed_installers_signatures_and_unconfigured_keys() {
    let verify =
        |key, signature, bytes: &[u8]| verify_installer(key, signature, bytes.to_vec()).map(|_| ());
    assert_eq!(
        verify(Some(WRAPPED_PUBLIC_KEY), WRAPPED_SIGNATURE, b"test"),
        Ok(())
    );
    assert_eq!(
        verify(Some(WRAPPED_PUBLIC_KEY), WRAPPED_SIGNATURE, b"Test"),
        Err(UpdateError::Signature)
    );
    assert_eq!(
        verify(Some(WRAPPED_PUBLIC_KEY), "broken", b"test"),
        Err(UpdateError::Signature)
    );
    for key in [None, Some("invalid")] {
        assert_eq!(
            verify(key, WRAPPED_SIGNATURE, b"test"),
            Err(UpdateError::PublicKey)
        );
    }
}

#[test]
fn windows_pins_the_unsigned_asset_url_to_the_advertised_release() {
    for url in [
        URL.replace("https:", "http:"),
        URL.replace("github.com", "example.invalid"),
        URL.replace("v2.10.0", "v1.1.4"),
        URL.replace("nsis.exe", "other.exe"),
    ] {
        let feed = serde_json::json!({
            "version": "2.10.0",
            "platforms": {"windows-x86_64-nsis": {"url": url, "signature": "wrapped"}}
        });
        assert_eq!(
            parse_release(&feed.to_string(), "2.0.0", true, REPO_URL),
            Err(UpdateError::Metadata)
        );
        let unix = parse_release(&feed.to_string(), "2.0.0", false, REPO_URL)
            .unwrap()
            .unwrap();
        assert_eq!(unix.delivery, Delivery::DownloadPage);
    }
}

const URL: &str = "https://github.com/bahayonghang/skillsport/releases/download/v2.10.0/skillport_2.10.0_windows_x64_nsis.exe";

#[test]
fn higher_semver_keeps_the_tauri_notes_date_and_windows_installer() {
    for platform in ["windows-x86_64-nsis", "windows-x86_64"] {
        let feed = serde_json::json!({
            "version": "2.10.0", "notes": "New", "pub_date": "2026-10-01T00:00:00Z",
            "platforms": {platform: {"url": URL, "signature": "wrapped"}}
        });
        let release = parse_release(&feed.to_string(), "2.9.0", true, REPO_URL)
            .unwrap()
            .unwrap();
        assert_eq!(release.version, "2.10.0");
        assert_eq!(release.notes.as_deref(), Some("New"));
        assert_eq!(release.pub_date.as_deref(), Some("2026-10-01T00:00:00Z"));
        assert_eq!(release.installer().unwrap().signature, "wrapped");
    }
}

#[test]
fn unchanged_older_or_prerelease_versions_never_offer_an_installer() {
    for version in ["2.0.0", "v2.0.0+build.9", "2.0.0-rc.1", "1.19.0"] {
        let feed = serde_json::json!({ "version": version });
        assert_eq!(
            parse_release(&feed.to_string(), "2.0.0", true, REPO_URL),
            Ok(None),
            "{version}"
        );
    }
}
