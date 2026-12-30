//! Navigation, local search, document reading and both imports through AppShell.
mod support;
use gpui::{Modifiers, TestAppContext, VisualTestContext};
use skillport_core::{
    paths, runtime,
    services::obsidian::{ObsidianSkill, ObsidianVault},
    test_support,
};
use skillport_desktop::{
    core_state::CoreState,
    models::{
        core_future::CoreFuture,
        detail::DetailServices,
        obsidian::{Destination, Reply, Request, Skills, Source},
    },
    shell::route::Route,
};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use support::{
    shell::{mount_shell_with, ShellOptions},
    ui::{click, press, redraw},
};

#[derive(Default)]
struct Inventory {
    copied: AtomicBool,
    central: AtomicBool,
}
struct Vaults(Arc<Inventory>);
impl Source for Vaults {
    fn run(&self, r: Request) -> CoreFuture<Reply> {
        let inventory = self.0.clone();
        Box::pin(async move {
            Ok(match r {
                Request::Vaults => Reply::Vaults(
                    ["a", "b"]
                        .map(|id| ObsidianVault {
                            id: id.into(),
                            name: id.into(),
                            skill_count: 1,
                            path: format!("/notes/{id}"),
                        })
                        .to_vec(),
                ),
                Request::Skills(id) => Reply::Skills(Skills {
                    rows: vec![ObsidianSkill {
                        id: format!("{id}-lint"),
                        name: "Lint".into(),
                        description: Some("Review code".into()),
                        file_path: format!("/notes/{id}/.skills/lint/SKILL.md"),
                        dir_path: format!("/notes/{id}/.skills/lint"),
                        platform_id: "obsidian".into(),
                        platform_name: "Obsidian".into(),
                        project_path: format!("/notes/{id}"),
                        project_name: id,
                        is_already_central: inventory.central.load(Ordering::Acquire),
                    }],
                    summaries: Default::default(),
                }),
                Request::Read(key) if key.id == "b-lint" => Reply::Document("# Reviewer".into()),
                Request::Import(key, Destination::Central) if key.id == "b-lint" => {
                    inventory.central.store(true, Ordering::Release);
                    Reply::Imported
                }
                Request::Import(
                    key,
                    Destination::Platform {
                        agent,
                        symlink: false,
                    },
                ) if agent == "kiro" && key.id == "b-lint" => {
                    inventory.copied.store(true, Ordering::Release);
                    Reply::Imported
                }
                _ => panic!("unexpected source action"),
            })
        })
    }
}

static FONT_SCALE_LOCK: std::sync::RwLock<()> = std::sync::RwLock::new(());

fn wait(cx: &mut VisualTestContext, tag: &'static str) {
    for _ in 0..300 {
        redraw(cx);
        if cx.debug_bounds(tag).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("Missing: {tag}");
}
fn tap(cx: &mut VisualTestContext, tag: &'static str) {
    wait(cx, tag);
    let p = cx.debug_bounds(tag).unwrap().center();
    click(cx, p.x, p.y);
}

#[gpui::test]
fn navigate_search_read_and_import_a_vault_skill(cx: &mut TestAppContext) {
    let _font = FONT_SCALE_LOCK.read().unwrap_or_else(|e| e.into_inner());
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    paths::set_app_data_dir_override(dir.path()).unwrap();
    let core = CoreState::pending();
    let state = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = test_support::app_state(test_support::mem_pool_single_conn().await);
            for agent in skillport_core::db::get_all_agents(&state.db).await.unwrap() {
                let root = if agent.id == "central" {
                    paths::central_skills_dir()
                } else {
                    paths::app_data_dir()
                        .join("obsidian-platforms")
                        .join(&agent.id)
                };
                test_support::set_agent_dir(&state.db, &agent.id, &root).await;
            }
            test_support::seed_central_skill(
                &state.db,
                &paths::central_skills_dir().join("lint"),
                "lint",
                "Central lint review",
            )
            .await;
            state
        }))
        .unwrap();
    assert!(core.install(state));
    let result = Arc::new(Inventory::default());
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core.clone()),
            obsidian: Some(Arc::new(Vaults(result.clone()))),
            ..Default::default()
        },
    );
    support::shell::settle(cx, |cx| h.central.read(cx).library().is_some());
    cx.update(|_, cx| {
        DetailServices::install(
            core,
            h.platforms.clone(),
            h.central.clone(),
            h.target.clone(),
            cx,
        )
    });
    tap(cx, "nav-obsidian");
    wait(cx, "skill-card-a-lint");
    tap(cx, "vault-b");
    wait(cx, "skill-card-b-lint");
    assert_eq!(
        h.view.read_with(cx, |s, _| s.route().clone()),
        Route::Vault("b".into())
    );
    tap(cx, "vault-search");
    cx.simulate_input("missing");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(50));
    tap(cx, "vault-clear");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(50));
    tap(cx, "skill-card-name-b-lint");
    wait(cx, "vault-markdown");
    press(cx, "escape");
    wait(cx, "skill-card-b-lint");
    let pos = cx.debug_bounds("skill-card-b-lint").unwrap().center();
    cx.simulate_mouse_move(pos, None, Modifiers::default());
    tap(cx, "skill-card-action-b-lint-1");
    tap(cx, "vault-platform-kiro");
    tap(cx, "vault-copy");
    tap(cx, "vault-install");
    support::shell::settle(cx, |_| result.copied.load(Ordering::Acquire));
    for _ in 0..200 {
        redraw(cx);
        if support::ui::modal_ids(cx).is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(support::ui::modal_ids(cx).is_empty());
    tap(cx, "skill-card-action-b-lint-0");
    support::shell::settle(cx, |_| result.central.load(Ordering::Acquire));
    wait(cx, "skill-card-b-lint");
    // Once imported into Central, clicking the vault skill opens the shared centered Skill Detail modal.
    tap(cx, "skill-card-name-b-lint");
    wait(cx, "skill-markdown");
    assert_eq!(support::ui::modal_ids(cx), ["skill-detail"]);
    let detail_surface = cx.debug_bounds("modal-surface").unwrap();
    let detail_header = cx.debug_bounds("detail-modal-header").unwrap();
    assert!(
        (detail_header.origin.y - detail_surface.origin.y).abs() <= gpui::px(2.),
        "central-linked obsidian detail modal must have a single merged header"
    );
    assert!(
        (detail_surface.origin.x - (gpui::px(1200.) - detail_surface.right())).abs()
            <= gpui::px(2.),
        "central-linked obsidian detail modal must be centered: {detail_surface:?}"
    );
    wait(cx, "detail-modal-install");
    tap(cx, "detail-modal-install");
    wait(cx, "central-confirm");
    assert_eq!(
        support::ui::modal_ids(cx),
        ["skill-detail", "central-manage"]
    );
    press(cx, "escape");
    assert_eq!(support::ui::modal_ids(cx), ["skill-detail"]);
    press(cx, "enter");
    wait(cx, "central-confirm");
    assert_eq!(
        support::ui::modal_ids(cx),
        ["skill-detail", "central-manage"]
    );
    press(cx, "escape");
    assert_eq!(support::ui::modal_ids(cx), ["skill-detail"]);
    press(cx, "escape");
    wait(cx, "skill-card-b-lint");
    press(cx, "alt-left");
    assert_eq!(
        h.view.read_with(cx, |s, _| s.route().clone()),
        Route::Obsidian
    );
    wait(cx, "skill-card-a-lint");
}

struct BusyVaults {
    import_started: Arc<AtomicBool>,
    import_count: Arc<std::sync::atomic::AtomicUsize>,
    imported: Arc<AtomicBool>,
    release: Arc<std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>>,
}

impl Source for BusyVaults {
    fn run(&self, r: Request) -> CoreFuture<Reply> {
        let import_started = self.import_started.clone();
        let import_count = self.import_count.clone();
        let imported = self.imported.clone();
        let release = self.release.clone();
        Box::pin(async move {
            Ok(match r {
                Request::Vaults => Reply::Vaults(vec![ObsidianVault {
                    id: "a".into(),
                    name: "Vault A".into(),
                    skill_count: 1,
                    path: "/notes/a".into(),
                }]),
                Request::Skills(id) => Reply::Skills(Skills {
                    rows: vec![ObsidianSkill {
                        id: format!("{id}-lint"),
                        name: "Lint".into(),
                        description: Some("Review code".into()),
                        file_path: format!("/notes/{id}/.skills/lint/SKILL.md"),
                        dir_path: format!("/notes/{id}/.skills/lint"),
                        platform_id: "obsidian".into(),
                        platform_name: "Obsidian".into(),
                        project_path: format!("/notes/{id}"),
                        project_name: id,
                        is_already_central: imported.load(Ordering::Acquire),
                    }],
                    summaries: Default::default(),
                }),
                Request::Read(key) if key.id == "a-lint" => {
                    Reply::Document("# Busy Reviewer".into())
                }
                Request::Import(key, Destination::Central) if key.id == "a-lint" => {
                    import_count.fetch_add(1, Ordering::AcqRel);
                    let (tx, rx) = tokio::sync::oneshot::channel();
                    *release.lock().unwrap() = Some(tx);
                    import_started.store(true, Ordering::Release);
                    let _ = rx.await;
                    imported.store(true, Ordering::Release);
                    Reply::Imported
                }
                _ => panic!("unexpected source action"),
            })
        })
    }
}

#[gpui::test]
fn busy_obsidian_card_allows_whole_card_detail_while_locking_write_actions(
    cx: &mut TestAppContext,
) {
    let _font = FONT_SCALE_LOCK.read().unwrap_or_else(|e| e.into_inner());
    cx.executor().allow_parking();
    let import_started = Arc::new(AtomicBool::new(false));
    let import_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let imported = Arc::new(AtomicBool::new(false));
    let release = Arc::new(std::sync::Mutex::new(None));
    let source = Arc::new(BusyVaults {
        import_started: import_started.clone(),
        import_count: import_count.clone(),
        imported: imported.clone(),
        release: release.clone(),
    });
    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            obsidian: Some(source),
            ..Default::default()
        },
    );

    tap(cx, "nav-obsidian");
    wait(cx, "skill-card-a-lint");

    // Start importing to Central and hold the import in flight so the card stays busy.
    tap(cx, "skill-card-action-a-lint-0");
    support::shell::settle(cx, |_| import_started.load(Ordering::Acquire));
    assert_eq!(import_count.load(Ordering::Acquire), 1);

    // While busy: clicking write actions (Central / Platform) stays locked and opens no modal.
    tap(cx, "skill-card-action-a-lint-0");
    let row = cx.debug_bounds("skill-card-a-lint").unwrap();
    cx.simulate_mouse_move(row.center(), None, Modifiers::default());
    tap(cx, "skill-card-action-a-lint-1");
    assert!(
        support::ui::modal_ids(cx).is_empty(),
        "write actions must stay locked while busy importing"
    );
    assert_eq!(import_count.load(Ordering::Acquire), 1);

    // While busy in List view: plain click on non-control card body opens read-only detail.
    let name = cx.debug_bounds("skill-card-name-a-lint").unwrap();
    let actions = cx.debug_bounds("skill-card-actions-a-lint").unwrap();
    let body_x = (name.right() + actions.left()) / 2.;
    click(cx, body_x, row.center().y);
    wait(cx, "vault-markdown");
    assert_eq!(support::ui::modal_ids(cx), ["vault-document"]);
    press(cx, "escape");
    assert!(support::ui::modal_ids(cx).is_empty());

    // Closing returns keyboard focus to the card, not to a busy write action.
    press(cx, "enter");
    wait(cx, "vault-markdown");
    assert_eq!(support::ui::modal_ids(cx), ["vault-document"]);
    press(cx, "escape");
    assert!(support::ui::modal_ids(cx).is_empty());

    // Switch to Grid view while still busy: write action stays locked, card body opens detail.
    tap(cx, "vault-mode-1");
    wait(cx, "skill-card-summary-a-lint");
    tap(cx, "skill-card-action-a-lint-0");
    assert!(
        support::ui::modal_ids(cx).is_empty(),
        "busy primary write action in Grid must stay locked and not bubble to detail"
    );
    assert_eq!(import_count.load(Ordering::Acquire), 1);

    tap(cx, "skill-card-summary-a-lint");
    wait(cx, "vault-markdown");
    assert_eq!(support::ui::modal_ids(cx), ["vault-document"]);
    press(cx, "escape");
    assert!(support::ui::modal_ids(cx).is_empty());

    press(cx, "enter");
    wait(cx, "vault-markdown");
    assert_eq!(support::ui::modal_ids(cx), ["vault-document"]);
    assert_eq!(import_count.load(Ordering::Acquire), 1);
    press(cx, "escape");
    assert!(support::ui::modal_ids(cx).is_empty());

    // Release the in-flight import and let the page settle cleanly.
    if let Some(tx) = release.lock().unwrap().take() {
        let _ = tx.send(());
    }
    support::shell::settle(cx, |_| imported.load(Ordering::Acquire));
}

struct FlakyVault {
    fail_read: AtomicBool,
}

impl skillport_desktop::models::obsidian::Source for FlakyVault {
    fn run(&self, r: Request) -> CoreFuture<Reply> {
        let fail = self.fail_read.load(Ordering::Acquire);
        Box::pin(async move {
            match r {
                Request::Vaults => Ok(Reply::Vaults(vec![ObsidianVault {
                    id: "a".into(),
                    name: "Alpha".into(),
                    skill_count: 1,
                    path: "/notes/a".into(),
                }])),
                Request::Skills(id) if id == "a" => Ok(Reply::Skills(Skills {
                    rows: vec![ObsidianSkill {
                        id: "a-long".into(),
                        name: "long-doc".into(),
                        description: Some("Long document preview".into()),
                        file_path: "/notes/a/.skills/long/SKILL.md".into(),
                        dir_path: "/notes/a/.skills/long".into(),
                        platform_id: "obsidian".into(),
                        platform_name: "Obsidian".into(),
                        project_path: "/notes/a".into(),
                        project_name: "Alpha".into(),
                        is_already_central: false,
                    }],
                    summaries: Default::default(),
                })),
                Request::Read(_) if fail => Err(skillport_core::ipc_error::IpcError::new(
                    "obsidian_read_failed",
                    "read failed",
                    true,
                )),
                Request::Read(_) => Ok(Reply::Document(
                    (0..80)
                        .map(|i| format!("Line {i}: obsidian glass preview scrolling check.\n\n"))
                        .collect(),
                )),
                _ => panic!("unexpected FlakyVault request"),
            }
        })
    }
}

#[gpui::test]
fn obsidian_document_modal_uses_fixed_1320x860_elastic_reader_retry_and_epoch_close(
    cx: &mut TestAppContext,
) {
    let _font = FONT_SCALE_LOCK.write().unwrap_or_else(|e| e.into_inner());
    use skillport_desktop::theme::{
        self,
        tokens::{size as token_size, Mode},
        typography::{FontPreference, FontScale},
        Appearance,
    };
    cx.executor().allow_parking();
    let source = Arc::new(FlakyVault {
        fail_read: AtomicBool::new(true),
    });
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            obsidian: Some(source.clone()),
            ..Default::default()
        },
    );
    cx.update(|_, cx| {
        theme::set_appearance(
            Appearance {
                backdrop: skillport_desktop::platform::material::Backdrop::Opaque,
                mode: Mode::Dark,
            },
            cx,
        )
    });
    cx.simulate_resize(gpui::size(gpui::px(1920.), gpui::px(1080.)));
    tap(cx, "nav-obsidian");
    wait(cx, "skill-card-a-long");
    tap(cx, "skill-card-name-a-long");
    wait(cx, "vault-read-error");
    assert_eq!(support::ui::modal_ids(cx), ["vault-document"]);

    // Retry recovers into the elastic glass reader card.
    source.fail_read.store(false, Ordering::Release);
    tap(cx, "vault-read-retry");
    wait(cx, "vault-markdown");

    let surface = cx.debug_bounds("modal-surface").unwrap();
    assert!(
        (surface.size.width - token_size::DETAIL_DIALOG_W).abs() <= gpui::px(1.)
            && (surface.size.height - token_size::DETAIL_DIALOG_H).abs() <= gpui::px(1.),
        "obsidian document modal must be fixed-height 1320x860 at 1920x1080: {surface:?}"
    );
    let md = cx.debug_bounds("vault-markdown").unwrap();
    assert!(
        md.size.height > gpui::px(500.),
        "vault-markdown must grow elastically beyond legacy 280 px cap: {md:?}"
    );
    assert!(cx.debug_bounds("vault-reader-card").is_some());

    // Verify surface_hairline(dialog_ground()) is painted on the glass card.
    let tokens = theme::Appearance {
        backdrop: skillport_desktop::platform::material::Backdrop::Opaque,
        mode: Mode::Dark,
    }
    .tokens();
    let want_hairline = gpui::Hsla::from(tokens.surface_hairline(tokens.dialog_ground()));
    let hairlines = cx.update(|w, _| {
        w.painted_quads()
            .iter()
            .filter(|q| q.border_color == want_hairline)
            .count()
    });
    assert!(
        hairlines >= 1,
        "vault-reader-card must paint dialog hairline"
    );

    // Narrow viewports and font scales stay inside modal bounds.
    for percent in [80_u16, 100_u16, 150_u16] {
        cx.update(|_, cx| {
            theme::set_font_preference(
                FontPreference {
                    scale: FontScale::from_percent(percent).unwrap(),
                    ..Default::default()
                },
                cx,
            )
        });
        for (vw, vh) in [(760., 480.), (1024., 640.)] {
            cx.simulate_resize(gpui::size(gpui::px(vw), gpui::px(vh)));
            redraw(cx);
            let modal = cx.debug_bounds("modal-surface").unwrap();
            let card = cx.debug_bounds("vault-reader-card").unwrap();
            assert!(
                card.right() <= modal.right() + gpui::px(1.)
                    && card.bottom() <= modal.bottom() + gpui::px(1.),
                "{percent}% {vw}x{vh}: card overflows modal: card={card:?}, modal={modal:?}"
            );
        }
    }
    cx.update(|_, cx| theme::set_font_preference(FontPreference::default(), cx));

    // Epoch bump via set_local(false) closes the read-only modal automatically.
    h.obsidian.update(cx, |m, cx| m.set_local(false, cx));
    redraw(cx);
    assert!(
        support::ui::modal_ids(cx).is_empty(),
        "obsidian document modal must close on epoch change"
    );
}
