//! Cards, install targets, and installing and removing by location.

use std::path::Path;

use crate::db;
use crate::test_support::{symlink_dir, write_skill_md};

use super::location_tests::Fixture;
use super::*;

impl Fixture {
    pub(super) async fn layout(&self) -> ProjectSkillLayout {
        get_project_skill_layout_impl(&self.pool, &self.project.id)
            .await
            .unwrap()
    }

    fn dir_id(&self, relative: &str) -> SkillsDirId {
        SkillsDirId::of(&self.path(relative))
    }

    fn location_id(&self, relative: &str) -> SkillLocationId {
        SkillLocationId::of(&self.path(relative))
    }

    async fn install_at(
        &self,
        skill: &str,
        dir: &str,
        method: &str,
    ) -> Result<LocationInstall, ProjectsError> {
        let id = self.dir_id(dir);
        install_project_skill_at_impl(&self.pool, &self.project.id, skill, &id, method).await
    }

    /// As the user does it: what the page read last is what is agreed to.
    async fn remove_at(&self, relative: &str) -> Result<(), ProjectsError> {
        let layout = self.layout().await;
        let id = self.location_id(relative);
        let mut locations = layout.installed.iter().flat_map(|skill| &skill.locations);
        let shown = locations.find(|location| location.id == id);
        let shown = shown.map_or(ProjectLinkType::Symlink, |location| location.link_type);
        self.remove_shown(relative, shown).await
    }

    pub(super) async fn remove_shown(
        &self,
        relative: &str,
        shown: ProjectLinkType,
    ) -> Result<(), ProjectsError> {
        let id = self.location_id(relative);
        remove_project_skill_location_impl(&self.pool, &self.project.id, &id, shown).await
    }

    /// A path as it is stored and shown.
    fn stored(&self, relative: &str) -> String {
        crate::paths::normalize_stored_path(self.path(relative).to_str().unwrap())
    }
}

fn member_ids(members: &[ProjectLocationMember]) -> Vec<&str> {
    members.iter().map(|m| m.agent_id.as_str()).collect()
}

fn visible_ids(members: &[ProjectLocationMember]) -> Vec<&str> {
    let visible = members.iter().filter(|member| member.visible);
    visible.map(|m| m.agent_id.as_str()).collect()
}

fn target<'a>(layout: &'a ProjectSkillLayout, id: &SkillsDirId) -> &'a ProjectInstallTarget {
    layout.targets.iter().find(|t| t.id == *id).unwrap()
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

#[tokio::test]
async fn installed_skills_are_grouped_into_cards() {
    let fx = Fixture::new().await;
    fx.central("alpha").await;
    fx.install("alpha", "codex", "copy").await;
    fx.record_member("alpha", "antigravity", &fx.path(".agents/skills/alpha"))
        .await;
    fx.install("alpha", "claude-code", "symlink").await;
    // The project's own skill of the same name, and one it has twice.
    write_skill_md(&fx.path(".kiro/skills/alpha"), "alpha", Some("own"));
    write_skill_md(&fx.path(".kiro/skills/beta"), "beta", Some("in kiro"));
    write_skill_md(&fx.path(".claude/skills/beta"), "beta", Some("in claude"));
    fx.rescan().await;

    let installed = fx.layout().await.installed;

    let cards: Vec<_> = installed
        .iter()
        .map(|card| (card.skill_id.as_str(), card.origin, card.locations.len()))
        .collect();
    assert_eq!(
        cards,
        [
            ("alpha", ProjectSkillOrigin::Central, 2),
            ("alpha", ProjectSkillOrigin::Project, 1),
            ("beta", ProjectSkillOrigin::Project, 1),
            ("beta", ProjectSkillOrigin::Project, 1),
        ]
    );
    assert_eq!(fx.listed_count().await as usize, installed.len());

    let shared = &installed[0].locations[0];
    assert_eq!(shared.id, fx.location_id(".agents/skills/alpha"));
    assert_eq!(shared.skills_dir, fx.dir_id(".agents/skills"));
    assert_eq!(shared.path, fx.stored(".agents/skills/alpha"));
    assert_eq!(shared.file_path, fx.stored(".agents/skills/alpha/SKILL.md"));
    assert_eq!(shared.link_type, ProjectLinkType::Copy);
    assert_eq!(shared.symlink_target, None);
    assert_eq!(shared.members.len(), 12, "{:?}", shared.members);
    assert_eq!(
        visible_ids(&shared.members),
        ["antigravity", "codex", "opencode"]
    );

    let linked = &installed[0].locations[1];
    assert_eq!(linked.path, fx.stored(".claude/skills/alpha"));
    assert_eq!(linked.link_type, ProjectLinkType::Symlink);
    assert!(linked.symlink_target.is_some());
    assert_eq!(member_ids(&linked.members), ["claude-code"]);

    let own = &installed[1].locations[0];
    assert_eq!(own.path, fx.stored(".kiro/skills/alpha"));
    assert_eq!(installed[1].description.as_deref(), Some("own"));
}

#[tokio::test]
async fn a_project_without_installs_still_has_every_target() {
    let fx = Fixture::new().await;

    let layout = fx.layout().await;

    assert!(layout.installed.is_empty());
    let mut visible: Vec<_> = layout
        .targets
        .iter()
        .filter(|target| target.visible())
        .map(|target| (target.path.clone(), target.writer_agent_id.as_str()))
        .collect();
    visible.sort();
    assert_eq!(
        visible,
        [
            (fx.stored(".agents/skills"), "codex"),
            (fx.stored(".claude/skills"), "claude-code"),
            (fx.stored(".grok/skills"), "grok"),
            (fx.stored(".kiro/skills"), "kiro"),
        ]
    );
    let shared = target(&layout, &fx.dir_id(".agents/skills"));
    assert_eq!(shared.members.len(), 12);
    assert!(shared
        .members
        .iter()
        .all(|member| db::is_universal_project_agent(&member.agent_id)));
    // Legacy directories are read, never written.
    for legacy in [".codex/skills", ".opencode/skills"] {
        let id = fx.dir_id(legacy);
        assert!(layout.targets.iter().all(|target| target.id != id));
    }
}

#[tokio::test]
async fn targets_follow_enabled_and_shown_platforms() {
    let fx = Fixture::new().await;
    for agent in ["codex", "kiro"] {
        fx.disable(agent).await;
    }
    db::update_agent_enabled(&fx.pool, "openclaw", true)
        .await
        .unwrap();
    let hide_lobster = r#"{"coding":true,"lobster":false}"#;
    let key = crate::services::agents::visibility::CATEGORY_VISIBILITY_KEY;
    db::set_setting(&fx.pool, key, hide_lobster).await.unwrap();

    let layout = fx.layout().await;

    let shared = target(&layout, &fx.dir_id(".agents/skills"));
    assert_eq!(shared.writer_agent_id, "opencode");
    assert_eq!(visible_ids(&shared.members), ["antigravity", "opencode"]);
    assert!(member_ids(&shared.members).contains(&"codex"));
    // Nobody enabled could own an install here.
    let kiro = fx.dir_id(".kiro/skills");
    assert!(layout.targets.iter().all(|target| target.id != kiro));
    // Enabled in a hidden category: a target, but not a shown one.
    let hidden = target(&layout, &fx.dir_id(".openclaw/skills"));
    assert_eq!(hidden.writer_agent_id, "openclaw");
    assert!(!hidden.visible());
}

#[tokio::test]
async fn two_links_to_one_central_skill_are_two_locations() {
    let fx = Fixture::new().await;
    let source = fx.central("linked").await;
    for dir in [".agents/skills", ".claude/skills"] {
        let done = fx.install_at("linked", dir, "symlink").await.unwrap();
        assert!(matches!(done, LocationInstall::Installed { .. }));
    }
    let links = [".agents/skills/linked", ".claude/skills/linked"];
    assert!(links.iter().all(|link| is_link(&fx.path(link))));
    assert_ne!(fx.location_id(links[0]), fx.location_id(links[1]));
    assert_eq!(fx.layout().await.installed[0].locations.len(), 2);

    fx.remove_at(links[0]).await.unwrap();

    assert!(!is_link(&fx.path(links[0])));
    assert!(fx.path(links[1]).join("SKILL.md").is_file());
    assert!(source.join("SKILL.md").is_file());
    assert_eq!(
        fx.records().await,
        [("linked".into(), "claude-code".into())]
    );
}

#[tokio::test]
async fn platform_directories_linked_to_each_other_are_one_location() {
    let fx = Fixture::new().await;
    fx.central("joined").await;
    std::fs::create_dir_all(fx.path(".agents/skills")).unwrap();
    std::fs::create_dir_all(fx.path(".claude")).unwrap();
    symlink_dir(&fx.path(".agents/skills"), &fx.path(".claude/skills"));

    let layout = fx.layout().await;
    let shared = target(&layout, &fx.dir_id(".claude/skills"));
    assert_eq!(shared.id, fx.dir_id(".agents/skills"));
    assert_eq!(shared.members.len(), 13);

    fx.install("joined", "codex", "copy").await;
    fx.record_member("joined", "claude-code", &fx.path(".claude/skills/joined"))
        .await;
    let installed = fx.layout().await.installed;
    assert_eq!((installed.len(), installed[0].locations.len()), (1, 1));
    assert_eq!(installed[0].locations[0].members.len(), 13);

    fx.remove_at(".claude/skills/joined").await.unwrap();

    assert!(!fx.path(".agents/skills/joined").exists());
    assert_eq!(fx.records().await, []);
    assert!(is_link(&fx.path(".claude/skills")), "only the skill goes");
}

#[cfg(windows)]
#[tokio::test]
async fn windows_paths_name_one_location_in_any_case_and_separator() {
    let fx = Fixture::new().await;
    write_skill_md(&fx.path(".claude/skills/Mixed"), "Mixed", None);
    fx.rescan().await;
    let path = fx.path(".claude/skills/Mixed");
    let shouted = path.to_str().unwrap().to_uppercase().replace('\\', "/");

    let id = SkillLocationId::of(Path::new(&shouted));

    assert_eq!(id, SkillLocationId::of(&path));
    assert_eq!(id, fx.layout().await.installed[0].locations[0].id);
    remove_project_skill_location_impl(&fx.pool, &fx.project.id, &id, ProjectLinkType::Copy)
        .await
        .unwrap();
    assert!(!path.exists());
}

#[tokio::test]
async fn installing_at_a_location_reports_what_it_did() {
    let fx = Fixture::new().await;
    let source = fx.central("fresh").await;

    let copied = fx.install_at("fresh", ".agents/skills", "copy").await;
    let LocationInstall::Installed {
        location,
        installed_path,
        link_type,
    } = copied.unwrap()
    else {
        panic!("the directory was free");
    };
    assert_eq!(location, fx.location_id(".agents/skills/fresh"));
    assert_eq!(installed_path, fx.stored(".agents/skills/fresh"));
    assert_eq!(link_type, ProjectLinkType::Copy);
    assert!(fx.path(".agents/skills/fresh/SKILL.md").is_file());
    assert_eq!(fx.records().await, [("fresh".into(), "codex".into())]);

    let link = fx.path(".claude/skills/fresh");
    fx.install_at("fresh", ".claude/skills", "symlink")
        .await
        .unwrap();
    assert!(is_link(&link));
    assert_eq!(
        std::fs::canonicalize(&link).unwrap(),
        std::fs::canonicalize(&source).unwrap()
    );

    // Again, with the other method: the files on disk are left alone.
    let before = fx.rows().await;
    std::fs::write(fx.path(".agents/skills/fresh/mine.txt"), "edited").unwrap();
    let again = fx.install_at("fresh", ".agents/skills", "symlink").await;
    assert_eq!(
        again.unwrap(),
        LocationInstall::AlreadyInstalled { location }
    );
    assert!(fx.path(".agents/skills/fresh/mine.txt").is_file());
    assert_eq!(fx.rows().await, before);
}

#[tokio::test]
async fn an_occupied_location_is_left_as_it_is() {
    let fx = Fixture::new().await;
    fx.central("busy").await;
    let own = fx.path(".agents/skills/busy");
    write_skill_md(&own, "busy", Some("project"));
    let elsewhere = fx.tmp.path().join("elsewhere");
    write_skill_md(&elsewhere, "busy", Some("elsewhere"));
    std::fs::create_dir_all(fx.path(".claude/skills")).unwrap();
    symlink_dir(&elsewhere, &fx.path(".claude/skills/busy"));
    fx.rescan().await;
    // Neither of these can be scanned: a plain file and a dangling link.
    std::fs::create_dir_all(fx.path(".kiro/skills")).unwrap();
    std::fs::write(fx.path(".kiro/skills/busy"), "a file").unwrap();
    std::fs::create_dir_all(fx.path(".grok/skills")).unwrap();
    symlink_dir(&fx.path("nowhere"), &fx.path(".grok/skills/busy"));
    let before = fx.rows().await;
    assert_eq!(before.len(), 2);

    for method in ["symlink", "copy"] {
        for dir in [
            ".agents/skills",
            ".claude/skills",
            ".kiro/skills",
            ".grok/skills",
        ] {
            let outcome = fx.install_at("busy", dir, method).await.unwrap();
            let path = fx.stored(&format!("{dir}/busy"));
            assert_eq!(outcome, LocationInstall::Occupied { path }, "{dir}");
        }
    }

    assert_eq!(fx.rows().await, before);
    let text = std::fs::read_to_string(own.join("SKILL.md")).unwrap();
    assert!(text.contains("project"));
    assert_eq!(
        std::fs::read_link(fx.path(".claude/skills/busy")).unwrap(),
        elsewhere
    );
    assert_eq!(
        std::fs::read_to_string(fx.path(".kiro/skills/busy")).unwrap(),
        "a file"
    );
    assert!(is_link(&fx.path(".grok/skills/busy")));
}

#[tokio::test]
async fn a_legacy_directory_can_be_removed_from_but_not_installed_into() {
    let fx = Fixture::new().await;
    fx.central("other").await;
    write_skill_md(&fx.path(".codex/skills/old"), "old", None);
    fx.rescan().await;
    let layout = fx.layout().await;
    let old = &layout.installed[0].locations[0];
    assert_eq!(old.id, fx.location_id(".codex/skills/old"));
    assert_eq!(member_ids(&old.members), ["codex"]);

    let error = fx.install_at("other", ".codex/skills", "copy").await;

    assert!(matches!(
        error,
        Err(ProjectsError::LocationNotInstallable(_))
    ));
    assert!(!fx.path(".codex/skills/other").exists());
    fx.remove_at(".codex/skills/old").await.unwrap();
    assert!(!fx.path(".codex/skills/old").exists());
    assert_eq!(fx.records().await, []);
}

#[tokio::test]
async fn a_location_of_a_disabled_platform_can_be_removed() {
    let fx = Fixture::new().await;
    fx.central("kept").await;
    fx.install("kept", "kiro", "copy").await;
    fx.disable("kiro").await;

    let layout = fx.layout().await;
    let kept = &layout.installed[0].locations[0];
    assert_eq!(member_ids(&kept.members), ["kiro"]);
    assert!(visible_ids(&kept.members).is_empty());

    fx.remove_at(".kiro/skills/kept").await.unwrap();

    assert!(!fx.path(".kiro/skills/kept").exists());
    assert_eq!(fx.records().await, []);
    let gone = fx.remove_at(".kiro/skills/kept").await;
    assert!(matches!(gone, Err(ProjectsError::LocationNotInstalled(_))));
}

#[tokio::test]
async fn a_failed_install_leaves_neither_files_nor_records() {
    let fx = Fixture::new().await;
    fx.central("fails").await;
    sqlx::query(
        "CREATE TRIGGER refuse BEFORE INSERT ON project_skill_installations
         BEGIN SELECT RAISE(ABORT, 'refused'); END",
    )
    .execute(&fx.pool)
    .await
    .unwrap();

    for method in ["symlink", "copy"] {
        let failed = fx.install_at("fails", ".claude/skills", method).await;
        assert!(failed.is_err());
        assert!(std::fs::symlink_metadata(fx.path(".claude/skills/fails")).is_err());
    }
    assert_eq!(fx.records().await, []);
}

/// The page disables a switch from this, before anyone tries to install.
#[tokio::test]
async fn targets_name_what_already_occupies_a_skill_directory() {
    let fx = Fixture::new().await;
    fx.central("busy").await;
    write_skill_md(&fx.path(".claude/skills/busy"), "busy", Some("project"));
    fx.rescan().await;
    // Nothing below is recorded: it appeared after the scan.
    std::fs::create_dir_all(fx.path(".agents/skills/busy")).unwrap();
    let elsewhere = fx.tmp.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::create_dir_all(fx.path(".kiro/skills")).unwrap();
    symlink_dir(&elsewhere, &fx.path(".kiro/skills/busy"));
    std::fs::create_dir_all(fx.path(".grok/skills")).unwrap();
    std::fs::write(fx.path(".grok/skills/busy"), "a file").unwrap();

    let layout = fx.layout().await;

    for (dir, occupant) in [
        (".claude/skills", ProjectOccupant::ProjectSkill),
        (".agents/skills", ProjectOccupant::Directory),
        (".kiro/skills", ProjectOccupant::Link),
        (".grok/skills", ProjectOccupant::File),
    ] {
        let target = target(&layout, &fx.dir_id(dir));
        assert_eq!(target.occupant("busy"), Some(occupant), "{dir}");
        assert_eq!(target.occupant("other"), None, "{dir}");
        // The answer agrees with what an install would do.
        let refused = fx.install_at("busy", dir, "symlink").await.unwrap();
        assert!(matches!(refused, LocationInstall::Occupied { .. }), "{dir}");
    }
    #[cfg(windows)]
    assert_eq!(
        target(&layout, &fx.dir_id(".kiro/skills")).occupant("BUSY"),
        Some(ProjectOccupant::Link)
    );
}
