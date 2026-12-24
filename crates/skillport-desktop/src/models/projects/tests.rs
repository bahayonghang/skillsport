use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::TestAppContext;

use skillport_core::operations::projects as api;

use super::*;

fn project(id: &str, pinned: bool, count: u32) -> ProjectDto {
    ProjectDto {
        id: id.to_string(),
        path: format!("C:/work/{id}"),
        name: id.to_string(),
        pinned,
        added_at: "2026-01-01".to_string(),
        last_scanned_at: None,
        skill_count: count,
    }
}

struct FakeSource {
    fail_pin: bool,
    rescan_gate: Arc<Mutex<bool>>,
}

impl ProjectsSource for FakeSource {
    fn details(&self, _: String) -> CoreFuture<Details> {
        Box::pin(async {
            Ok(Details {
                summaries: HashMap::from([("grow".into(), "Plant seeds".into())]),
                layout: ProjectSkillLayout {
                    installed: vec![],
                    targets: vec![],
                },
                last_scanned_at: None,
            })
        })
    }
    fn preview(&self, _: String, _: SkillLocationId) -> CoreFuture<Preview> {
        Box::pin(async { unreachable!("nothing is installed here") })
    }
    fn change(&self, _: Change) -> CoreFuture<Changed> {
        unreachable!()
    }
    fn list(&self) -> CoreFuture<Vec<ProjectDto>> {
        Box::pin(async {
            tokio::time::sleep(Duration::from_millis(2)).await;
            Ok(vec![project("a", false, 1), project("b", true, 3)])
        })
    }

    fn set_pinned(&self, _: String, _: bool) -> CoreFuture<()> {
        let fail = self.fail_pin;
        Box::pin(async move {
            if fail {
                Err(IpcError::new("input.invalid", "Pin failed.", true))
            } else {
                Ok(())
            }
        })
    }

    fn rescan(&self, id: String) -> CoreFuture<u32> {
        let gate = self.rescan_gate.clone();
        Box::pin(async move {
            while !*gate.lock().unwrap() {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            if id == "a" {
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            Ok(9)
        })
    }
}

fn create(cx: &mut TestAppContext, fail_pin: bool) -> (Entity<ProjectsModel>, Arc<Mutex<bool>>) {
    cx.executor().allow_parking();
    let gate = Arc::new(Mutex::new(false));
    let source = Arc::new(FakeSource {
        fail_pin,
        rescan_gate: gate.clone(),
    });
    let model = cx.update(|cx| ProjectsModel::create(source, cx));
    model.update(cx, |m, cx| m.set_local(true, cx));
    settle(cx, &model, |m| m.phase() == &ProjectsPhase::Ready);
    (model, gate)
}

#[track_caller]
fn settle(
    cx: &mut TestAppContext,
    model: &Entity<ProjectsModel>,
    done: impl Fn(&ProjectsModel) -> bool,
) {
    for _ in 0..300 {
        cx.run_until_parked();
        if model.read_with(cx, |m, _| done(m)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("projects model did not settle");
}

#[gpui::test]
fn rescan_marks_the_project_scanning_until_the_count_arrives(cx: &mut TestAppContext) {
    let (model, gate) = create(cx, false);
    model.update(cx, |m, cx| m.rescan("a", cx));
    model.read_with(cx, |m, _| assert!(m.is_scanning("a")));
    *gate.lock().unwrap() = true;
    settle(cx, &model, |m| !m.is_scanning("a"));
    model.read_with(cx, |m, _| assert_eq!(m.projects()[0].skill_count, 9));
}

#[gpui::test]
fn the_scanned_event_ends_the_scan(cx: &mut TestAppContext) {
    let (model, gate) = create(cx, false);
    model.update(cx, |m, cx| {
        m.rescan("b", cx);
        m.on_scanned(
            &ProjectScannedPayload {
                project_id: "b".to_string(),
                skill_count: 4,
            },
            cx,
        );
    });
    model.read_with(cx, |m, _| {
        assert!(!m.is_scanning("b"));
        assert_eq!(m.projects()[1].skill_count, 4);
    });
    *gate.lock().unwrap() = true;
    model.update(cx, |m, cx| m.rescan("a", cx));
    settle(cx, &model, |m| !m.is_scanning("a"));
    model.read_with(cx, |m, _| assert_eq!(m.projects()[1].skill_count, 4));
}

/// What is shown is from before the scan until the project is read again.
#[gpui::test]
fn a_scanned_project_cannot_be_written_before_it_is_read_back(cx: &mut TestAppContext) {
    let (model, _) = create(cx, false);
    let scanned = |id: &str| ProjectScannedPayload {
        project_id: id.to_string(),
        skill_count: 4,
    };
    model.update(cx, |m, cx| {
        m.load_skills("a", cx);
        m.on_scanned(&scanned("b"), cx);
        assert!(!m.is_scanning("b") && m.settling("b") && !m.writable("b"));
        assert!(m.writable("a"), "another project is not concerned");
    });
    settle(cx, &model, |m| m.writable("b"));
    model.read_with(cx, |m, _| assert!(m.layout("b").is_some()));
}

#[gpui::test]
fn a_pending_pin_guards_just_its_own_project(cx: &mut TestAppContext) {
    let (model, _) = create(cx, false);
    model.update(cx, |m, cx| {
        m.set_pinned("a", true, cx);
        m.set_pinned("a", false, cx);
        m.set_pinned("b", false, cx);
        assert!(m.projects()[0].pinned);
        assert!(!m.projects()[1].pinned);
    });
}

#[gpui::test]
fn a_failed_pin_is_reverted(cx: &mut TestAppContext) {
    let (model, _gate) = create(cx, true);
    model.update(cx, |m, cx| m.set_pinned("a", true, cx));
    model.read_with(cx, |m, _| assert!(m.projects()[0].pinned, "optimistic"));
    settle(cx, &model, |m| m.last_error().is_some());
    model.read_with(cx, |m, _| assert!(!m.projects()[0].pinned));
}

#[gpui::test]
fn leaving_local_drops_rows_and_late_discover_updates(cx: &mut TestAppContext) {
    let (model, gate) = create(cx, false);
    model.update(cx, |m, cx| {
        m.rescan("a", cx);
        m.reload(cx);
        m.set_local(false, cx);
        m.reload(cx);
        m.on_scanned(
            &ProjectScannedPayload {
                project_id: "a".into(),
                skill_count: 42,
            },
            cx,
        );
        m.rescan("a", cx);
    });
    *gate.lock().unwrap() = true;
    cx.run_until_parked();
    model.read_with(cx, |m, _| {
        assert!(m.projects().is_empty());
        assert!(!m.is_scanning("a"));
    });
    model.update(cx, |m, cx| m.set_local(true, cx));
    settle(cx, &model, |m| m.projects().len() == 2);
}

#[gpui::test]
fn add_tracks_discovery_even_if_the_event_arrives_before_the_reply(cx: &mut TestAppContext) {
    use skillport_core::events::{CoreEvent, RecordingEventSink};
    cx.executor().allow_parking();
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("garden");
    let file = path.join(".claude/skills/plant");
    skillport_core::test_support::write_skill_md(&file, "plant", None);
    let events = Arc::new(RecordingEventSink::default());
    // Finish first-open migrations before timing the model's scan and reply.
    let core = CoreState::new(tmp.path().join("db.sqlite"));
    let setup = core.clone();
    cx.foreground_executor()
        .block_test(skillport_core::runtime::spawn(async move {
            setup.get().await.unwrap();
        }))
        .unwrap();
    let source = Arc::new(CoreProjectsSource::new(core, events.clone()));
    let model = cx.update(|cx| ProjectsModel::create(source, cx));
    model.update(cx, |m, cx| m.set_local(true, cx));
    settle(cx, &model, |m| m.phase() == &ProjectsPhase::Ready);
    model.update(cx, |m, cx| m.add(path, cx));
    // Keep GPUI replies parked while the core scans on its runtime.
    for _ in 0..500 {
        if events
            .events()
            .iter()
            .any(|e| matches!(e, CoreEvent::ProjectScanned(_)))
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let event = events
        .events()
        .into_iter()
        .find_map(|e| match e {
            CoreEvent::ProjectScanned(p) => Some(p),
            _ => None,
        })
        .unwrap();
    assert_eq!(event.skill_count, 1);
    let id = &event.project_id;
    model.update(cx, |m, cx| m.on_scanned(&event, cx));
    settle(cx, &model, |m| {
        m.layout(id).is_some() && m.projects()[0].last_scanned_at.is_some()
    });
    model.read_with(cx, |m, _| {
        assert!(!m.is_scanning(id));
        assert_eq!(m.projects()[0].skill_count, 1);
        assert_eq!(m.layout(id).unwrap().installed[0].name, "plant");
    });
    model.update(cx, |m, cx| m.rename(id, "  Garden tools  ", cx));
    settle(cx, &model, |m| m.projects()[0].name == "Garden tools");
    model.update(cx, |m, cx| m.remove(id, false, cx));
    settle(cx, &model, |m| m.projects().is_empty());
    model.update(cx, |m, cx| m.on_scanned(&event, cx));
    model.read_with(cx, |m, _| {
        assert!(m.layout(id).is_none() && m.projects().is_empty())
    });
    assert!(file.join("SKILL.md").is_file());
}

/// How many install locations of project `id` were read.
fn located(model: &ProjectsModel, id: &str) -> Option<usize> {
    let layout = model.layout(id)?;
    Some(layout.installed.iter().map(|s| s.locations.len()).sum())
}

fn seen(location: &skillport_core::services::projects::ProjectSkillLocation) -> Seen {
    Seen {
        location: location.id.clone(),
        link_type: location.link_type,
    }
}

/// The number is the cards of the project page, whatever changed it last. The
/// sidebar, the project list and its sorting all read `skill_count`.
#[gpui::test]
fn every_change_leaves_the_same_skill_count_everywhere(cx: &mut TestAppContext) {
    use skillport_core::events::{CoreEvent, RecordingEventSink};
    use skillport_core::test_support::{seed_central_skill, set_agent_dir, write_skill_md};
    cx.executor().allow_parking();
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("garden");
    write_skill_md(&path.join(".claude/skills/own"), "own", None);
    write_skill_md(&path.join(".kiro/skills/own"), "own", None);
    let core = CoreState::new(tmp.path().join("db.sqlite"));
    let (setup, central) = (core.clone(), tmp.path().join("central"));
    cx.foreground_executor()
        .block_test(skillport_core::runtime::spawn(async move {
            let state = setup.get().await.unwrap();
            set_agent_dir(&state.db, "central", &central).await;
            seed_central_skill(&state.db, &central.join("grow"), "grow", "Garden").await;
        }))
        .unwrap();
    let events = Arc::new(RecordingEventSink::default());
    let source = Arc::new(CoreProjectsSource::new(core.clone(), events.clone()));
    let model = cx.update(|cx| ProjectsModel::create(source, cx));
    model.update(cx, |m, cx| m.set_local(true, cx));
    settle(cx, &model, |m| m.phase() == &ProjectsPhase::Ready);
    let scans = |events: &RecordingEventSink| {
        let scans = events.events().into_iter().filter_map(|event| match event {
            CoreEvent::ProjectScanned(payload) => Some(payload),
            _ => None,
        });
        scans.collect::<Vec<_>>()
    };
    let cards = |cx: &mut TestAppContext, id: &str| {
        let (core, id) = (core.clone(), id.to_owned());
        cx.foreground_executor()
            .block_test(skillport_core::runtime::spawn(async move {
                let state = core.get().await.unwrap();
                let layout = api::get_project_skill_layout(&state, id).await.unwrap();
                layout.installed.len() as u32
            }))
            .unwrap()
    };

    // Added, with the event ahead of the reply: one own skill per directory.
    model.update(cx, |m, cx| m.add(path.clone(), cx));
    for _ in 0..500 {
        if !scans(&events).is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let added = scans(&events).remove(0);
    let id = added.project_id.as_str();
    assert_eq!(added.skill_count, 2);
    model.update(cx, |m, cx| m.on_scanned(&added, cx));
    settle(cx, &model, |m| m.layout(id).is_some());
    model.read_with(cx, |m, _| assert_eq!(m.projects()[0].skill_count, 2));
    assert_eq!(cards(cx, id), 2);

    // One Central skill in three directories is one more skill.
    let agents = ["codex", "claude-code", "kiro"].map(String::from).to_vec();
    model.update(cx, |m, cx| m.install(id, "grow".into(), agents, true, cx));
    settle(cx, &model, |m| {
        located(m, id) == Some(5) && m.projects()[0].skill_count == 3
    });
    assert_eq!(cards(cx, id), 3);

    // A rescan returns and publishes that number too.
    model.update(cx, |m, cx| m.rescan(id, cx));
    settle(cx, &model, |m| !m.is_scanning(id));
    model.read_with(cx, |m, _| assert_eq!(m.projects()[0].skill_count, 3));
    assert_eq!(scans(&events).last().unwrap().skill_count, 3);
    assert_eq!(cards(cx, id), 3);

    // Still a skill of the project until its last directory is gone.
    settle(cx, &model, |m| m.writable(id) && located(m, id) == Some(5));
    for (agent, rows, count) in [("codex", 4, 3), ("claude-code", 3, 3), ("kiro", 2, 2)] {
        model.update(cx, |m, cx| {
            let layout = m.layout(id).unwrap().clone();
            let grow = layout.installed.iter().find(|s| s.skill_id == "grow");
            let mut locations = grow.unwrap().locations.iter();
            let used = |l: &&skillport_core::services::projects::ProjectSkillLocation| {
                l.members.iter().any(|member| member.agent_id == agent)
            };
            let location = seen(locations.find(used).unwrap());
            m.remove_locations(id, "grow", &[location], cx)
        });
        settle(cx, &model, |m| {
            !m.busy() && m.load_task.is_none() && located(m, id) == Some(rows)
        });
        model.read_with(cx, |m, _| assert_eq!(m.projects()[0].skill_count, count));
        assert_eq!(cards(cx, id), count);
    }
}

#[tokio::test]
async fn partial_project_install_and_removal_refresh_central_reverse_lookup() {
    use skillport_core::{
        events::NoopEventSink, operations::projects::list_projects_using_skill,
        test_support::seed_central_skill,
    };
    let tmp = tempfile::tempdir().unwrap();
    let core = CoreState::new(tmp.path().join("db.sqlite"));
    let state = core.get().await.unwrap();
    let central = tmp.path().join("central");
    skillport_core::test_support::set_agent_dir(&state.db, "central", &central).await;
    let canonical = central.join("grow");
    seed_central_skill(&state.db, &canonical, "grow", "Garden").await;
    let path = tmp.path().join("workspace");
    std::fs::create_dir(&path).unwrap();
    let project =
        skillport_core::services::projects::add_project_impl(&state.db, &path.to_string_lossy())
            .await
            .unwrap();
    let source = CoreProjectsSource::new(core, Arc::new(NoopEventSink));
    let id = project.id;
    let reply = source
        .change(Change::Install {
            id: id.clone(),
            skill: "grow".into(),
            agents: vec!["invalid".into(), "claude-code".into()],
            symlink: false,
        })
        .await
        .unwrap();
    let Changed::Installed {
        failed, installed, ..
    } = reply
    else {
        panic!()
    };
    assert_eq!(installed, 1);
    assert_eq!(failed[0].0, "invalid");
    let file = path.join(".claude/skills/grow/SKILL.md");
    assert!(file.is_file());
    let rows = source.details(id.clone()).await.unwrap().layout.installed;
    let location = &rows[0].locations[0];
    assert_eq!(location.members[0].agent_id, "claude-code");
    assert_eq!(
        list_projects_using_skill(&state, "grow".into())
            .await
            .unwrap()[0]
            .project_id,
        id
    );
    let gone = SkillLocationId::of(&path.join(".claude/skills/other"));
    let reply = source
        .change(Change::RemoveLocations {
            id: id.clone(),
            skill: rows[0].skill_id.clone(),
            seen: vec![
                Seen {
                    location: gone.clone(),
                    link_type: ProjectLinkType::Symlink,
                },
                seen(location),
            ],
        })
        .await
        .unwrap();
    let Changed::RemovedLocations { failed, .. } = reply else {
        panic!()
    };
    assert_eq!(failed.len(), 1, "one failure does not stop the others");
    assert_eq!(failed[0].0, gone);
    assert!(!file.exists());
    assert!(canonical.join("SKILL.md").is_file());
    assert!(source
        .details(id)
        .await
        .unwrap()
        .layout
        .installed
        .is_empty());
    assert!(list_projects_using_skill(&state, "grow".into())
        .await
        .unwrap()
        .is_empty());
}

#[gpui::test]
fn cached_explanations_are_available_after_scan_and_cleared_on_target_change(
    cx: &mut TestAppContext,
) {
    let (model, _) = create(cx, false);
    model.update(cx, |m, cx| m.load_skills("a", cx));
    settle(cx, &model, |m| m.layout("a").is_some());
    model.read_with(cx, |m, _| {
        assert_eq!(
            m.summaries("a").get("grow").map(String::as_str),
            Some("Plant seeds")
        )
    });
    model.update(cx, |m, cx| m.set_local(false, cx));
    model.read_with(cx, |m, _| assert!(m.summaries("a").is_empty()));
}
