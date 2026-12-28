use super::*;
use crate::test_support::{mem_pool_with_home, FakeRunner};

fn connection(runner: Arc<FakeRunner>) -> ConnectedRemoteTarget {
    ConnectedRemoteTarget::Ssh(crate::targets::ConnectedSshTarget::for_tests_with_runner(
        crate::targets::RemoteTargetConfig {
            id: "import-fixture".into(),
            label: "fixture".into(),
            host: "example.invalid".into(),
            username: "fixture".into(),
            port: 22,
            auth_method: crate::targets::SshAuthMethod::Key,
            key_path: String::new(),
            credential_key: None,
            protected_password: None,
            password: None,
            remote_home: "/home/fixture".into(),
            remote_os: "Linux".into(),
            symlink_enabled: false,
        },
        runner,
    ))
}

#[tokio::test]
async fn workspace_import_preserves_skips_and_stops_at_the_failed_remote_write() {
    let pool = mem_pool_with_home("/home/fixture").await;
    let runner = Arc::new(FakeRunner::new());
    let sources = ["skills/alpha", "skills/beta", "skills/gamma"];
    let contents = ["Alpha", "Beta", "Gamma"].map(|name| format!("---\nname: {name}\n---\n"));
    runner.push_success("skills/alpha/SKILL.md\nskills/beta/SKILL.md\nskills/gamma/SKILL.md\n");
    runner.push_output_bytes(1, b"", b"");
    runner.push_output_bytes(1, b"", b"");
    for manifest in &contents {
        runner.push_success(manifest);
    }
    runner.push_success(&contents[1..].concat());
    runner.push_success("");
    runner.push_error(
        crate::targets::RunnerPhase::Start,
        "remote write unavailable",
    );
    let expected: Vec<_> = sources
        .into_iter()
        .zip(&contents)
        .map(|(path, manifest)| PreviewSnapshotFile {
            repo_path: format!("{path}/SKILL.md"),
            byte_len: manifest.len() as u64,
            sha256: file_sha256(manifest.as_bytes()),
        })
        .collect();
    let selections = sources.map(|path| GitHubSkillImportSelection {
        source_path: path.to_string(),
        resolution: if path == "skills/alpha" {
            DuplicateResolution::Skip
        } else {
            DuplicateResolution::Overwrite
        },
        renamed_skill_id: None,
    });
    let run = import_github_repo_skills_remote_from_workspace(
        &pool,
        Arc::new(connection(runner.clone())),
        &GitHubRepoRef {
            owner: "fixture".into(),
            repo: "repo".into(),
            branch: "main".into(),
            normalized_url: "https://github.com/fixture/repo".into(),
        },
        None,
        &GitHubPreviewWorkspace {
            remote_workspace_dir: "/tmp/preview".into(),
            remote_repo_dir: "/tmp/preview/repo".into(),
        },
        Some(&expected),
        selections.into(),
        None,
        None,
    )
    .await
    .unwrap();
    assert_eq!(run.completed.skipped_skills, ["skills/alpha"]);
    assert!(run.completed.imported_skills.is_empty());
    let failure = run.interruption.unwrap();
    assert_eq!(failure.source_path, "skills/beta");
    assert_eq!(failure.unstarted, 1);
    let calls = runner.calls();
    let mut reads = calls
        .iter()
        .filter_map(|call| call.stdin.as_deref())
        .map(String::from_utf8_lossy)
        .filter(|script| script.contains("/tmp/preview/repo/skills/"));
    let batch = reads.next().unwrap();
    assert!(batch.contains("skills/beta/SKILL.md") && batch.contains("skills/gamma/SKILL.md"));
    assert!(!batch.contains("skills/alpha/SKILL.md"));
    assert!(reads.next().is_none());
}

#[tokio::test]
async fn workspace_import_binds_payload_to_preview_before_central_mutation() {
    let original = b"---\nname: demo\ndescription: original\n---\nContent\n";
    let changed = b"---\nname: demo\ndescription: modified\n---\nContent\n";
    assert_eq!(original.len(), changed.len());
    for tampered in [false, true] {
        let pool = mem_pool_with_home("/home/fixture").await;
        let runner = Arc::new(FakeRunner::new());
        runner.push_success("skills/demo/SKILL.md\n");
        runner.push_output_bytes(1, b"", b""); // Optional plugin manifest is absent.
        runner.push_output_bytes(1, b"", b""); // Optional marketplace manifest is absent.
        runner.push_output_bytes(0, original, b""); // Candidate discovery.
        runner.push_output_bytes(0, if tampered { changed } else { original }, b"");
        // Stop the valid control exactly at the first mutating operation.
        runner.push_output_bytes(1, b"", b"");
        let expected = [PreviewSnapshotFile {
            repo_path: "skills/demo/SKILL.md".into(),
            byte_len: original.len() as u64,
            sha256: file_sha256(original),
        }];
        let outcome = import_github_repo_skills_remote_from_workspace(
            &pool,
            Arc::new(connection(runner.clone())),
            &GitHubRepoRef {
                owner: "fixture".into(),
                repo: "repo".into(),
                branch: "main".into(),
                normalized_url: "https://github.com/fixture/repo".into(),
            },
            None,
            &GitHubPreviewWorkspace {
                remote_workspace_dir: "/tmp/preview".into(),
                remote_repo_dir: "/tmp/preview/repo".into(),
            },
            Some(&expected),
            vec![GitHubSkillImportSelection {
                source_path: "skills/demo".into(),
                resolution: DuplicateResolution::Overwrite,
                renamed_skill_id: None,
            }],
            None,
            None,
        )
        .await;
        {
            let calls = runner.calls();
            if tampered {
                assert!(matches!(
                    outcome,
                    Err(GithubImportError::PreviewSnapshotIntegrity)
                ));
                assert_eq!(calls.len(), 5);
                assert!(calls
                    .iter()
                    .all(|call| !call.args.last().unwrap().contains("mkdir")));
            } else {
                assert!(matches!(outcome, Err(GithubImportError::Remote(_))));
                assert_eq!(calls.len(), 6);
                assert!(calls
                    .last()
                    .unwrap()
                    .args
                    .last()
                    .unwrap()
                    .starts_with("mkdir -p "));
            }
        }
        assert!(db::get_skill_by_id(&pool, "demo").await.unwrap().is_none());
        let journal_rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM fs_db_operations")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(journal_rows, 0);
    }
}
