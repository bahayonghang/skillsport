use super::*;
use gpui::{AppContext as _, Entity, TestAppContext};
use std::time::Duration;

// Spawn a fresh process: the scanner resolves its registry from HOME, and
// Central has a process-wide root. Never mutate the test runner's environment.
#[test]
fn isolated_vault_round_trip() {
    const FLAG: &str = "SKILLPORT_OBSIDIAN_TEST_ROOT";
    let Some(root) = std::env::var_os(FLAG) else {
        let tmp = tempfile::tempdir().unwrap();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child.args([
            "--exact",
            "models::obsidian::tests::isolated_vault_round_trip",
            "--nocapture",
        ]);
        for key in [FLAG, "HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA"] {
            child.env(key, tmp.path());
        }
        child.env_remove("SKILLPORT_DATA_DIR");
        assert!(child.status().unwrap().success());
        return;
    };
    let root = std::path::PathBuf::from(root);
    assert_eq!(skillport_core::paths::resolve_home_dir(), root);
    assert!(skillport_core::paths::central_skills_dir().starts_with(&root));
    let vault = root.join("Documents/Work");
    std::fs::create_dir_all(vault.join(".obsidian")).unwrap();
    let folder = vault.join(".skills/demo");
    std::fs::create_dir_all(&folder).unwrap();
    let original = "---\nname: demo\ndescription: From source\n---\n# Read me\n";
    std::fs::write(folder.join("SKILL.md"), original).unwrap();
    let core = crate::core_state::CoreState::new(root.join("fixture.sqlite"));
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let state = core.get().await.unwrap();
            let migrated = root.join("migrated");
            skillport_core::test_support::set_agent_dir(&state.db, "central", &migrated).await;
            let source = CoreSource(core);
            let Reply::Vaults(vaults) = source.run(Request::Vaults).await.unwrap() else {
                panic!()
            };
            let id = vaults[0].id.clone();
            let Reply::Skills(data) = source.run(Request::Skills(id.clone())).await.unwrap() else {
                panic!()
            };
            let row = data.rows[0].clone();
            assert!(!row.is_already_central);
            let key = SourceKey::from_skill(&id, &row);
            let Reply::Document(text) = source.run(Request::Read(key.clone())).await.unwrap()
            else {
                panic!()
            };
            assert_eq!(text, original);
            let mut stale = key.clone();
            stale.vault = "another".into();
            assert!(source.run(Request::Read(stale)).await.is_err());
            source
                .run(Request::Import(key.clone(), Destination::Central))
                .await
                .unwrap();
            let record = skillport_core::db::get_skill_by_id(&state.db, "demo")
                .await
                .unwrap()
                .unwrap();
            assert!(record.is_central);
            assert_eq!(
                std::path::Path::new(&record.file_path),
                migrated.join("demo/SKILL.md")
            );
            assert!(!skillport_core::paths::central_skills_dir()
                .join("demo")
                .exists());
            assert_eq!(
                std::fs::read_to_string(&record.file_path).unwrap(),
                original
            );
            assert!(source
                .run(Request::Import(key.clone(), Destination::Central))
                .await
                .is_err());
            let Reply::Skills(data) = source.run(Request::Skills(id.clone())).await.unwrap() else {
                panic!()
            };
            assert!(data.rows[0].is_already_central);
            // The platform imports must still originate from the vault even
            // when a same-named skill has since changed in Central.
            std::fs::write(&record.file_path, "Edited Central copy").unwrap();
            let dir = root.join("agent");
            skillport_core::test_support::set_agent_dir(&state.db, "claude-code", &dir).await;
            let dest = Destination::Platform {
                agent: "claude-code".into(),
                symlink: false,
            };
            source
                .run(Request::Import(key.clone(), dest.clone()))
                .await
                .unwrap();
            assert_eq!(
                std::fs::read_to_string(dir.join("demo/SKILL.md")).unwrap(),
                original
            );
            assert!(source
                .run(Request::Import(key.clone(), dest))
                .await
                .is_err());
            let links = skillport_core::db::get_skill_installations(&state.db, "demo")
                .await
                .unwrap();
            assert_eq!(links.len(), 1);
            assert_eq!(links[0].link_type, "copy");
            let saved = skillport_core::db::get_skill_by_id(&state.db, "demo")
                .await
                .unwrap()
                .unwrap();
            assert_eq!(saved.uid, record.uid);
            assert!(saved.is_central);

            // A nested link must never copy a document from outside the vault.
            let linked = vault.join(".skills/linked");
            std::fs::create_dir_all(&linked).unwrap();
            std::fs::write(linked.join("SKILL.md"), original).unwrap();
            let outside = root.join("outside.txt");
            std::fs::write(&outside, "Fixture outside the vault").unwrap();
            let nested = linked.join("linked.txt");
            #[cfg(windows)]
            std::os::windows::fs::symlink_file(outside, nested).unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(outside, nested).unwrap();
            let Reply::Skills(data) = source.run(Request::Skills(id.clone())).await.unwrap() else {
                panic!()
            };
            let row = data
                .rows
                .iter()
                .find(|r| std::path::Path::new(&r.dir_path) == linked)
                .unwrap();
            let key = SourceKey::from_skill(&id, row);
            assert!(source
                .run(Request::Import(key, Destination::Central))
                .await
                .is_err());
            assert!(!skillport_core::paths::central_skills_dir()
                .join("linked")
                .exists());
            assert_eq!(
                std::fs::read_to_string(folder.join("SKILL.md")).unwrap(),
                original
            );
        });
}

struct Fixture(async_channel::Sender<String>);
impl Source for Fixture {
    fn run(&self, request: Request) -> CoreFuture<Reply> {
        let reveal = self.0.clone();
        Box::pin(async move {
            match request {
                Request::Import(_, Destination::Platform { agent, .. }) if agent == "conflict" => {
                    Err(IpcError::new(
                        "internal.unexpected",
                        "Already installed.",
                        false,
                    ))
                }
                Request::Import(_, Destination::Platform { .. }) => Ok(Reply::Imported),
                Request::Read(_) | Request::Import(_, _) => unreachable!(),
                Request::Vaults => Ok(Reply::Vaults(
                    ["alpha", "beta", "failed", "slow"]
                        .map(|id| Vault {
                            id: id.into(),
                            name: id.into(),
                            path: format!("/notes/{id}"),
                            skill_count: 1,
                        })
                        .to_vec(),
                )),
                Request::Skills(id) if id == "failed" => {
                    Err(IpcError::new("internal.unexpected", "Scan failed.", true))
                }
                Request::Skills(id) if id == "slow" => std::future::pending().await,
                Request::Skills(id) => Ok(Reply::Skills(Skills {
                    rows: vec![Skill {
                        id: format!("obsidian__{id}__demo"),
                        name: "Demo".into(),
                        description: None,
                        project_name: id.clone(),
                        project_path: format!("/notes/{id}"),
                        platform_id: "obsidian".into(),
                        platform_name: "Obsidian".into(),
                        dir_path: format!("/notes/{id}/.skills/demo"),
                        file_path: format!("/notes/{id}/.skills/demo/SKILL.md"),
                        is_already_central: false,
                    }],
                    summaries: HashMap::new(),
                })),
                Request::Reveal(path) => {
                    reveal.send(path).await.unwrap();
                    Ok(Reply::Revealed)
                }
            }
        })
    }
}

#[gpui::test]
fn duplicate_submissions_are_blocked_and_batch_reports_failed_platforms(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (tx, _rx) = async_channel::unbounded();
    let model = cx.new(|_| ObsidianModel::new(Arc::new(Fixture(tx))));
    let (tx, rx) = async_channel::unbounded();
    let _subscription = cx.update(|cx| {
        cx.subscribe(&model, move |_, event: &Finished, _| {
            tx.try_send((
                event.succeeded,
                event
                    .failures
                    .iter()
                    .map(|(id, _)| id.clone())
                    .collect::<Vec<_>>(),
            ))
            .unwrap();
        })
    });
    model.update(cx, |m, cx| m.set_local(true, cx));
    settle(cx, &model, |m| m.skills().is_some());
    model.update(cx, |m, cx| {
        let targets = ["conflict", "kiro"].map(|id| Destination::Platform {
            agent: id.into(),
            symlink: true,
        });
        assert!(!m.import(
            "obsidian__alpha__demo",
            vec![targets[0].clone(), targets[0].clone()],
            cx
        ));
        assert!(!m.import(
            "obsidian__alpha__demo",
            vec![Destination::Central, targets[0].clone()],
            cx
        ));
        assert!(m.import("obsidian__alpha__demo", targets.to_vec(), cx));
        assert!(m.busy("obsidian__alpha__demo"));
        assert!(!m.import("obsidian__alpha__demo", targets.to_vec(), cx));
    });
    settle(cx, &model, |m| !m.busy("obsidian__alpha__demo"));
    assert_eq!(rx.try_recv().unwrap(), (1, vec!["conflict".to_owned()]));
    model.update(cx, |m, cx| {
        let platform = Destination::Platform {
            agent: "kiro".into(),
            symlink: true,
        };
        assert!(m.import("obsidian__alpha__demo", vec![platform], cx));
        assert_eq!(m.importing().count(), 1);
        m.set_local(false, cx);
        assert_eq!(m.importing().count(), 0);
        m.set_local(true, cx);
    });
    settle(cx, &model, |m| m.skills().is_some());
    assert!(rx.is_empty());
}

fn settle(
    cx: &mut TestAppContext,
    model: &Entity<ObsidianModel>,
    done: impl Fn(&ObsidianModel) -> bool,
) {
    for _ in 0..500 {
        cx.run_until_parked();
        if model.read_with(cx, |m, _| done(m)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("Obsidian request did not finish");
}

#[gpui::test]
fn local_vault_navigation_reveal_and_failed_scan_are_scoped_to_the_target(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (tx, rx) = async_channel::unbounded();
    let model = cx.new(|_| ObsidianModel::new(Arc::new(Fixture(tx))));
    model.update(cx, |m, cx| {
        m.set_local(true, cx);
        assert!(m.loading());
    });
    settle(cx, &model, |m| m.skills().is_some());
    model.update(cx, |m, cx| {
        assert_eq!(m.vaults.len(), 4);
        assert_eq!(m.selected().unwrap().id, "alpha");
        m.select(Some("beta".into()), cx);
        assert!(m.loading());
    });
    settle(cx, &model, |m| m.skills().is_some());
    model.update(cx, |m, cx| {
        assert_eq!(m.skills().unwrap().rows[0].id, "obsidian__beta__demo");
        m.reveal(cx);
    });
    settle(cx, &model, |_| !rx.is_empty());
    assert_eq!(rx.try_recv().unwrap(), "/notes/beta");
    model.update(cx, |m, cx| m.select(Some("failed".into()), cx));
    settle(cx, &model, |m| m.error().is_some() && !m.loading());
    model.update(cx, |m, cx| {
        m.select(Some("alpha".into()), cx);
        assert!(m.skills().is_some());
        assert!(m.error().is_none());
        m.select(Some("slow".into()), cx);
        assert!(m.loading());
        m.set_local(false, cx);
        assert!(!m.loading() && m.selected().is_none() && m.vaults.is_empty());
        assert!(m.skills().is_none() && m.error().is_none());
        m.reveal(cx);
        assert!(rx.is_empty());
    });
}
