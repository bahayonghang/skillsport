use std::collections::HashSet;

use skillport_core::services::scanner::parse_skill_md_content;

use super::{
    ensure_empty_target, generate, parse_args, write_skills, Args, SplitMix64, DEFAULT_SEED,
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
            out: "x".into()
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
