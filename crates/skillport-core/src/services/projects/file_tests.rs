//! Reading the files of an installed skill, and everything that is refused.
//! The links are real on every platform, Windows included.

use std::path::Path;

use crate::operations::projects as api;
use crate::services::central_skills::{CentralSkillsError, DirectoryTreeEntry};
use crate::services::resource_budget::ResourceBudget;
use crate::test_support::{app_state, symlink_dir, write_skill_md};

use super::location_tests::Fixture;
use super::*;

const OWN: &str = ".claude/skills/own";

#[cfg(unix)]
fn symlink_file(target: &Path, link: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[cfg(windows)]
fn symlink_file(target: &Path, link: &Path) {
    std::os::windows::fs::symlink_file(target, link).unwrap();
}

/// A project with its own skill in [`OWN`], scanned, and a secret next to it.
async fn fixture() -> Fixture {
    let fx = Fixture::new().await;
    write_skill_md(&fx.path(OWN), "own", Some("mine"));
    std::fs::create_dir_all(fx.path(OWN).join("docs/deep")).unwrap();
    std::fs::write(fx.path(OWN).join("docs/deep/guide.md"), "guide").unwrap();
    std::fs::create_dir_all(fx.tmp.path().join("outside")).unwrap();
    std::fs::write(fx.tmp.path().join("outside/secret.txt"), "secret").unwrap();
    std::fs::write(fx.path(".claude/skills/secret.txt"), "secret").unwrap();
    fx.rescan().await;
    fx
}

impl Fixture {
    async fn read_at(&self, dir: &str, path: &str) -> Result<String, ProjectsError> {
        let location = SkillLocationId::of(&self.path(dir));
        read_project_skill_file_impl(&self.pool, &self.project.id, &location, path).await
    }

    async fn read(&self, path: &str) -> Result<String, ProjectsError> {
        self.read_at(OWN, path).await
    }

    async fn tree(&self, dir: &str) -> Result<Vec<DirectoryTreeEntry>, ProjectsError> {
        let location = SkillLocationId::of(&self.path(dir));
        list_project_skill_files_impl(&self.pool, &self.project.id, &location).await
    }
}

fn escapes(error: &ProjectsError) -> bool {
    matches!(
        error,
        ProjectsError::Files(CentralSkillsError::PathEscapesSkillRoot { .. })
    )
}

fn paths(entries: &[DirectoryTreeEntry]) -> Vec<&str> {
    entries
        .iter()
        .flat_map(|entry| std::iter::once(entry.path.as_str()).chain(paths(&entry.children)))
        .collect()
}

#[tokio::test]
async fn a_registered_location_gives_its_document_and_its_tree() {
    let fx = fixture().await;
    let document = fx.read("SKILL.md").await.unwrap();
    assert!(document.contains("description: mine"), "{document}");

    let tree = fx.tree(OWN).await.unwrap();
    assert_eq!(
        paths(&tree),
        ["docs", "docs/deep", "docs/deep/guide.md", "SKILL.md"]
    );
    // What the tree calls a file is what reading takes.
    assert_eq!(fx.read("docs/deep/guide.md").await.unwrap(), "guide");
}

#[tokio::test]
async fn only_plain_relative_paths_are_accepted() {
    let fx = fixture().await;
    let absolute = fx.path(OWN).join("SKILL.md");
    let mut refused = vec![
        String::new(),
        ".".to_string(),
        "..".to_string(),
        "../secret.txt".to_string(),
        "docs/../../secret.txt".to_string(),
        // Even where they would stay inside.
        "docs/../SKILL.md".to_string(),
        "/SKILL.md".to_string(),
        absolute.to_string_lossy().into_owned(),
        "SKILL.md\0".to_string(),
    ];
    if cfg!(windows) {
        let absolute = absolute.to_string_lossy();
        refused.extend([
            "..\\secret.txt".to_string(),
            "\\SKILL.md".to_string(),
            "C:SKILL.md".to_string(),
            "C:\\Windows\\win.ini".to_string(),
            format!("\\\\?\\{absolute}"),
            format!("\\\\.\\{absolute}"),
            "\\\\localhost\\C$\\Windows\\win.ini".to_string(),
            "//localhost/C$/Windows/win.ini".to_string(),
        ]);
    }
    for path in refused {
        let error = fx.read(&path).await.unwrap_err();
        assert!(
            matches!(&error, ProjectsError::SkillPathRefused(refused) if *refused == path),
            "{path:?}: {error}"
        );
    }
}

#[cfg(windows)]
#[tokio::test]
async fn alternate_data_streams_are_refused() {
    let fx = fixture().await;
    let document = fx.path(OWN).join("SKILL.md");
    let stream = format!("{}:hidden", document.display());
    std::fs::write(&stream, "stream").unwrap();
    assert_eq!(std::fs::read_to_string(&stream).unwrap(), "stream");
    for path in [
        "SKILL.md:hidden",
        "SKILL.md::$DATA",
        "docs::$INDEX_ALLOCATION/deep/guide.md",
    ] {
        let error = fx.read(path).await.unwrap_err();
        assert!(
            matches!(error, ProjectsError::SkillPathRefused(_)),
            "{path}: {error}"
        );
    }
}

#[tokio::test]
async fn links_inside_a_skill_may_not_lead_out_of_it() {
    let fx = fixture().await;
    let (own, outside) = (fx.path(OWN), fx.tmp.path().join("outside"));
    symlink_file(&outside.join("secret.txt"), &own.join("leak.txt"));
    symlink_dir(&outside, &own.join("leak"));
    symlink_file(&own.join("docs/deep/guide.md"), &own.join("guide.md"));
    symlink_dir(&own.join("docs/deep"), &own.join("inner"));
    // The links do work for everyone else.
    for path in ["leak.txt", "leak/secret.txt"] {
        assert_eq!(std::fs::read_to_string(own.join(path)).unwrap(), "secret");
        let error = fx.read(path).await.unwrap_err();
        assert!(escapes(&error), "{path}: {error}");
    }
    for path in ["guide.md", "inner/guide.md"] {
        assert_eq!(fx.read(path).await.unwrap(), "guide", "{path}");
    }

    // The tree names the links and lists nothing behind them.
    let tree = fx.tree(OWN).await.unwrap();
    for name in ["leak", "leak.txt", "inner"] {
        let entry = tree.iter().find(|entry| entry.name == name).unwrap();
        assert_eq!(entry.file_type, "symlink", "{name}");
        assert!(entry.children.is_empty(), "{name}");
    }
}

#[tokio::test]
async fn a_document_that_is_a_link_out_of_the_skill_is_refused() {
    let fx = fixture().await;
    std::fs::remove_file(fx.path(OWN).join("SKILL.md")).unwrap();
    symlink_file(
        &fx.tmp.path().join("outside/secret.txt"),
        &fx.path(OWN).join("SKILL.md"),
    );
    let error = fx.read("SKILL.md").await.unwrap_err();
    assert!(escapes(&error), "{error}");
}

#[tokio::test]
async fn a_location_that_is_a_link_is_bounded_by_what_it_links_to() {
    let fx = fixture().await;
    let shared = fx.tmp.path().join("shared/linked");
    write_skill_md(&shared, "linked", Some("elsewhere"));
    std::fs::write(fx.tmp.path().join("shared/secret.txt"), "secret").unwrap();
    symlink_file(
        &fx.tmp.path().join("shared/secret.txt"),
        &shared.join("leak.txt"),
    );
    let linked = ".kiro/skills/linked";
    std::fs::create_dir_all(fx.path(".kiro/skills")).unwrap();
    symlink_dir(&shared, &fx.path(linked));
    fx.rescan().await;

    let document = fx.read_at(linked, "SKILL.md").await.unwrap();
    assert!(document.contains("elsewhere"), "{document}");
    let tree = fx.tree(linked).await.unwrap();
    assert_eq!(paths(&tree), ["leak.txt", "SKILL.md"]);
    let error = fx.read_at(linked, "leak.txt").await.unwrap_err();
    assert!(escapes(&error), "{error}");

    // The boundary moves with the link; what it pointed to before is outside.
    std::fs::write(shared.join("before.txt"), "before").unwrap();
    let other = fx.tmp.path().join("shared/other");
    write_skill_md(&other, "linked", Some("replaced"));
    symlink_file(&shared.join("before.txt"), &other.join("before.txt"));
    remove_dir_link(&fx.path(linked));
    symlink_dir(&other, &fx.path(linked));
    assert!(fx
        .read_at(linked, "SKILL.md")
        .await
        .unwrap()
        .contains("replaced"));
    let error = fx.read_at(linked, "before.txt").await.unwrap_err();
    assert!(escapes(&error), "{error}");
}

fn remove_dir_link(link: &Path) {
    if cfg!(windows) {
        std::fs::remove_dir(link).unwrap();
    } else {
        std::fs::remove_file(link).unwrap();
    }
}

#[tokio::test]
async fn the_size_and_tree_limits_hold() {
    let fx = fixture().await;
    let limits = ResourceBudget::default_skill();
    let own = fx.path(OWN);
    let size = usize::try_from(limits.file_bytes).unwrap();
    std::fs::write(own.join("full.md"), vec![b'a'; size]).unwrap();
    std::fs::write(own.join("over.md"), vec![b'a'; size + 1]).unwrap();
    std::fs::write(own.join("binary.md"), [0xff, 0xfe]).unwrap();
    assert_eq!(fx.read("full.md").await.unwrap().len(), size);
    let error = fx.read("over.md").await.unwrap_err();
    assert!(
        matches!(error, ProjectsError::Files(CentralSkillsError::Budget(_))),
        "{error}"
    );
    let error = fx.read("binary.md").await.unwrap_err();
    assert!(
        matches!(
            error,
            ProjectsError::Files(CentralSkillsError::SkillFileNotUtf8 { .. })
        ),
        "{error}"
    );
    assert!(matches!(
        fx.read("docs").await.unwrap_err(),
        ProjectsError::Files(CentralSkillsError::NotAFile(_))
    ));

    // One level too many.
    let deep: std::path::PathBuf = (0..limits.tree_depth).map(|n| format!("d{n}")).collect();
    std::fs::create_dir_all(own.join(&deep)).unwrap();
    let error = fx.tree(OWN).await.unwrap_err();
    assert!(
        matches!(
            error,
            ProjectsError::Files(CentralSkillsError::TreeDepthExceeded { .. })
        ),
        "{error}"
    );
    std::fs::remove_dir_all(own.join("d0")).unwrap();
    assert!(fx.tree(OWN).await.is_ok());

    let many = own.join("many");
    std::fs::create_dir(&many).unwrap();
    for n in 0..limits.tree_entries {
        std::fs::File::create(many.join(n.to_string())).unwrap();
    }
    let error = fx.tree(OWN).await.unwrap_err();
    assert!(
        matches!(
            error,
            ProjectsError::Files(CentralSkillsError::TreeEntriesExceeded { .. })
        ),
        "{error}"
    );
}

#[tokio::test]
async fn unknown_projects_and_locations_are_refused() {
    let fx = fixture().await;
    let own = SkillLocationId::of(&fx.path(OWN));
    let other_root = fx.tmp.path().join("other");
    let theirs = other_root.join(".claude/skills/theirs");
    write_skill_md(&theirs, "theirs", None);
    let other = add_project_impl(&fx.pool, other_root.to_str().unwrap())
        .await
        .unwrap();
    rescan_project_impl(&fx.pool, &other.id).await.unwrap();
    let theirs = SkillLocationId::of(&theirs);
    // On disk, and never recorded.
    write_skill_md(&fx.path(".kiro/skills/new"), "new", None);
    let unrecorded = SkillLocationId::of(&fx.path(".kiro/skills/new"));

    let read = |project: String, location: SkillLocationId| {
        let pool = fx.pool.clone();
        async move {
            let file = read_project_skill_file_impl(&pool, &project, &location, "SKILL.md").await;
            let tree = list_project_skill_files_impl(&pool, &project, &location).await;
            (file.map(drop), tree.map(drop))
        }
    };
    let own_project = fx.project.id.clone();
    for result in [
        read("nobody".to_string(), own.clone()).await,
        read(String::new(), own.clone()).await,
    ] {
        for result in [result.0, result.1] {
            assert!(matches!(result, Err(ProjectsError::ProjectNotFound(_))));
        }
    }
    for result in [
        read(own_project.clone(), theirs.clone()).await,
        read(own_project.clone(), unrecorded).await,
        read(other.id.clone(), own.clone()).await,
    ] {
        for result in [result.0, result.1] {
            assert!(matches!(
                result,
                Err(ProjectsError::LocationNotInstalled(_))
            ));
        }
    }
    assert!(matches!(read(other.id, theirs).await, (Ok(()), Ok(()))));

    // Removed, although the caller still holds the id.
    remove_project_skill_location_impl(&fx.pool, &own_project, &own, ProjectLinkType::Copy)
        .await
        .unwrap();
    write_skill_md(&fx.path(OWN), "own", None);
    let (file, tree) = read(own_project, own).await;
    assert!(matches!(file, Err(ProjectsError::LocationNotInstalled(_))));
    assert!(matches!(tree, Err(ProjectsError::LocationNotInstalled(_))));
}

/// What the page can show: a reviewed reason, and never a path.
#[tokio::test]
async fn the_operations_give_a_public_reason() {
    let fx = fixture().await;
    let state = app_state(fx.pool.clone());
    let own = fx.path(OWN);
    let size = usize::try_from(ResourceBudget::default_skill().file_bytes).unwrap();
    std::fs::write(own.join("over.md"), vec![b'a'; size + 1]).unwrap();
    std::fs::write(own.join("binary.md"), [0xff, 0xfe]).unwrap();
    symlink_dir(&fx.tmp.path().join("outside"), &own.join("leak"));
    let location = SkillLocationId::of(&own);
    let read = |project: &str, path: &str| {
        let (project, path) = (project.to_string(), path.to_string());
        let (state, location) = (&state, location.clone());
        async move { api::read_project_skill_file(state, project, location, path).await }
    };
    let id = fx.project.id.as_str();
    assert!(read(id, "SKILL.md").await.is_ok());
    for (project, path, code) in [
        (id, "nothing.md", "projects.skill_file_missing"),
        (id, "docs", "projects.skill_file_missing"),
        (id, "over.md", "projects.skill_file_too_large"),
        (id, "binary.md", "projects.skill_file_invalid_utf8"),
        (id, "../secret.txt", "projects.skill_path_refused"),
        (id, "leak/secret.txt", "projects.skill_path_refused"),
        ("nobody", "SKILL.md", "resource.not_found"),
    ] {
        let error = read(project, path).await.unwrap_err();
        assert_eq!(error.code, code, "{path}");
        assert!(!error.message.contains(path), "{}", error.message);
    }

    let list = || api::list_project_skill_files(&state, id.to_string(), location.clone());
    assert!(!list().await.unwrap().is_empty());
    let depth = ResourceBudget::default_skill().tree_depth;
    let deep: std::path::PathBuf = (0..depth).map(|n| format!("d{n}")).collect();
    std::fs::create_dir_all(own.join(deep)).unwrap();
    assert_eq!(
        list().await.unwrap_err().code,
        "projects.skill_tree_too_large"
    );
    std::fs::remove_dir_all(&own).unwrap();
    assert_eq!(
        list().await.unwrap_err().code,
        "projects.skill_file_missing"
    );
    assert_eq!(
        read(id, "SKILL.md").await.unwrap_err().code,
        "projects.skill_file_missing"
    );
}
