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
use crate::views::central::Row;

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

/// Central as a library of these skills.
fn central(ids: &[&str]) -> CentralSkills {
    let row = |id: &&str| {
        let skill = serde_json::json!({
            "id": id, "uid": id, "name": id, "description": format!("About {id}"),
            "file_path": "/x", "is_central": true, "scanned_at": "", "created_at": "",
            "updated_at": "", "linked_agents": [], "shared_root_agents": [], "tags": [],
            "is_source_unknown": true
        });
        Row::new(serde_json::from_value(skill).unwrap(), None, false)
    };
    let rows: Vec<_> = ids.iter().map(row).collect();
    CentralSkills::Ready(Arc::new(Catalog::new(&rows)))
}

fn view(platform: &str, query: &str) -> Projection {
    view_with(&central(&[]), platform, query)
}

fn view_with(central: &CentralSkills, platform: &str, query: &str) -> Projection {
    let view = View {
        platform: Some(platform.to_owned().into()),
        query: query.into(),
    };
    let summaries = HashMap::from([
        ("lost".to_owned(), "Finds a way home".to_owned()),
        ("own".to_owned(), "Of the skill in Central".to_owned()),
    ]);
    let board = board(None, HashSet::new());
    project(&board, &Arc::new(summaries), central, &view)
}

fn names(projection: &Projection) -> Vec<&str> {
    let cards = cards(&projection.installed).iter();
    cards.map(|card| card.core.name.as_ref()).collect()
}

fn cards(group: &Option<Group>) -> &[ProjectCard] {
    match group {
        Some(Group::Cards(cards)) => cards,
        _ => &[],
    }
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
    assert_eq!((gone.active, names(&gone).len()), (0, 5), "an unknown row");
}

#[test]
fn the_search_reads_name_description_and_summary_of_what_is_filtered() {
    assert_eq!(names(&view(ALL, " LINK ")), ["linked"]);
    assert_eq!(names(&view(ALL, "about own")), ["own", "own"]);
    assert_eq!(names(&view(ALL, "way home")), ["lost"]);
    assert_eq!(names(&view("kiro", "about")), ["linked", "own"]);
    // A summary describes the Central skill, not the project's namesake.
    assert!(names(&view(ALL, "in central")).is_empty());
}

#[test]
fn cards_are_keyed_by_skill_and_own_ones_by_directory_too() {
    let shown = view(ALL, "");
    let shown = cards(&shown.installed);
    let keys: HashSet<_> = shown.iter().map(|card| &card.core.key).collect();
    assert_eq!(keys.len(), 5);
    assert!(keys.contains(&SharedString::from("linked")));
    let own: Vec<_> = shown.iter().filter(|c| c.core.name == "own").collect();
    for card in &own {
        assert!(card.core.key.starts_with("own@"), "{}", card.core.key);
        assert!(card.switches.is_empty());
        assert_eq!(card.installed.len(), 1);
        assert!(card.path.is_some());
    }
    let linked = shown.iter().find(|c| c.core.name == "linked").unwrap();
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

#[test]
fn what_is_not_installed_from_central_is_the_second_group() {
    // `linked` is installed; `own` only as the project's own skill.
    let library = central(&["zeta", "linked", "own", "Alpha", "old"]);
    let shown = view_with(&library, "kiro", "");
    let ids = |projection: &Projection| -> Vec<String> {
        let cards = cards(&projection.available).iter();
        cards.map(|card| card.core.key.to_string()).collect()
    };
    assert_eq!(ids(&shown), ["Alpha", "own", "zeta"], "whatever the filter");
    assert_eq!(names(&shown), ["linked", "own"]);
    for card in cards(&shown.available) {
        assert_eq!(card.origin, ProjectOrigin::Available);
        assert!(card.installed.is_empty());
        let platforms: Vec<_> = card
            .switches
            .iter()
            .map(|s| s.platform.id.as_ref())
            .collect();
        assert_eq!(platforms, ["universal-agents", "claude-code", "kiro"]);
    }
    let shown = view_with(&library, ALL, "ABOUT z");
    assert_eq!(ids(&shown), ["zeta"]);
    assert_eq!(shown.installed, Some(Group::NoMatch));
    assert_eq!(shown.blank, None);
    // Everything installed: no second group.
    assert_eq!(
        view_with(&central(&["linked", "old"]), ALL, "").available,
        None
    );
}

#[test]
fn an_occupied_place_only_changes_the_switches_of_that_skill() {
    let mut layout = layout();
    // What the core lists in .kiro: a folder for `old`, now one for `taken`.
    layout.targets[2].occupy("taken", ProjectOccupant::ProjectSkill);
    let claude = SkillsDirId::of(Path::new(&format!("{ROOT}/.claude/skills")));
    let pending = HashSet::from([("busy".to_owned(), claude)]);
    let board = Switchboard::new(Arc::new(layout), Some(Lock::Write), pending);
    let library = central(&["busy", "free", "taken"]);
    let shown = project(&board, &Default::default(), &library, &View::default());
    let states: Vec<Vec<_>> = cards(&shown.available)
        .iter()
        .map(|card| card.switches.iter().map(|s| s.state).collect())
        .collect();
    use PlatformIconState::{Busy, Occupied, Uninstalled};
    assert_eq!(
        states,
        [
            [Uninstalled, Busy, Uninstalled],
            [Uninstalled, Uninstalled, Uninstalled],
            [Uninstalled, Uninstalled, Occupied],
        ]
    );
}

#[test]
fn an_empty_group_says_why_and_only_two_make_an_empty_page() {
    let library = central(&["zeta"]);
    let shown = view_with(&library, "other", "zeta");
    assert_eq!(shown.installed, Some(Group::NoMatch));
    let nothing = view_with(&library, ALL, "nothing");
    assert_eq!(nothing.blank, Some(Blank::NoMatch));
    // The answer is not known while Central is not read.
    for central in [
        CentralSkills::Loading,
        CentralSkills::Failed(IpcError::new("input.invalid", "x", true)),
    ] {
        let shown = view_with(&central, ALL, "nothing");
        assert_eq!((shown.installed, shown.blank), (Some(Group::NoMatch), None));
    }

    let mut empty = layout();
    empty.installed.clear();
    let board = Switchboard::new(Arc::new(empty), None, HashSet::new());
    let view = |platform: &str, central| {
        let view = View {
            platform: Some(platform.to_owned().into()),
            query: String::new(),
        };
        project(&board, &Default::default(), central, &view)
    };
    let shown = view(ALL, &library);
    assert_eq!((shown.installed, shown.blank), (None, None));
    let shown = view("kiro", &library);
    assert_eq!(shown.installed, Some(Group::NoneOn("KIRO".into())));
    let shown = view("kiro", &central(&[]));
    assert_eq!(
        (shown.installed, shown.blank),
        (None, Some(Blank::NoSkills))
    );
}

#[test]
fn a_batch_takes_the_skills_each_action_applies_to() {
    let board = board(None, HashSet::new());
    let CentralSkills::Ready(catalog) = central(&["linked", "old", "new"]) else {
        unreachable!()
    };
    let own = card_key(&board.layout().installed[3]);
    let keys = [
        SharedString::from("linked"),
        own,
        "new".into(),
        "lost".into(),
    ];
    let ids = |chosen: &Chosen| -> Vec<String> {
        chosen.install.iter().map(|s| s.id.to_string()).collect()
    };

    let chosen = board.chosen(Some(&catalog), &keys);
    // `lost` is installed, but Central does not have it any more.
    assert_eq!(ids(&chosen), ["linked", "new"]);
    let leaving: Vec<_> = chosen
        .remove
        .iter()
        .map(|card| (card.skill.as_str(), card.locations.len(), card.losing))
        .collect();
    // A shared directory is one location, and only the copy has files.
    assert_eq!(leaving, [("linked", 2, 1), ("own", 1, 1), ("lost", 1, 0)]);
    // Central is not read yet: what came from there is still known.
    assert_eq!(ids(&board.chosen(None, &keys)), ["linked", "lost"]);

    let old = board.chosen(Some(&catalog), &["old".into(), "new".into()]);
    let taken = board.taken(&[chosen.install, old.install].concat());
    let slots = board.slots().iter().map(|slot| slot.id.as_ref());
    let taken: Vec<_> = slots.zip(taken).collect();
    let expected = [("universal-agents", 1), ("claude-code", 0), ("kiro", 2)];
    assert_eq!(taken, expected, "installed there, or occupied");
}
