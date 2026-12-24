use std::collections::HashSet;

use skillport_core::services::scanner::parse_skill_md_content;

use super::{
    ensure_empty_target, generate, parse_args, run, write_skills, Args, SplitMix64, DEFAULT_SEED,
};

#[test]
fn the_same_seed_writes_byte_identical_trees() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let digest_a = write_skills(first.path(), &generate(7, 300)).unwrap();
    let digest_b = write_skills(second.path(), &generate(7, 300)).unwrap();
    assert_eq!(digest_a, digest_b);
    assert_eq!(
        std::fs::read(
            first
                .path()
                .join(format!("{}/SKILL.md", generate(7, 1)[0].name))
        )
        .unwrap(),
        std::fs::read(
            second
                .path()
                .join(format!("{}/SKILL.md", generate(7, 1)[0].name))
        )
        .unwrap(),
    );
}

#[test]
fn a_different_seed_gives_a_different_dataset() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    assert_ne!(generate(7, 50), generate(8, 50));
    assert_ne!(
        write_skills(first.path(), &generate(7, 50)).unwrap(),
        write_skills(second.path(), &generate(8, 50)).unwrap()
    );
}

#[test]
fn the_prng_matches_the_splitmix64_reference() {
    // Vigna's reference splitmix64.c, state 0: first output 0xE220A8397B1DCDAF.
    assert_eq!(SplitMix64(0).next(), 0xE220_A839_7B1D_CDAF);
}

#[test]
fn the_first_skills_of_the_default_seed_are_pinned() {
    // Known-good literals from the first run of this generator: a change to the
    // PRNG, the word lists or the order of draws must be a deliberate decision,
    // because published baselines name the seed.
    let names: Vec<String> = generate(DEFAULT_SEED, 3)
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(names, PINNED_DEFAULT_NAMES);
}

const PINNED_DEFAULT_NAMES: [&str; 3] = [
    "debug-font-00000",
    "deploy-graph-00001",
    "analyze-font-00002",
];

#[test]
fn every_skill_is_a_unique_folder_the_scanner_can_read() {
    let skills = generate(DEFAULT_SEED, 2_000);
    assert_eq!(skills.len(), 2_000);
    let mut names = HashSet::new();
    for skill in &skills {
        assert!(names.insert(skill.name.clone()), "duplicate {}", skill.name);
        let info = parse_skill_md_content(&skill.skill_md)
            .unwrap_or_else(|| panic!("unparseable SKILL.md for {}", skill.name));
        assert_eq!(info.name, skill.name);
        assert_eq!(
            info.description.as_deref(),
            Some(skill.description.as_str())
        );
    }
    // Both languages and the optional reference file are represented.
    assert!(skills.iter().any(|s| !s.description.is_ascii()));
    assert!(skills.iter().any(|s| s.description.is_ascii()));
    assert!(skills.iter().any(|s| s.notes.is_some()));
    assert!(skills.iter().any(|s| s.notes.is_none()));
}

#[test]
fn a_non_empty_target_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    assert!(ensure_empty_target(dir.path()).is_ok());
    assert!(ensure_empty_target(&dir.path().join("absent")).is_ok());
    std::fs::write(dir.path().join("keep.txt"), "x").unwrap();
    assert!(ensure_empty_target(dir.path()).is_err());
}

#[test]
fn arguments_need_a_count_and_an_output() {
    let args = |values: &[&str]| parse_args(values.iter().map(|v| v.to_string()));
    assert_eq!(
        args(&["--count", "5000", "--out", "x"]),
        Ok(Args {
            count: 5000,
            seed: DEFAULT_SEED,
            out: "x".into(),
            platform_installs: 0,
            project_installs: 0,
        })
    );
    assert_eq!(
        args(&["--seed", "9", "--count", "1", "--out", "y"]).map(|a| a.seed),
        Ok(9)
    );
    assert!(args(&["--out", "x"]).is_err());
    assert!(args(&["--count", "0", "--out", "x"]).is_err());
    assert!(args(&["--count", "5"]).is_err());
    assert!(args(&["--count", "five", "--out", "x"]).is_err());
    assert!(args(&["--bogus"]).is_err());
}

#[test]
fn install_counts_are_optional_and_bounded_by_the_skill_count() {
    let args = |values: &[&str]| {
        let base = ["--count", "5", "--out", "x"];
        parse_args(base.iter().chain(values).map(|v| v.to_string()))
            .map(|a| (a.platform_installs, a.project_installs))
    };
    assert_eq!(args(&["--platform-installs", "5"]), Ok((5, 0)));
    assert_eq!(args(&["--project-installs", "2"]), Ok((0, 2)));
    assert!(args(&["--platform-installs", "6"]).is_err());
    assert!(args(&["--project-installs", "6"]).is_err());
    assert!(args(&["--project-installs", "many"]).is_err());
}

/// The only test that calls `run`: it redirects the home of the whole process.
#[test]
fn platform_and_project_installs_are_indexed_next_to_the_same_central_skills() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("fixture");
    let manifest = run(Args {
        count: 12,
        seed: 7,
        out: out.clone(),
        platform_installs: 5,
        project_installs: 3,
    })
    .unwrap();

    let plain = tempfile::tempdir().unwrap();
    assert_eq!(
        manifest["content_sha256"],
        write_skills(plain.path(), &generate(7, 12)).unwrap(),
        "installs do not change the Central content"
    );
    assert_eq!(manifest["central_rows"], 12);
    assert_eq!(manifest["platform"]["agent_id"], "claude-code");
    assert_eq!(manifest["platform"]["skills"], 5);
    assert_eq!(manifest["project"]["skills"], 3);

    // What the app will read: real links on disk and rows in the database.
    let entries = |path: std::path::PathBuf| std::fs::read_dir(path).unwrap().count();
    assert_eq!(entries(out.join("home/.claude/skills")), 5);
    let project = std::path::PathBuf::from(manifest["project"]["path"].as_str().unwrap());
    assert!(project.starts_with(out.join("home")));
    assert_eq!(entries(project.join(".agents/skills")), 3);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let pool = skillport_core::db::open_database(&skillport_core::paths::app_database_path())
            .await
            .unwrap();
        let projects = skillport_core::services::projects::list_projects_impl(&pool)
            .await
            .unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].skill_count, 3);
        let installed =
            skillport_core::services::projects::get_project_skills_impl(&pool, &projects[0].id)
                .await
                .unwrap();
        assert!(installed.iter().all(|s| s.source_origin == "central"));
        let platform = skillport_core::db::get_skills_by_agent(&pool, "claude-code")
            .await
            .unwrap();
        assert_eq!(platform.len(), 5);
        pool.close().await;
    });
}
