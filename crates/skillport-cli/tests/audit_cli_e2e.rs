use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;
use skillport_core::db::{insert_project, open_database, Project};

fn run_audit_cli(home: &Path, data_dir_env: Option<&Path>, args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_skillport-cli"));
    cmd.args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env_remove("XDG_STATE_HOME");
    match data_dir_env {
        Some(dir) => {
            cmd.env("SKILLPORT_DATA_DIR", dir);
        }
        None => {
            cmd.env_remove("SKILLPORT_DATA_DIR");
        }
    }
    cmd.output().unwrap()
}

fn parse_json(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap_or_else(|error| {
        panic!(
            "invalid json: {error}\nraw:\n{}",
            String::from_utf8_lossy(bytes)
        )
    })
}

fn write_skill(root: &Path, slug: &str, name: &str, description: &str, body: &str) -> PathBuf {
    let dir = root.join(slug);
    std::fs::create_dir_all(&dir).unwrap();
    let content = format!("---\nname: {name}\ndescription: {description}\n---\n{body}\n");
    std::fs::write(dir.join("SKILL.md"), content).unwrap();
    dir
}

#[test]
fn audit_rejects_invalid_unused_days_source_and_issue_with_exit_code_2() {
    let home = tempfile::tempdir().unwrap();

    for bad_args in [
        vec!["audit", "--unused-days", "45"],
        vec!["--json", "audit", "--unused-days", "45"],
        vec!["audit", "--source", "bogus"],
        vec!["audit", "--issue", "bogus"],
    ] {
        let out = run_audit_cli(home.path(), None, &bad_args);
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit 2 for {:?}, got {:?}, stderr={}",
            bad_args,
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn audit_empty_isolated_home_creates_zero_data_dirs_or_db_files() {
    let home = tempfile::tempdir().unwrap();
    let missing_data = home.path().join("isolated-data");
    let data_arg = missing_data.to_string_lossy().into_owned();

    let out = run_audit_cli(
        home.path(),
        None,
        &["--json", "audit", "--data-dir", &data_arg],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    let envelope = parse_json(&out.stdout);
    assert_eq!(envelope["schemaVersion"], 1);
    assert_eq!(envelope["ok"], true);
    assert_eq!(envelope["warnings"], serde_json::json!([]));
    assert_eq!(envelope["data"]["schema_version"], 2);
    assert_eq!(envelope["data"]["backend"], "skillport-cli");
    assert_eq!(envelope["data"]["summary"]["total_skill_instances"], 0);

    // TKR-04: zero side-effect directory or DB creation
    assert!(
        !missing_data.exists(),
        "--data-dir must not be created by read-only audit"
    );
    assert!(
        !missing_data.join("db.sqlite").exists(),
        "db.sqlite must not be created by read-only audit"
    );
    assert!(
        !home.path().join(".skillsmanage").exists(),
        "default .skillsmanage must not be created by read-only audit"
    );

    // Also verify SKILLPORT_DATA_DIR isolation without --data-dir creates zero files
    let env_data = home.path().join("env-isolated-data");
    let out_env = run_audit_cli(home.path(), Some(&env_data), &["--json", "audit"]);
    assert_eq!(out_env.status.code(), Some(0));
    assert!(!env_data.exists());
    assert!(!home.path().join(".skillsmanage").exists());
}

#[test]
fn audit_corrupt_host_configs_exit_0_keep_valid_skills_and_surface_warnings() {
    let home = tempfile::tempdir().unwrap();
    let claude_skills = home.path().join(".claude").join("skills");
    write_skill(
        &claude_skills,
        "good-skill",
        "Good Skill",
        "A concise valid skill",
        "# Body\nHello.",
    );

    std::fs::write(
        home.path().join(".claude").join("settings.json"),
        "{not-valid-json",
    )
    .unwrap();
    std::fs::create_dir_all(home.path().join(".codex")).unwrap();
    std::fs::write(
        home.path().join(".codex").join("config.toml"),
        "[[skills.config\n",
    )
    .unwrap();

    let missing_data = home.path().join("no-db-here");
    let data_arg = missing_data.to_string_lossy().into_owned();
    let out = run_audit_cli(
        home.path(),
        None,
        &["--json", "audit", "--data-dir", &data_arg],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    let envelope = parse_json(&out.stdout);
    assert_eq!(envelope["ok"], true);
    let skills = envelope["data"]["skills"].as_array().unwrap();
    assert!(
        skills
            .iter()
            .any(|s| s["agent_id"] == "claude-code" && s["slug"] == "good-skill"),
        "valid skill must remain intact when host configs are corrupt: {skills:?}"
    );

    // TKR-13: warnings surface in top-level SuccessEnvelope.warnings
    let warnings = envelope["warnings"].as_array().unwrap();
    assert!(
        warnings.len() >= 2,
        "expected at least 2 warnings for corrupt configs, got: {warnings:?}"
    );
    let joined: Vec<&str> = warnings.iter().filter_map(Value::as_str).collect();
    assert!(
        joined.iter().any(|w| w.contains(".claude/settings.json")),
        "missing claude settings warning in {joined:?}"
    );
    assert!(
        joined.iter().any(|w| w.contains(".codex/config.toml")),
        "missing codex config warning in {joined:?}"
    );
    assert!(!missing_data.exists());
}

#[tokio::test]
async fn audit_filters_by_repeatable_agent_source_issue_and_include_projects() {
    let home = tempfile::tempdir().unwrap();
    let data_dir = home.path().join("app-data");
    std::fs::create_dir_all(&data_dir).unwrap();
    let db_path = data_dir.join("db.sqlite");

    // Seed an isolated DB with one registered project
    let project_dir = home.path().join("demo-project");
    write_skill(
        &project_dir.join(".claude").join("skills"),
        "proj-skill",
        "Project Skill",
        "Project-scoped skill",
        "# Project\nOK",
    );
    let pool = open_database(&db_path).await.unwrap();
    insert_project(
        &pool,
        &Project {
            id: "proj000000000001".to_string(),
            path: project_dir.to_string_lossy().into_owned(),
            name: "demo-project".to_string(),
            pinned: false,
            added_at: "2027-01-01T00:00:00Z".to_string(),
            last_scanned_at: None,
        },
    )
    .await
    .unwrap();
    pool.close().await;

    // Claude user skills: one clean, one heavy-disk (>1 MiB)
    let claude_skills = home.path().join(".claude").join("skills");
    write_skill(
        &claude_skills,
        "clean-skill",
        "Clean Skill",
        "Small clean skill",
        "# Clean\nBody.",
    );
    let heavy_disk_dir = write_skill(
        &claude_skills,
        "heavy-disk-skill",
        "Heavy Disk Skill",
        "Small description",
        "# Heavy Disk\nBody.",
    );
    std::fs::write(heavy_disk_dir.join("blob.bin"), vec![b'x'; 1_100_000]).unwrap();

    // Claude plugin skill
    let plugin_install = home.path().join("plugin-cache").join("demo-plugin");
    write_skill(
        &plugin_install.join("skills"),
        "plugin-only",
        "Plugin Only",
        "Read-only plugin skill",
        "# Plugin\nBody.",
    );
    std::fs::create_dir_all(home.path().join(".claude").join("plugins")).unwrap();
    std::fs::write(
        home.path().join(".claude").join("settings.json"),
        serde_json::json!({
            "enabledPlugins": { "demo-plugin@local": true }
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        home.path()
            .join(".claude")
            .join("plugins")
            .join("installed_plugins.json"),
        serde_json::json!({
            "plugins": {
                "demo-plugin@local": [{
                    "scope": "user",
                    "installPath": plugin_install.to_string_lossy(),
                    "lastUpdated": "2027-01-01T00:00:00Z"
                }]
            }
        })
        .to_string(),
    )
    .unwrap();

    // Codex user skill: heavy-body (>500 body lines)
    let codex_skills = home.path().join(".codex").join("skills");
    let many_lines = (0..505)
        .map(|i| format!("Line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    write_skill(
        &codex_skills,
        "codex-heavy-body",
        "Codex Heavy Body",
        "Short desc",
        &many_lines,
    );

    // Cursor user skill (should be excluded when filtering to claude-code + codex)
    let cursor_skills = home.path().join(".cursor").join("skills");
    write_skill(
        &cursor_skills,
        "cursor-skill",
        "Cursor Skill",
        "Cursor only",
        "# Cursor",
    );

    let data_arg = data_dir.to_string_lossy().into_owned();

    // 1. Repeatable --agent + home redaction check
    let out = run_audit_cli(
        home.path(),
        None,
        &[
            "--json",
            "audit",
            "--data-dir",
            &data_arg,
            "--agent",
            "claude-code",
            "--agent",
            "codex",
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let env_agents = parse_json(&out.stdout);
    let skills = env_agents["data"]["skills"].as_array().unwrap();
    assert!(skills.iter().all(|s| {
        let aid = s["agent_id"].as_str().unwrap();
        aid == "claude-code" || aid == "codex"
    }));
    assert!(skills.iter().any(|s| s["slug"] == "clean-skill"));
    assert!(skills.iter().any(|s| s["slug"] == "plugin-only"));
    assert!(skills.iter().any(|s| s["slug"] == "codex-heavy-body"));
    assert!(skills
        .iter()
        .all(|s| s["path"].as_str().unwrap().starts_with("~/")));

    // 2. --source plugin vs --source user
    let plugin_out = run_audit_cli(
        home.path(),
        None,
        &[
            "--json",
            "audit",
            "--data-dir",
            &data_arg,
            "--agent",
            "claude-code",
            "--source",
            "plugin",
        ],
    );
    assert_eq!(plugin_out.status.code(), Some(0));
    let plugin_skills = parse_json(&plugin_out.stdout)["data"]["skills"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(plugin_skills.len(), 1);
    assert_eq!(plugin_skills[0]["slug"], "plugin-only");
    assert_eq!(plugin_skills[0]["source_kind"], "plugin");

    let user_out = run_audit_cli(
        home.path(),
        None,
        &[
            "--json",
            "audit",
            "--data-dir",
            &data_arg,
            "--agent",
            "claude-code",
            "--source",
            "user",
        ],
    );
    assert_eq!(user_out.status.code(), Some(0));
    let user_skills = parse_json(&user_out.stdout)["data"]["skills"]
        .as_array()
        .unwrap()
        .clone();
    assert!(user_skills.iter().all(|s| s["source_kind"] == "user"));
    assert!(!user_skills.iter().any(|s| s["slug"] == "plugin-only"));

    // 3. Repeatable --issue filtering
    let issue_out = run_audit_cli(
        home.path(),
        None,
        &[
            "--json",
            "audit",
            "--data-dir",
            &data_arg,
            "--issue",
            "heavy-disk",
            "--issue",
            "heavy-body",
        ],
    );
    assert_eq!(issue_out.status.code(), Some(0));
    let issue_data = parse_json(&issue_out.stdout)["data"].clone();
    let issue_skills = issue_data["skills"].as_array().unwrap();
    let slugs: Vec<&str> = issue_skills
        .iter()
        .map(|s| s["slug"].as_str().unwrap())
        .collect();
    assert!(slugs.contains(&"heavy-disk-skill"));
    assert!(slugs.contains(&"codex-heavy-body"));
    assert!(!slugs.contains(&"clean-skill"));
    assert!(!slugs.contains(&"cursor-skill"));
    assert_eq!(
        issue_data["summary"]["total_skill_instances"].as_u64(),
        Some(issue_skills.len() as u64)
    );

    // 4. --include-projects toggle + --no-redact-home
    let without_proj = run_audit_cli(
        home.path(),
        None,
        &["--json", "audit", "--data-dir", &data_arg],
    );
    assert_eq!(without_proj.status.code(), Some(0));
    let without_proj_data = parse_json(&without_proj.stdout)["data"].clone();
    assert_eq!(without_proj_data["include_projects"], false);
    assert!(!without_proj_data["skills"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["slug"] == "proj-skill"));

    let with_proj = run_audit_cli(
        home.path(),
        None,
        &[
            "--json",
            "audit",
            "--data-dir",
            &data_arg,
            "--include-projects",
            "--no-redact-home",
        ],
    );
    assert_eq!(with_proj.status.code(), Some(0));
    let with_proj_data = parse_json(&with_proj.stdout)["data"].clone();
    assert_eq!(with_proj_data["include_projects"], true);
    let proj_item = with_proj_data["skills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["slug"] == "proj-skill")
        .expect("registered project skill must appear with --include-projects");
    assert_eq!(proj_item["is_project"], true);
    assert!(
        !proj_item["path"].as_str().unwrap().starts_with("~/"),
        "--no-redact-home must preserve absolute paths"
    );
}

#[test]
fn audit_output_snapshots_integrate_with_archive_and_diff_compare() {
    let home = tempfile::tempdir().unwrap();
    let claude_skills = home.path().join(".claude").join("skills");
    write_skill(
        &claude_skills,
        "keep-skill",
        "Keep Skill",
        "Concise skill that stays installed",
        "# Keep\nBody text.",
    );
    let removable = write_skill(
        &claude_skills,
        "remove-skill",
        "Remove Skill",
        "Temporary skill that will be removed between snapshots",
        "# Remove\nExtra payload text.",
    );
    std::fs::write(removable.join("extra.txt"), vec![b'a'; 4096]).unwrap();

    let scratch = tempfile::tempdir().unwrap();
    let before_path = scratch.path().join("before.json");
    let after_path = scratch.path().join("after.json");
    let missing_data = home.path().join("nonexistent-data");

    let data_arg = missing_data.to_string_lossy().into_owned();
    let before_arg = before_path.to_string_lossy().into_owned();
    let after_arg = after_path.to_string_lossy().into_owned();

    let before_out = run_audit_cli(
        home.path(),
        None,
        &[
            "--json",
            "audit",
            "--data-dir",
            &data_arg,
            "--output",
            &before_arg,
        ],
    );
    assert_eq!(
        before_out.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&before_out.stderr)
    );
    assert!(before_path.is_file());
    assert!(!missing_data.exists());

    let before_snap: Value =
        serde_json::from_str(&std::fs::read_to_string(&before_path).unwrap()).unwrap();
    assert_eq!(before_snap["schema_version"], 2);
    assert_eq!(before_snap["backend"], "skillport-cli");
    assert!(before_snap["generated_at_utc"]
        .as_str()
        .unwrap()
        .ends_with('Z'));
    assert_eq!(before_snap["summary"]["total_skill_instances"], 2);

    std::fs::remove_dir_all(&removable).unwrap();

    let after_out = run_audit_cli(
        home.path(),
        None,
        &[
            "--json",
            "audit",
            "--data-dir",
            &data_arg,
            "--output",
            &after_arg,
        ],
    );
    assert_eq!(
        after_out.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&after_out.stderr)
    );
    assert!(after_path.is_file());

    let compare_script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../skills/skillport-audit/scripts/archive_and_diff.py");
    assert!(
        compare_script.is_file(),
        "missing compare script at {}",
        compare_script.display()
    );

    let python = if cfg!(windows) { "python" } else { "python3" };
    let cmp_out = Command::new(python)
        .arg("-B")
        .arg(&compare_script)
        .arg("compare")
        .arg("--before")
        .arg(&before_path)
        .arg("--after")
        .arg(&after_path)
        .arg("--format")
        .arg("json")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output()
        .unwrap();
    assert_eq!(
        cmp_out.status.code(),
        Some(0),
        "archive_and_diff.py compare failed: stdout={}, stderr={}",
        String::from_utf8_lossy(&cmp_out.stdout),
        String::from_utf8_lossy(&cmp_out.stderr)
    );

    let diff = parse_json(&cmp_out.stdout);
    assert_eq!(diff["skill_instances"]["before"], 2);
    assert_eq!(diff["skill_instances"]["after"], 1);
    assert_eq!(diff["skill_instances"]["delta"], -1);
    assert!(
        diff["physical_disk_bytes"]["delta"].as_i64().unwrap() < 0,
        "expected negative physical_disk_bytes delta, got {diff}"
    );
    let removed = diff["removed_instances"].as_array().unwrap();
    assert_eq!(removed.len(), 1);
    assert!(removed[0].as_str().unwrap().contains("remove-skill"));
    assert_eq!(diff["added_instances"].as_array().unwrap().len(), 0);
}
