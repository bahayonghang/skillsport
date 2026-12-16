//! Opt-in Windows rehearsal. The disposable app, signed NSIS, staged
//! installer and evidence all live inside one fresh temp directory.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::*;

const APP: &str = r#"
#![windows_subsystem = "windows"]
fn main() {
    let binary = std::env::current_exe().unwrap();
    std::fs::write(binary.with_file_name("started"), env!("FIXTURE_VERSION")).unwrap();
}
"#;

// Only files immediately below the isolated EXEDIR. No shell integration,
// uninstaller, elevation, external plug-ins, registry access or shortcuts.
const NSIS: &str = r#"
!include "FileFunc.nsh"
Name "Updater rehearsal"
OutFile "fixture.exe"
RequestExecutionLevel user
SilentInstall silent
Section
    IfFileExists "$EXEDIR\app\started" +2
    Abort
    SetOutPath "$EXEDIR\app"
    ${GetParameters} $0
    FileOpen $1 "$OUTDIR\args" w
    FileWrite $1 "$0"
    FileClose $1
    StrCmp $0 "/P /UPDATE /R" +2
    Abort
    File "/oname=app.exe" "next.exe"
    ExecWait '"$OUTDIR\app.exe"'
SectionEnd
"#;

fn make_fixture(root: &Path) -> (String, String) {
    fs::create_dir(root.join("app")).unwrap();
    fs::write(root.join("app.rs"), APP).unwrap();
    for (version, output) in [("2.0.0", "app/app.exe"), ("2.10.0", "next.exe")] {
        assert!(Command::new("rustc")
            .current_dir(root)
            .env("FIXTURE_VERSION", version)
            .args(["app.rs", "-o", output])
            .status()
            .unwrap()
            .success());
    }
    assert!(Command::new(root.join("app/app.exe"))
        .current_dir(root)
        .env("HOME", root)
        .env("USERPROFILE", root)
        .status()
        .unwrap()
        .success());
    assert_eq!(
        fs::read_to_string(root.join("app/started")).unwrap(),
        "2.0.0"
    );

    let tool = std::env::var_os("NSIS_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("tauri/NSIS-3.13")
        });
    fs::write(root.join("fixture.nsi"), NSIS).unwrap();
    assert!(Command::new(tool.join("makensis.exe"))
        .current_dir(root)
        .args(["/V1", "fixture.nsi"])
        .status()
        .unwrap()
        .success());
    let signed = Command::new("node")
        .current_dir(root)
        .args(["-e", include_str!("sign.cjs")])
        .output()
        .unwrap();
    assert!(signed.status.success());
    serde_json::from_slice(&signed.stdout).unwrap()
}

fn http(body: &[u8]) -> Vec<u8> {
    let mut data = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    data.extend_from_slice(body);
    data
}

#[tokio::test]
#[ignore = "Windows: requires the NSIS toolset, rustc and Node"]
async fn signed_local_feed_upgrades_and_restarts_the_disposable_app() {
    let stage = tempfile::Builder::new()
        .prefix("upgrade with spaces ")
        .tempdir()
        .unwrap();
    let root = stage.path();
    let (key, signature) = make_fixture(root);
    let installer = fs::read(root.join("fixture.exe")).unwrap();
    let mut updater = local_server(|repo| {
        let feed = local_release(repo, &signature);
        fs::write(root.join("latest.json"), &feed).unwrap();
        vec![http(feed.as_bytes()), http(&installer)]
    });
    updater.key = Some(key);
    let release = updater.check().await.unwrap().unwrap();
    assert_eq!(release.version, "2.10.0");
    let mut progress = Progress::default();
    let mut child = updater
        .install(&release, root, |value| progress = value)
        .await
        .unwrap();
    assert_eq!(progress.downloaded, installer.len() as u64);
    assert_eq!(progress.total, Some(progress.downloaded));
    assert!(child.wait().unwrap().success());
    assert_eq!(
        fs::read_to_string(root.join("app/args")).unwrap(),
        "/P /UPDATE /R"
    );
    assert_eq!(
        fs::read_to_string(root.join("app/started")).unwrap(),
        "2.10.0"
    );
    assert_eq!(
        fs::read(root.join("app/app.exe")).unwrap(),
        fs::read(root.join("next.exe")).unwrap()
    );
    println!(
        "NSIS bytes {}. Args /P /UPDATE /R. Restarted fixture 2.0.0 -> 2.10.0.",
        progress.downloaded
    );
    stage.close().unwrap();
}
