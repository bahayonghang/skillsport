use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use skillport_core::services::projects::{
    ProjectInstallTarget, ProjectInstalledSkill, ProjectLinkType, ProjectLocationMember,
    ProjectOccupant, ProjectSkillLayout, ProjectSkillLocation, ProjectSkillOrigin, SkillLocationId,
    SkillsDirId,
};

use super::*;
use crate::ui::PlatformIconState;

const ROOT: &str = "Z:/nowhere/garden";

fn member(id: &str, visible: bool) -> ProjectLocationMember {
    ProjectLocationMember {
        agent_id: id.into(),
        display_name: id.to_uppercase(),
        visible,
    }
}

fn target(dir: &str, members: Vec<ProjectLocationMember>) -> ProjectInstallTarget {
    let path = format!("{ROOT}/{dir}/skills");
    let writer = members[0].agent_id.clone();
    ProjectInstallTarget::new(SkillsDirId::of(Path::new(&path)), path, writer, members)
}

fn location(
    dir: &str,
    skill: &str,
    link_type: ProjectLinkType,
    members: Vec<ProjectLocationMember>,
) -> ProjectSkillLocation {
    let parent = format!("{ROOT}/{dir}/skills");
    let path = format!("{parent}/{skill}");
    ProjectSkillLocation {
        id: SkillLocationId::of(Path::new(&path)),
        skills_dir: SkillsDirId::of(Path::new(&parent)),
        file_path: format!("{path}/SKILL.md"),
        path,
        link_type,
        symlink_target: None,
        members,
    }
}

fn skill(
    id: &str,
    origin: ProjectSkillOrigin,
    locations: Vec<ProjectSkillLocation>,
) -> ProjectInstalledSkill {
    ProjectInstalledSkill {
        skill_id: id.into(),
        name: id.into(),
        description: Some(format!("About {id}")),
        origin,
        locations,
    }
}

fn shared() -> Vec<ProjectLocationMember> {
    vec![member("codex", true), member("cursor", true)]
}

use ProjectLinkType::{Copy, Symlink};
use ProjectSkillOrigin::{Central, Project};

/// `linked` everywhere, `old` only in a directory of the past, `lost` on a
/// hidden platform, `own` twice.
fn layout() -> ProjectSkillLayout {
    let mut kiro = target(".kiro", vec![member("kiro", true)]);
    kiro.occupy("old", ProjectOccupant::Directory);
    ProjectSkillLayout {
        targets: vec![
            target(".claude", vec![member("claude-code", true)]),
            target(".agents", shared()),
            kiro,
            target(".trae", vec![member("trae", false)]),
        ],
        installed: vec![
            skill(
                "linked",
                Central,
                vec![
                    location(".kiro", "linked", Copy, vec![member("kiro", true)]),
                    location(".agents", "linked", Symlink, shared()),
                ],
            ),
            skill(
                "old",
                Central,
                vec![location(
                    ".codex",
                    "old",
                    Symlink,
                    vec![member("codex", true)],
                )],
            ),
            skill(
                "lost",
                Central,
                vec![location(
                    ".trae",
                    "lost",
                    Symlink,
                    vec![member("trae", false)],
                )],
            ),
            skill(
                "own",
                Project,
                vec![location(".kiro", "own", Copy, vec![member("kiro", true)])],
            ),
            skill(
                "own",
                Project,
                vec![location(
                    ".claude",
                    "own",
                    Symlink,
                    vec![member("claude-code", true)],
                )],
            ),
        ],
    }
}

fn board(lock: Option<Lock>, pending: HashSet<(String, SkillsDirId)>) -> Switchboard {
    Switchboard::new(Arc::new(layout()), lock, pending)
}

fn view(platform: &str, query: &str) -> Projection {
    let view = View {
        platform: Some(platform.to_owned().into()),
        query: query.into(),
    };
    let summaries = HashMap::from([
        ("lost".to_owned(), "Finds a way home".to_owned()),
        ("own".to_owned(), "Of the skill in Central".to_owned()),
    ]);
    project(&board(None, HashSet::new()), &Arc::new(summaries), &view)
}

fn names(projection: &Projection) -> Vec<&str> {
    let cards = projection.cards.iter();
    cards.map(|card| card.core.name.as_ref()).collect()
}

fn ids(switches: &[Switch]) -> Vec<&str> {
    switches.iter().map(|s| s.platform.id.as_ref()).collect()
}

#[test]
fn the_filter_keeps_empty_platforms_and_counts_a_skill_once_per_row() {
    let shown = view(ALL, "");
    let rows: Vec<_> = shown
        .facets
        .iter()
        .map(|facet| (facet.id.as_ref(), facet.count))
        .collect();
    assert_eq!(
        rows,
        [
            ("all", 5),
            // The old .codex directory counts where Codex is.
            ("universal-agents", 2),
            ("claude-code", 1),
            ("kiro", 2),
            ("other", 1),
        ]
    );
    assert_eq!(names(&view("universal-agents", "")), ["linked", "old"]);
    assert_eq!(names(&view("other", "")), ["lost"]);
    let gone = view("trae", "");
    assert_eq!((gone.active, gone.cards.len()), (0, 5), "an unknown row");
}

#[test]
fn the_search_reads_name_description_and_summary_of_what_is_filtered() {
    assert_eq!(names(&view(ALL, " LINK ")), ["linked"]);
    assert_eq!(names(&view(ALL, "about own")), ["own", "own"]);
    assert_eq!(names(&view(ALL, "way home")), ["lost"]);
    assert_eq!(names(&view("kiro", "about")), ["linked", "own"]);
    // A summary describes the Central skill, not the project's namesake.
    assert!(view(ALL, "in central").cards.is_empty());
}

#[test]
fn cards_are_keyed_by_skill_and_own_ones_by_directory_too() {
    let shown = view(ALL, "");
    let keys: HashSet<_> = shown.cards.iter().map(|card| &card.core.key).collect();
    assert_eq!(keys.len(), 5);
    assert!(keys.contains(&SharedString::from("linked")));
    let own: Vec<_> = shown
        .cards
        .iter()
        .filter(|c| c.core.name == "own")
        .collect();
    for card in &own {
        assert!(card.core.key.starts_with("own@"), "{}", card.core.key);
        assert!(card.switches.is_empty());
        assert_eq!(card.installed.len(), 1);
        assert!(card.path.is_some());
    }
    let linked = shown
        .cards
        .iter()
        .find(|c| c.core.name == "linked")
        .unwrap();
    // The List dots stand for these two.
    let installed: Vec<_> = linked.installed.iter().map(|p| p.id.as_ref()).collect();
    assert_eq!(installed, ["universal-agents", "kiro"]);
    assert_eq!(linked.switches.len(), 3);
}

#[test]
fn a_switch_installs_removes_or_says_why_it_cannot() {
    let board = board(None, HashSet::new());
    let linked = board.installed("linked");
    let switches = board.switches("linked", linked);
    assert_eq!(ids(&switches), ["universal-agents", "claude-code", "kiro"]);
    let states: Vec<_> = switches.iter().map(|s| s.state).collect();
    use PlatformIconState::{Installed, Occupied, Uninstalled};
    assert_eq!(states, [Installed, Uninstalled, Installed]);
    assert!(switches[0].hint().contains("CODEX") && switches[0].hint().contains("CURSOR"));
    assert!(matches!(&switches[0].op, Op::Remove(place) if !place.ask));
    assert!(matches!(&switches[1].op, Op::Install(_)));
    assert!(matches!(&switches[2].op, Op::Remove(place) if place.ask));

    // What is not recorded blocks the switch; the old directory adds one.
    let switches = board.switches("old", board.installed("old"));
    assert_eq!(
        ids(&switches),
        ["universal-agents", "claude-code", "kiro", "codex"]
    );
    assert_eq!(switches[2].state, Occupied);
    assert!(!switches[2].enabled() && switches[2].op == Op::Blocked);
    assert!(matches!(&switches[3].op, Op::Remove(place) if !place.ask));

    // A hidden platform only has a switch while the skill is there.
    let lost = board.switches("lost", board.installed("lost"));
    assert_eq!(ids(&lost)[3], "trae");
    assert!(matches!(&lost[3].op, Op::Remove(place) if place.ask));
    assert_eq!(board.switches("lost", None).len(), 3);
}

#[test]
fn removing_a_skill_names_every_place_and_what_happens_there() {
    let board = board(None, HashSet::new());
    let places = board.removal(board.installed("linked").unwrap());
    let platforms: Vec<_> = places.iter().map(|p| p.members.as_ref()).collect();
    assert_eq!(platforms, ["CODEX, CURSOR", "KIRO"]);
    assert_ne!(places[0].consequences, places[1].consequences);
    // A hidden platform is one more consequence, not one more question.
    let lost = board.removal(board.installed("lost").unwrap());
    assert_eq!((lost.len(), lost[0].consequences.len()), (1, 2));
}

#[test]
fn a_write_shows_on_its_own_switch_and_locks_the_others() {
    let claude = SkillsDirId::of(Path::new(&format!("{ROOT}/.claude/skills")));
    let pending = HashSet::from([("linked".to_owned(), claude)]);
    let board = board(Some(Lock::Write), pending);
    let switches = board.switches("linked", board.installed("linked"));
    assert_eq!(switches[1].state, PlatformIconState::Busy);
    assert!(switches.iter().all(|switch| !switch.enabled()));
    let reason = board.lock_reason().unwrap();
    assert!(switches[0].status.contains(reason.as_ref()));
    assert!(!switches[1].status.contains(reason.as_ref()));
    let other = board.switches("old", board.installed("old"));
    assert!(other.iter().all(|s| s.state != PlatformIconState::Busy));
}
