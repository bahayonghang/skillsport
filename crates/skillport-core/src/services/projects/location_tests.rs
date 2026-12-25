//! Project skills managed by the directory they are installed in.

use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::db::{self, DbPool, Project, ProjectSkillInstallation};
use crate::events::{CoreEvent, RecordingEventSink};
use crate::test_support::{mem_pool, seed_central_skill, write_skill_md};

use super::record::{
    record_project_skill_from_central_install, ProjectRecordLocation,
    RecordProjectSkillFromCentralInstall,
};
use super::*;

/// A stored row that compares by its whole content.
#[derive(Debug, Clone)]
pub(super) struct StoredRow(pub(super) ProjectSkillInstallation);

impl PartialEq for StoredRow {
    fn eq(&self, other: &Self) -> bool {
        serde_json::to_value(&self.0).unwrap() == serde_json::to_value(&other.0).unwrap()
    }
}

impl std::ops::Deref for StoredRow {
    type Target = ProjectSkillInstallation;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

pub(super) struct Fixture {
    pub(super) tmp: TempDir,
    pub(super) pool: DbPool,
    pub(super) project: Project,
}

impl Fixture {
    pub(super) async fn new() -> Self {
        let tmp = TempDir::new().unwrap();
        let pool = mem_pool().await;
        let root = tmp.path().join("workspace");
        std::fs::create_dir_all(&root).unwrap();
        let project = add_project_impl(&pool, root.to_str().unwrap())
            .await
            .unwrap();
        Self { tmp, pool, project }
    }

    pub(super) fn path(&self, relative: &str) -> PathBuf {
        PathBuf::from(&self.project.path).join(relative)
    }

    pub(super) async fn central(&self, id: &str) -> PathBuf {
        let dir = self.tmp.path().join("central").join(id);
        seed_central_skill(&self.pool, &dir, id, "From Central").await;
        dir
    }

    pub(super) async fn install(&self, skill: &str, agent: &str, method: &str) {
        install_skill_to_project_impl(&self.pool, &self.project.id, skill, agent, method)
            .await
            .unwrap();
    }

    /// Central's batch install to several members of one shared directory:
    /// the first copies the files, the others only add their record.
    pub(super) async fn record_member(&self, skill: &str, agent: &str, dir: &Path) {
        record_project_skill_from_central_install(
            &self.pool,
            RecordProjectSkillFromCentralInstall {
                skill_id: skill,
                agent_id: agent,
                project_path: &self.project.path,
                location: ProjectRecordLocation::Local,
                installed_path: dir.to_str().unwrap(),
                link_type: "copy",
                symlink_target: None,
                fs_changed: false,
                previous_symlink_target: None,
            },
        )
        .await
        .unwrap();
    }

    /// `(skill, agent)` as read back, sorted.
    pub(super) async fn records(&self) -> Vec<(String, String)> {
        let mut rows: Vec<_> = get_project_skills_impl(&self.pool, &self.project.id)
            .await
            .unwrap()
            .into_iter()
            .map(|row| (row.skill_id, row.agent_id))
            .collect();
        rows.sort();
        rows
    }

    /// Full rows as stored, by `(skill, agent)`.
    pub(super) async fn rows(&self) -> Vec<StoredRow> {
        let mut rows = db::list_project_skill_installations(&self.pool, &self.project.id)
            .await
            .unwrap();
        rows.sort_by(|a, b| (&a.skill_id, &a.agent_id).cmp(&(&b.skill_id, &b.agent_id)));
        rows.into_iter().map(StoredRow).collect()
    }

    pub(super) async fn descriptions(&self) -> Vec<String> {
        let rows = self.rows().await;
        rows.iter()
            .filter_map(|row| row.description.clone())
            .collect()
    }

    pub(super) async fn rescan(&self) -> usize {
        rescan_project_impl(&self.pool, &self.project.id)
            .await
            .unwrap()
    }

    /// The number the project list, the sidebar and its sorting show.
    pub(super) async fn listed_count(&self) -> u32 {
        list_projects_impl(&self.pool).await.unwrap()[0].skill_count
    }

    pub(super) async fn disable(&self, agent: &str) {
        db::update_agent_enabled(&self.pool, agent, false)
            .await
            .unwrap();
    }

    pub(super) async fn uninstall(&self, skill: &str, agent: &str) -> Result<(), ProjectsError> {
        uninstall_skill_from_project_impl(&self.pool, &self.project.id, skill, agent).await
    }
}

#[tokio::test]
async fn removing_a_shared_directory_clears_every_platform_record() {
    let fx = Fixture::new().await;
    fx.central("shared").await;
    let dir = fx.path(".agents/skills/shared");
    fx.install("shared", "codex", "copy").await;
    fx.record_member("shared", "antigravity", &dir).await;
    assert_eq!(fx.records().await.len(), 2);

    fx.uninstall("shared", "codex").await.unwrap();

    assert!(!dir.exists(), "the shared directory is deleted");
    assert_eq!(fx.records().await, [], "no record may outlive its files");
}

#[tokio::test]
async fn any_sharing_platform_id_removes_the_shared_directory() {
    let fx = Fixture::new().await;
    fx.central("shared").await;
    fx.install("shared", "codex", "copy").await;

    fx.uninstall("shared", "antigravity").await.unwrap();

    assert!(!fx.path(".agents/skills/shared").exists());
    assert_eq!(fx.records().await, []);
}

#[tokio::test]
async fn a_failed_removal_restores_every_record_and_returns_the_original_error() {
    let fx = Fixture::new().await;
    fx.central("shared").await;
    let dir = fx.path(".agents/skills/shared");
    fx.install("shared", "codex", "copy").await;
    fx.record_member("shared", "antigravity", &dir).await;
    let before = fx.rows().await;
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::write(&dir, "not a skill directory").unwrap();

    let error = fx.uninstall("shared", "codex").await.unwrap_err();

    assert!(matches!(error, ProjectsError::Io { .. }), "{error}");
    assert_eq!(fx.rows().await, before);
    assert!(dir.is_file());
}

#[tokio::test]
async fn an_unreadable_target_is_a_failed_removal_not_a_missing_directory() {
    let fx = Fixture::new().await;
    fx.central("locked").await;
    fx.install("locked", "claude-code", "copy").await;
    // Every platform refuses to stat a name this long, and not with NotFound.
    let unreadable = fx.path(".claude/skills").join("x".repeat(300));
    sqlx::query("UPDATE project_skill_installations SET installed_path = ?")
        .bind(unreadable.to_str().unwrap())
        .execute(&fx.pool)
        .await
        .unwrap();
    let before = fx.rows().await;

    let error = fx.uninstall("locked", "claude-code").await.unwrap_err();

    assert!(matches!(error, ProjectsError::Io { .. }), "{error}");
    assert_eq!(fx.rows().await, before);
}

#[tokio::test]
async fn a_missing_directory_only_clears_its_records() {
    let fx = Fixture::new().await;
    fx.central("gone").await;
    let dir = fx.path(".agents/skills/gone");
    fx.install("gone", "codex", "copy").await;
    fx.record_member("gone", "antigravity", &dir).await;
    std::fs::remove_dir_all(&dir).unwrap();

    fx.uninstall("gone", "codex").await.unwrap();

    assert_eq!(fx.records().await, []);
}

#[tokio::test]
async fn a_dangling_link_is_removed_with_its_record() {
    let fx = Fixture::new().await;
    let source = fx.central("dangling").await;
    fx.install("dangling", "claude-code", "symlink").await;
    std::fs::remove_dir_all(&source).unwrap();
    let link = fx.path(".claude/skills/dangling");
    assert!(std::fs::symlink_metadata(&link).is_ok() && !link.exists());

    fx.uninstall("dangling", "claude-code").await.unwrap();

    assert!(std::fs::symlink_metadata(&link).is_err(), "link is deleted");
    assert_eq!(fx.records().await, []);
}

#[tokio::test]
async fn removing_the_canonical_copy_reveals_the_legacy_one() {
    let fx = Fixture::new().await;
    let canonical = fx.path(".agents/skills/twice");
    let legacy = fx.path(".codex/skills/twice");
    write_skill_md(&canonical, "twice", Some("canonical"));
    write_skill_md(&legacy, "twice", Some("legacy"));
    assert_eq!(fx.rescan().await, 1);
    assert_eq!(fx.descriptions().await, ["canonical"]);

    fx.uninstall("twice", "codex").await.unwrap();

    assert!(!canonical.exists() && legacy.exists());
    assert_eq!(fx.descriptions().await, ["legacy"]);

    fx.uninstall("twice", "codex").await.unwrap();
    assert!(!legacy.exists());
    assert_eq!(fx.records().await, []);
}

#[tokio::test]
async fn rescan_keeps_a_disabled_platform_while_its_directory_exists() {
    let fx = Fixture::new().await;
    fx.central("kept").await;
    fx.install("kept", "kiro", "symlink").await;
    // Never registered, so a disabled platform must not bring it in.
    write_skill_md(&fx.path(".kiro/skills/stray"), "stray", None);
    fx.disable("kiro").await;

    assert_eq!(fx.rescan().await, 1);
    assert_eq!(fx.records().await, [("kept".into(), "kiro".into())]);

    let link = fx.path(".kiro/skills/kept");
    std::fs::remove_dir(&link)
        .or_else(|_| std::fs::remove_file(&link))
        .unwrap();
    assert_eq!(fx.rescan().await, 0);
    assert_eq!(fx.records().await, []);
}

#[tokio::test]
async fn rescan_keeps_the_central_origin_of_a_copy_under_another_member() {
    let fx = Fixture::new().await;
    fx.central("copied").await;
    // Registered by one member; a scan records the directory as `codex`.
    fx.install("copied", "antigravity", "copy").await;
    write_skill_md(&fx.path(".agents/skills/own"), "own", None);

    fx.rescan().await;

    let origins: Vec<_> = fx
        .rows()
        .await
        .into_iter()
        .map(|StoredRow(row)| (row.skill_id, row.agent_id, row.source_origin))
        .collect();
    assert_eq!(
        origins,
        [
            ("copied".into(), "codex".into(), "central".into()),
            ("own".into(), "codex".into(), "project".into()),
        ]
    );
}

#[tokio::test]
async fn project_counts_are_skills_not_platform_records() {
    let fx = Fixture::new().await;
    fx.central("linked").await;
    fx.install("linked", "claude-code", "symlink").await;
    fx.install("linked", "codex", "symlink").await;
    fx.install("linked", "kiro", "symlink").await;
    assert_eq!(fx.records().await.len(), 3);
    assert_eq!(
        fx.listed_count().await,
        1,
        "one Central skill, three places"
    );

    // Own skills are one per directory, and apart from the Central one.
    write_skill_md(&fx.path(".claude/skills/own"), "own", Some("a"));
    write_skill_md(&fx.path(".kiro/skills/own"), "own", Some("b"));
    let events = RecordingEventSink::default();
    let rescanned = rescan_project_and_notify(&fx.pool, &fx.project.id, &events)
        .await
        .unwrap();
    let CoreEvent::ProjectScanned(event) = events.events().remove(0) else {
        panic!("a finished rescan reports its count");
    };
    assert_eq!((rescanned, event.skill_count), (3, 3));
    assert_eq!(fx.listed_count().await, 3);

    fx.uninstall("linked", "claude-code").await.unwrap();
    assert_eq!(fx.listed_count().await, 3, "still installed elsewhere");
    fx.uninstall("own", "kiro").await.unwrap();
    assert_eq!(fx.listed_count().await, 2);
    assert!(fx.path(".claude/skills/own/SKILL.md").is_file());
}
