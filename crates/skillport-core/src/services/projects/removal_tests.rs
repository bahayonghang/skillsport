//! A directory can take the place of a link behind the app's back. Its files
//! are nobody's to delete until the user was shown that they are there.

use std::path::{Path, PathBuf};

use crate::operations::projects as api;
use crate::test_support::{app_state, write_skill_md};

use super::location_ops::undo;
use super::location_tests::Fixture;
use super::*;

const LINK: &str = ".claude/skills/swapped";

/// A linked Central skill on `agent`, and what a user made of the link.
async fn swapped(agent: &str, relative: &str, make: impl Fn(&Path)) -> (Fixture, PathBuf) {
    let fx = Fixture::new().await;
    fx.central("swapped").await;
    fx.install("swapped", agent, "symlink").await;
    let path = fx.path(relative);
    std::fs::remove_dir(&path)
        .or_else(|_| std::fs::remove_file(&path))
        .unwrap();
    make(&path);
    (fx, path)
}

fn with_files(path: &Path) {
    write_skill_md(path, "swapped", None);
    std::fs::write(path.join("notes.txt"), "mine").unwrap();
}

fn refused(result: Result<(), ProjectsError>) {
    let error = result.expect_err("nothing may be removed");
    assert!(
        matches!(error, ProjectsError::LocationChanged(_)),
        "{error}"
    );
}

#[tokio::test]
async fn a_directory_shown_as_a_link_is_not_removed_whatever_the_records_say_now() {
    let (fx, path) = swapped("claude-code", LINK, with_files).await;
    fx.rescan().await;
    let before = fx.rows().await;
    assert_eq!(before[0].link_type, "copy", "the scan has seen it");

    refused(fx.remove_shown(LINK, ProjectLinkType::Symlink).await);

    assert_eq!(
        std::fs::read_to_string(path.join("notes.txt")).unwrap(),
        "mine"
    );
    assert_eq!(fx.rows().await, before);

    // Shown as what it is, it goes.
    fx.remove_shown(LINK, ProjectLinkType::Copy).await.unwrap();
    assert!(!path.exists());
    assert_eq!(fx.records().await, []);
}

#[tokio::test]
async fn a_link_shown_as_a_copy_is_removed_without_following_it() {
    let fx = Fixture::new().await;
    let source = fx.central("swapped").await;
    fx.install("swapped", "claude-code", "symlink").await;

    let removed = fx.remove_shown(LINK, ProjectLinkType::Copy).await;

    removed.unwrap();
    assert!(std::fs::symlink_metadata(fx.path(LINK)).is_err());
    assert!(source.join("SKILL.md").is_file());
}

/// The records still say link: no page and no command has shown anything else.
#[tokio::test]
async fn what_replaced_a_recorded_link_survives_its_removal() {
    type Make = fn(&Path);
    let replacements: [(&str, Make); 3] = [
        ("an empty directory", |path| {
            std::fs::create_dir(path).unwrap()
        }),
        ("a file", |path| std::fs::write(path, "mine").unwrap()),
        ("a directory with files", with_files),
    ];
    for (what, make) in replacements {
        let (fx, path) = swapped("claude-code", LINK, make).await;
        let before = fx.rows().await;

        refused(fx.uninstall("swapped", "claude-code").await);
        assert!(path.exists(), "{what} is still there");
        assert_eq!(fx.rows().await, before, "{what}: the record is back");

        for shown in [ProjectLinkType::Symlink, ProjectLinkType::Copy] {
            refused(fx.remove_shown(LINK, shown).await);
            assert!(path.exists(), "{what} shown as {shown:?}");
        }

        remove_project_impl(&fx.pool, &fx.project.id, true)
            .await
            .unwrap();
        assert!(path.exists(), "{what} outlives the project's record");
    }
}

#[tokio::test]
async fn a_rescan_shows_what_became_of_a_link_on_a_disabled_platform() {
    let relative = ".kiro/skills/swapped";
    let (fx, path) = swapped("kiro", relative, with_files).await;
    write_skill_md(&fx.path(".kiro/skills/stray"), "stray", None);
    fx.disable("kiro").await;

    assert_eq!(fx.rescan().await, 1, "nothing new is taken in there");

    let layout = fx.layout().await;
    let location = &layout.installed[0].locations[0];
    assert_eq!(location.link_type, ProjectLinkType::Copy);
    assert_eq!(location.symlink_target, None);
    let row = &fx.rows().await[0];
    assert_eq!((&*row.agent_id, &*row.source_origin), ("kiro", "central"));

    fx.remove_shown(relative, location.link_type).await.unwrap();
    assert!(!path.exists());
    assert!(fx.path(".kiro/skills/stray/SKILL.md").is_file());
}

#[tokio::test]
async fn a_failed_cleanup_does_not_hide_why_the_install_failed() {
    let fx = Fixture::new().await;
    // Every platform refuses to stat a name this long.
    let skills = fx.path(".claude/skills");
    std::fs::create_dir_all(&skills).unwrap();
    let stuck = skills.join("x".repeat(300));

    let error = undo(
        &fx.project.id,
        "swapped",
        stuck,
        ProjectLinkType::Copy,
        ProjectsError::SkillNotFoundInCentral("the reason".into()),
    )
    .await;

    assert!(
        matches!(error, ProjectsError::SkillNotFoundInCentral(_)),
        "{error}"
    );
}

/// What the page shows and the log keeps: a reviewed reason, never a path.
#[tokio::test]
async fn the_operations_say_that_the_location_changed() {
    let (fx, path) = swapped("claude-code", LINK, with_files).await;
    let state = app_state(fx.pool.clone());
    let id = fx.project.id.clone();
    let location = SkillLocationId::of(&path);

    let by_place =
        api::remove_project_skill_location(&state, id.clone(), location, ProjectLinkType::Symlink);
    let by_place = by_place.await.unwrap_err();
    let by_agent =
        api::uninstall_skill_from_project(&state, id, "swapped".into(), "claude-code".into());
    let by_agent = by_agent.await.unwrap_err();

    for error in [by_place, by_agent] {
        assert_eq!(error.code, "projects.location_changed");
        assert!(!error.message.contains("swapped"), "{}", error.message);
        assert!(error.message.contains("Nothing was removed"));
    }
    assert!(path.join("notes.txt").is_file());
}
