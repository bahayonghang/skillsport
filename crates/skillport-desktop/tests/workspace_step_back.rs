//! UC-07: under Mica the workspace is not painted while Update Center is open.
//! The real shell runs over an isolated library.
//!
//! GPUI still records the bounds of a hidden container, so every probe is a
//! child of what steps back.
mod support;

use std::sync::OnceLock;

use gpui::{point, px, Hsla, Pixels, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext};
use skillport_core::{db, paths, runtime, test_support};
use skillport_desktop::core_state::CoreState;
use skillport_desktop::models::central::CentralListState;
use skillport_desktop::models::detail::{DetailServices, SkillKey};
use skillport_desktop::platform::material::Backdrop;
use skillport_desktop::theme::tokens::{size, Mode, Tint};
use skillport_desktop::theme::{self, Appearance};
use skillport_desktop::ui::{Dialog, Toast};
use skillport_desktop::views::detail::open_drawer;
use support::shell::{mount_shell_with, settle, Harness, ShellOptions};
use support::ui::{click, modal_ids, press, redraw};

const MICA: [Appearance; 2] = [
    Appearance {
        backdrop: Backdrop::Mica,
        mode: Mode::Light,
    },
    Appearance {
        backdrop: Backdrop::Mica,
        mode: Mode::Dark,
    },
];
const OPAQUE: [Appearance; 2] = [
    Appearance {
        backdrop: Backdrop::Opaque,
        mode: Mode::Light,
    },
    Appearance {
        backdrop: Backdrop::Opaque,
        mode: Mode::Dark,
    },
];

/// Sidebar, page header, and list.
const WORKSPACE: [&str; 4] = [
    "sidebar-primary",
    "content",
    "central-check-updates",
    "page-header-title",
];

/// Central with `count` skills `<prefix>-NN`; the first one has an update.
fn mount<'a>(
    cx: &'a mut TestAppContext,
    prefix: &'static str,
    count: usize,
) -> (Harness, &'a mut VisualTestContext) {
    static APP: OnceLock<tempfile::TempDir> = OnceLock::new();
    APP.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        paths::set_app_data_dir_override(dir.path()).unwrap();
        dir
    });
    cx.executor().allow_parking();
    let core = CoreState::pending();
    let state = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = test_support::app_state(test_support::mem_pool_single_conn().await);
            for agent in db::get_all_agents(&state.db).await.unwrap() {
                let root = if agent.id == "central" {
                    paths::central_skills_dir()
                } else {
                    paths::app_data_dir().join("platforms").join(&agent.id)
                };
                test_support::set_agent_dir(&state.db, &agent.id, &root).await;
            }
            for index in 0..count {
                let id = format!("{prefix}-{index:02}");
                let dir = paths::central_skills_dir().join(&id);
                test_support::seed_central_skill(&state.db, &dir, &id, "fixture").await;
                if index == 0 {
                    db::upsert_skill_installation(
                        &state.db,
                        &db::SkillInstallation {
                            skill_id: id.clone(),
                            agent_id: "claude-code".into(),
                            installed_path: dir.to_string_lossy().into_owned(),
                            link_type: "copy".into(),
                            symlink_target: None,
                            created_at: "2026-12-22T00:00:00Z".into(),
                        },
                    )
                    .await
                    .unwrap();
                    use skillport_core::cli_api::{CliContext, NoteInput};
                    let cli = CliContext::new(state.db.clone(), state.secrets.clone());
                    cli.set_note(
                        &id,
                        NoteInput::Text("**Agent note** for stacking check.".into()),
                        "en",
                        None,
                        false,
                        false,
                    )
                    .await
                    .unwrap();
                }
            }
            let update: db::SkillUpdateState = serde_json::from_value(serde_json::json!({
                "skill_id": format!("{prefix}-00"),
                "source_type": "manual",
                "status": "update_available"
            }))
            .unwrap();
            db::upsert_skill_update_state(&state.db, &update)
                .await
                .unwrap();
            state
        }))
        .unwrap();
    assert!(core.install(state));
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core.clone()),
            ..Default::default()
        },
    );
    settle(cx, |cx| {
        !matches!(h.central.read(cx).state(), CentralListState::Loading)
    });
    cx.update(|_, cx| {
        assert!(
            h.central.read(cx).library().is_some(),
            "central library failed to load for {prefix}: {:?}",
            h.central.read(cx).state()
        );
    });
    cx.update(|_, cx| {
        DetailServices::install(
            core,
            h.platforms.clone(),
            h.central.clone(),
            h.target.clone(),
            cx,
        )
    });
    (h, cx)
}

fn apply(cx: &mut VisualTestContext, appearance: Appearance) {
    cx.update(|_, cx| theme::set_appearance(appearance, cx));
    redraw(cx);
}

fn painted(cx: &mut VisualTestContext, id: &'static str) -> bool {
    redraw(cx);
    cx.debug_bounds(id).is_some()
}

fn wait(cx: &mut VisualTestContext, id: &'static str) {
    for _ in 0..400 {
        if painted(cx, id) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("missing {id}, modals {:?}", modal_ids(cx));
}

fn tap(cx: &mut VisualTestContext, id: &'static str) {
    wait(cx, id);
    let center = cx.debug_bounds(id).unwrap().center();
    click(cx, center.x, center.y);
}

fn assert_workspace(cx: &mut VisualTestContext, expected: bool, label: &str) {
    for id in WORKSPACE {
        assert_eq!(painted(cx, id), expected, "{label}: {id}");
    }
    assert!(painted(cx, "title-search"), "{label}: title bar");
}

/// Fills painted in the last frame, bottom to top.
fn fills(cx: &mut VisualTestContext) -> Vec<Hsla> {
    redraw(cx);
    cx.update(|window, _| {
        window
            .painted_quads()
            .iter()
            .filter_map(|quad| quad.background.as_solid())
            .collect()
    })
}

fn has_fill(cx: &mut VisualTestContext, tint: Tint) -> bool {
    fills(cx).contains(&Hsla::from(tint))
}

fn click_backdrop(cx: &mut VisualTestContext) {
    click(cx, px(8.), size::TITLE_BAR + px(12.));
}

fn leaked(name: String) -> &'static str {
    Box::leak(name.into_boxed_str())
}

#[gpui::test]
fn update_center_hides_the_workspace_until_it_closes(cx: &mut TestAppContext) {
    let (_h, cx) = mount(cx, "hide", 3);
    for appearance in MICA {
        apply(cx, appearance);
        let tokens = appearance.tokens();
        for path in ["button", "escape", "backdrop"] {
            let label = format!("{:?} {path}", appearance.mode);
            assert_workspace(cx, true, &label);
            tap(cx, "central-check-updates");
            wait(cx, "update-check");
            assert_eq!(modal_ids(cx), ["central-updates"], "{label}");
            assert_workspace(cx, false, &label);
            assert!(has_fill(cx, tokens.step_back_scrim()), "{label}: scrim");
            assert!(has_fill(cx, tokens.step_back_surface()), "{label}: fill");
            assert!(!has_fill(cx, tokens.scrim()), "{label}: shared scrim");

            // Toasts stay above the dialog, and Tab only reaches the dialog.
            cx.update(|window, cx| Toast::info("Still here").push(window, cx));
            assert!(painted(cx, "toast"), "{label}: toast");
            for _ in 0..12 {
                press(cx, "tab");
                assert_eq!(modal_ids(cx), ["central-updates"], "{label}: Tab");
            }
            assert_workspace(cx, false, &label);
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(9));

            match path {
                "button" => tap(cx, "dialog-close"),
                "escape" => press(cx, "escape"),
                _ => click_backdrop(cx),
            }
            assert!(modal_ids(cx).is_empty(), "{label}");
            assert_workspace(cx, true, &label);

            // Enter reopens the dialog only if the trigger has the focus again.
            press(cx, "enter");
            assert_eq!(modal_ids(cx), ["central-updates"], "{label}: focus");
            press(cx, "escape");
        }
    }
}

#[gpui::test]
fn menus_and_tooltips_of_the_dialog_still_paint(cx: &mut TestAppContext) {
    let (h, cx) = mount(cx, "menus", 3);
    apply(cx, MICA[1]);
    tap(cx, "central-update-center");
    wait(cx, "update-scope");
    settle(cx, |cx| !h.central.read(cx).mutating());

    let menu = MICA[1].tokens().popup_surface();
    assert!(!has_fill(cx, menu));
    tap(cx, "update-scope");
    assert!(has_fill(cx, menu), "the open menu paints its popup surface");
    assert_workspace(cx, false, "open menu");
    press(cx, "escape");
    assert_eq!(modal_ids(cx), ["central-updates"], "Esc closes the menu");
    assert!(!has_fill(cx, menu));

    let close = cx.debug_bounds("dialog-close").unwrap().center();
    cx.simulate_mouse_move(close, None, gpui::Modifiers::default());
    redraw(cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    redraw(cx);
    assert!(painted(cx, "flat-tooltip:Close"), "tooltip in the dialog");
}

#[gpui::test]
fn detail_drawer_steps_back_under_its_update_confirmation(cx: &mut TestAppContext) {
    let (h, cx) = mount(cx, "drawer", 2);
    for appearance in MICA {
        apply(cx, appearance);
        let tokens = appearance.tokens();
        let label = format!("{:?}", appearance.mode);
        cx.update(|window, cx| open_drawer(SkillKey::central("drawer-00"), window, cx));
        wait(cx, "detail-update");
        // Skill Detail modal opts into step_back under Mica.
        assert_workspace(cx, false, &label);
        assert!(
            has_fill(cx, tokens.step_back_scrim()),
            "{label}: detail scrim"
        );
        assert!(
            has_fill(cx, tokens.step_back_surface()),
            "{label}: detail fill"
        );
        assert!(
            !has_fill(cx, tokens.scrim()),
            "{label}: detail must not paint shared scrim"
        );
        assert!(
            !has_fill(cx, tokens.flyout()),
            "{label}: detail must not paint opaque flyout"
        );

        tap(cx, "detail-update");
        wait(cx, "update-select-drawer-00");
        settle(cx, |cx| !h.central.read(cx).mutating());
        assert_eq!(modal_ids(cx), ["skill-detail", "central-updates"]);
        for id in ["detail-update", "skill-tabs"] {
            assert!(!painted(cx, id), "{label}: {id}");
        }
        assert_workspace(cx, false, &label);
        assert!(
            !has_fill(cx, tokens.scrim()),
            "{label}: shared scrim must not dim the confirmation"
        );

        press(cx, "escape");
        assert_eq!(modal_ids(cx), ["skill-detail"]);
        for id in ["detail-update", "skill-tabs"] {
            assert!(painted(cx, id), "{label}: {id}");
        }
        // Workspace stays stepped back until Skill Detail itself closes.
        assert_workspace(cx, false, &label);
        // The button that opened the confirmation has the focus again.
        press(cx, "enter");
        assert_eq!(
            modal_ids(cx),
            ["skill-detail", "central-updates"],
            "{label}: focus"
        );
        settle(cx, |cx| !h.central.read(cx).mutating());
        press(cx, "escape");
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty(), "{label}");
        assert_workspace(cx, true, &label);
    }
}

#[gpui::test]
fn skill_detail_hides_workspace_until_closed_and_keeps_painted_under_small_confirmations(
    cx: &mut TestAppContext,
) {
    let (_h, cx) = mount(cx, "detail-glass", 3);
    for appearance in MICA {
        apply(cx, appearance);
        let tokens = appearance.tokens();
        for path in ["button", "escape", "backdrop"] {
            let label = format!("{:?} {path}", appearance.mode);
            assert_workspace(cx, true, &label);
            tap(cx, "skill-card-detail-glass-00");
            press(cx, "enter");
            wait(cx, "skill-tabs");
            assert_eq!(modal_ids(cx), ["skill-detail"], "{label}");
            assert_workspace(cx, false, &label);
            assert!(has_fill(cx, tokens.step_back_scrim()), "{label}: scrim");
            assert!(has_fill(cx, tokens.step_back_surface()), "{label}: fill");
            assert!(!has_fill(cx, tokens.scrim()), "{label}: shared scrim");
            assert!(!has_fill(cx, tokens.flyout()), "{label}: opaque flyout");

            // Title bar and toasts stay painted; Tab never leaves the modal.
            cx.update(|window, cx| Toast::info("Detail toast").push(window, cx));
            assert!(painted(cx, "toast"), "{label}: toast");
            for _ in 0..8 {
                press(cx, "tab");
                assert_eq!(modal_ids(cx), ["skill-detail"], "{label}: Tab");
            }
            assert_workspace(cx, false, &label);
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(9));

            match path {
                "button" => tap(cx, "dialog-close"),
                "escape" => press(cx, "escape"),
                _ => click_backdrop(cx),
            }
            assert!(modal_ids(cx).is_empty(), "{label}");
            assert_workspace(cx, true, &label);

            // Focus returned to the card title trigger: Enter reopens Skill Detail.
            press(cx, "enter");
            assert_eq!(modal_ids(cx), ["skill-detail"], "{label}: focus restore");
            press(cx, "escape");
            assert!(modal_ids(cx).is_empty(), "{label}: cleanup");
        }

        // Non-step-back confirmations from inside Skill Detail keep Skill Detail painted
        // above the stepped-back workspace and restore focus to Skill Detail on close.
        let label = format!("{:?} nested", appearance.mode);
        cx.update(|window, cx| open_drawer(SkillKey::central("detail-glass-00"), window, cx));
        wait(cx, "remove-installed-platform");
        assert_workspace(cx, false, &label);

        // 1. Uninstall platform confirmation (non-step-back).
        tap(cx, "remove-installed-platform");
        assert_eq!(
            modal_ids(cx),
            ["skill-detail", "remove-install"],
            "{label}: remove-install"
        );
        assert!(
            painted(cx, "skill-tabs") && painted(cx, "detail-modal-header"),
            "{label}: Skill Detail must stay painted under remove-install"
        );
        assert_workspace(cx, false, &label);
        press(cx, "escape");
        assert_eq!(
            modal_ids(cx),
            ["skill-detail"],
            "{label}: after remove-install"
        );
        assert_workspace(cx, false, &label);
        press(cx, "enter");
        assert_eq!(
            modal_ids(cx),
            ["skill-detail", "remove-install"],
            "{label}: focus restored to remove-installed-platform"
        );
        press(cx, "escape");

        // 2. Overwrite agent note confirmation (non-step-back).
        let tabs = cx.debug_bounds("skill-tabs").unwrap();
        click(cx, tabs.left() + px(24.), tabs.center().y);
        press(cx, "right right");
        wait(cx, "skill-regenerate");
        tap(cx, "skill-regenerate");
        assert_eq!(
            modal_ids(cx),
            ["skill-detail", "overwrite-agent-note"],
            "{label}: overwrite-agent-note"
        );
        assert!(
            painted(cx, "skill-tabs") && painted(cx, "detail-modal-header"),
            "{label}: Skill Detail must stay painted under overwrite-agent-note"
        );
        assert_workspace(cx, false, &label);
        press(cx, "escape");
        assert_eq!(
            modal_ids(cx),
            ["skill-detail"],
            "{label}: after overwrite-agent-note"
        );
        assert_workspace(cx, false, &label);
        press(cx, "enter");
        assert_eq!(
            modal_ids(cx),
            ["skill-detail", "overwrite-agent-note"],
            "{label}: focus restored to skill-regenerate"
        );
        press(cx, "escape");

        // 3. Header quick Install dialog (central-manage, non-step-back):
        // under Mica, Skill Detail stays painted above stepped-back workspace and regains focus on close.
        wait(cx, "detail-modal-install");
        tap(cx, "detail-modal-install");
        wait(cx, "central-confirm");
        assert_eq!(
            modal_ids(cx),
            ["skill-detail", "central-manage"],
            "{label}: central-manage stacked on skill-detail"
        );
        assert!(
            painted(cx, "skill-tabs") && painted(cx, "detail-modal-header"),
            "{label}: Skill Detail must stay painted under central-manage"
        );
        assert_workspace(cx, false, &label);
        press(cx, "escape");
        assert_eq!(
            modal_ids(cx),
            ["skill-detail"],
            "{label}: after central-manage closes"
        );
        assert_workspace(cx, false, &label);
        press(cx, "enter");
        wait(cx, "central-confirm");
        assert_eq!(
            modal_ids(cx),
            ["skill-detail", "central-manage"],
            "{label}: focus restored to detail-modal-install"
        );
        press(cx, "escape");
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty(), "{label}: all closed");
        assert_workspace(cx, true, &label);
    }
}

#[gpui::test]
fn opaque_chains_and_other_dialogs_keep_the_workspace(cx: &mut TestAppContext) {
    let (h, cx) = mount(cx, "keep", 2);
    for appearance in OPAQUE {
        apply(cx, appearance);
        let tokens = appearance.tokens();
        tap(cx, "central-check-updates");
        wait(cx, "update-check");
        assert_workspace(cx, true, "opaque");
        assert!(has_fill(cx, tokens.scrim()));
        press(cx, "escape");

        cx.update(|window, cx| open_drawer(SkillKey::central("keep-00"), window, cx));
        wait(cx, "detail-update");
        assert_workspace(cx, true, "opaque: skill detail keeps workspace");
        assert!(has_fill(cx, tokens.scrim()), "opaque: skill detail scrim");
        assert!(
            has_fill(cx, tokens.dialog_surface()),
            "opaque: skill detail solid surface"
        );
        tap(cx, "detail-update");
        wait(cx, "update-select-keep-00");
        settle(cx, |cx| !h.central.read(cx).mutating());
        assert!(
            painted(cx, "detail-update"),
            "opaque: lower detail stays painted"
        );
        assert_workspace(cx, true, "opaque: stacked update keeps workspace");
        press(cx, "escape");
        tap(cx, "remove-installed-platform");
        assert_eq!(modal_ids(cx), ["skill-detail", "remove-install"]);
        assert!(
            painted(cx, "skill-tabs"),
            "opaque: lower detail stays painted under remove-install"
        );
        assert_workspace(cx, true, "opaque: remove-install keeps workspace");
        press(cx, "escape");
        // Under Opaque chains, opening central-manage from header keeps BOTH workspace and detail painted.
        wait(cx, "detail-modal-install");
        tap(cx, "detail-modal-install");
        wait(cx, "central-confirm");
        assert_eq!(modal_ids(cx), ["skill-detail", "central-manage"]);
        assert!(
            painted(cx, "skill-tabs") && painted(cx, "detail-modal-header"),
            "opaque: lower detail stays painted under central-manage"
        );
        assert_workspace(cx, true, "opaque: central-manage keeps workspace");
        press(cx, "escape");
        assert_eq!(modal_ids(cx), ["skill-detail"]);
        press(cx, "enter");
        wait(cx, "central-confirm");
        assert_eq!(
            modal_ids(cx),
            ["skill-detail", "central-manage"],
            "opaque: focus restored to detail-modal-install"
        );
        press(cx, "escape");
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());
    }

    apply(cx, MICA[0]);
    let plain = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            Dialog::new("plain", "Plain")
                .closable()
                .text("Does not opt in.")
                .open(window, cx)
        });
        redraw(cx);
    };
    plain(cx);
    assert_workspace(cx, true, "plain dialog");
    assert!(has_fill(cx, MICA[0].tokens().scrim()));
    press(cx, "escape");

    // A dialog on top does not bring the workspace back, whichever closes first.
    tap(cx, "central-check-updates");
    wait(cx, "update-check");
    plain(cx);
    assert_eq!(modal_ids(cx), ["central-updates", "plain"]);
    assert_workspace(cx, false, "stacked");
    assert!(
        painted(cx, "update-check"),
        "the lower dialog stays visible"
    );
    press(cx, "escape");
    assert_workspace(cx, false, "plain closed first");
    plain(cx);
    cx.update(|window, cx| {
        skillport_desktop::ui::close_dialog("central-updates", window, cx);
    });
    assert_eq!(modal_ids(cx), ["plain"]);
    assert_workspace(cx, true, "Update Center closed first");
    press(cx, "escape");

    // The chain can change while the dialog is open.
    tap(cx, "central-check-updates");
    wait(cx, "update-check");
    apply(cx, OPAQUE[0]);
    assert_workspace(cx, true, "switched to opaque");
    apply(cx, MICA[0]);
    assert_workspace(cx, false, "switched to Mica");
}

#[gpui::test]
fn scroll_position_and_selection_survive_update_center(cx: &mut TestAppContext) {
    let (h, cx) = mount(cx, "scroll", 40);
    apply(cx, MICA[0]);
    for id in ["scroll-00", "scroll-01", "scroll-02"] {
        tap(cx, leaked(format!("skill-card-select-{id}")));
    }
    let list = cx.debug_bounds("content").unwrap().center();
    let wheel = |cx: &mut VisualTestContext, dy: f32| {
        cx.simulate_event(ScrollEvent {
            position: list,
            delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(dy))),
            ..Default::default()
        });
        redraw(cx);
    };
    wheel(cx, -800.);
    let rows = |cx: &mut VisualTestContext| {
        redraw(cx);
        (0..40)
            .filter_map(|index| {
                let row = cx.debug_bounds(leaked(format!("skill-card-scroll-{index:02}")))?;
                Some((index, row.origin.y))
            })
            .collect::<Vec<_>>()
    };
    let before = rows(cx);
    assert!(!before.is_empty());
    assert!(
        before.iter().all(|(index, _)| *index > 2),
        "the selected rows are scrolled away: {before:?}"
    );

    for opener in ["central-check-updates", "central-update-center"] {
        tap(cx, opener);
        wait(cx, "modal-surface");
        assert!(rows(cx).is_empty(), "{opener}: rows are not painted");
        // A wheel over the dialog must not scroll the hidden list.
        wheel(cx, -200.);
        settle(cx, |cx| !h.central.read(cx).mutating());
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty());
        assert_eq!(rows(cx), before, "{opener}: scroll position");
    }

    // Opening and closing Skill Detail via all 3 close paths also preserves scroll & multi-selection.
    let visible_id = format!("scroll-{:02}", before[0].0);
    let visible_name = leaked(format!("skill-card-name-{visible_id}"));
    for path in ["button", "escape", "backdrop"] {
        tap(cx, visible_name);
        wait(cx, "skill-markdown");
        assert!(
            rows(cx).is_empty(),
            "skill-detail {path}: rows are not painted"
        );
        wheel(cx, -200.);
        match path {
            "button" => tap(cx, "dialog-close"),
            "escape" => press(cx, "escape"),
            _ => click_backdrop(cx),
        }
        assert!(modal_ids(cx).is_empty(), "skill-detail {path}");
        assert_eq!(rows(cx), before, "skill-detail {path}: scroll position");
    }

    // The three skills far above the viewport are still selected.
    wheel(cx, 3000.);
    for (id, selected) in [
        ("scroll-00", true),
        ("scroll-01", true),
        ("scroll-02", true),
        ("scroll-03", false),
    ] {
        wait(cx, leaked(format!("skill-card-{id}")));
        assert_eq!(
            painted(cx, leaked(format!("skill-card-bar-{id}"))),
            selected,
            "{id}"
        );
    }
}
