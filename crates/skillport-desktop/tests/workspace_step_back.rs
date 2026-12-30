//! Real shell and isolated library: the page stays painted but cannot receive input.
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
    "sidebar",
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

fn assert_workspace(cx: &mut VisualTestContext, label: &str) {
    for id in WORKSPACE {
        assert!(painted(cx, id), "{label}: {id}");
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

/// Full-width overlay dimming passes below the title bar, excluding `divider`
/// quads that share light `scrim()`'s RGB/alpha (`0x000000 @ 0.06`).
fn scrim_passes(cx: &mut VisualTestContext, tint: Tint) -> usize {
    redraw(cx);
    let target = Hsla::from(tint);
    cx.update(|window, _| {
        let scale = window.scale_factor();
        let vp_w = window.viewport_size().width.scale(scale);
        let vp_h = window.viewport_size().height.scale(scale);
        let title_h = size::TITLE_BAR.scale(scale);
        let tol = gpui::px(1.).scale(scale);
        window
            .painted_quads()
            .iter()
            .filter(|quad| {
                quad.background.as_solid() == Some(target)
                    && quad.bounds.origin.x <= tol
                    && quad.bounds.size.width >= vp_w - tol
                    && quad.bounds.size.height >= vp_h - title_h - tol
            })
            .count()
    })
}

fn assert_glass_surface(cx: &mut VisualTestContext, expected: Tint) {
    let bounds = cx.debug_bounds("modal-surface").unwrap();
    assert!(!expected.is_opaque());
    let fills = cx.update(|window, _| {
        let target = bounds.scale(window.scale_factor());
        window
            .painted_quads()
            .into_iter()
            .filter(|q| q.bounds == target)
            .filter_map(|q| q.background.as_solid())
            .collect::<Vec<_>>()
    });
    assert!(
        fills.contains(&Hsla::from(expected)),
        "modal fills: {fills:?}"
    );
    assert!(!fills.iter().any(|color| color.a == 1.));
}

fn click_backdrop(cx: &mut VisualTestContext) {
    click(cx, px(8.), size::TITLE_BAR + px(12.));
}

fn leaked(name: String) -> &'static str {
    Box::leak(name.into_boxed_str())
}

#[gpui::test]
fn update_center_keeps_the_workspace_behind_the_foreground(cx: &mut TestAppContext) {
    let (_h, cx) = mount(cx, "hide", 3);
    for appearance in MICA {
        apply(cx, appearance);
        let tokens = appearance.tokens();
        for path in ["button", "escape", "backdrop"] {
            let label = format!("{:?} {path}", appearance.mode);
            assert_workspace(cx, &label);
            tap(cx, "central-check-updates");
            wait(cx, "update-check");
            assert_eq!(modal_ids(cx), ["central-updates"], "{label}");
            assert_workspace(cx, &label);
            assert!(has_fill(cx, tokens.scrim()), "{label}: scrim");
            assert!(has_fill(cx, tokens.dialog_surface()), "{label}: fill");

            // Toasts stay above the dialog, and Tab only reaches the dialog.
            cx.update(|window, cx| Toast::info("Still here").push(window, cx));
            assert!(painted(cx, "toast"), "{label}: toast");
            for _ in 0..12 {
                press(cx, "tab");
                assert_eq!(modal_ids(cx), ["central-updates"], "{label}: Tab");
            }
            assert_workspace(cx, &label);
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(9));

            match path {
                "button" => tap(cx, "dialog-close"),
                "escape" => press(cx, "escape"),
                _ => click_backdrop(cx),
            }
            assert!(modal_ids(cx).is_empty(), "{label}");
            assert_workspace(cx, &label);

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
    assert_workspace(cx, "open menu");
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
fn title_actions_and_shell_shortcuts_cannot_bypass_a_modal(cx: &mut TestAppContext) {
    let (_h, cx) = mount(cx, "blocked", 2);
    apply(cx, MICA[0]);
    let sidebar = cx.debug_bounds("content").unwrap().left();
    cx.update(|window, cx| Dialog::new("guard", "Guard").closable().open(window, cx));
    tap(cx, "title-search");
    assert_eq!(modal_ids(cx), ["guard"], "title search opens no palette");
    tap(cx, "title-target");
    assert!(!has_fill(cx, MICA[0].tokens().popup_surface()));
    tap(cx, "title-sidebar-toggle");
    assert_eq!(cx.debug_bounds("content").unwrap().left(), sidebar);
    press(cx, "ctrl-b ctrl-k ctrl-/");
    assert_eq!(modal_ids(cx), ["guard"]);
    assert_eq!(cx.debug_bounds("content").unwrap().left(), sidebar);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    tap(cx, "title-search");
    assert_eq!(modal_ids(cx).len(), 1);
    press(cx, "escape");
    tap(cx, "title-target");
    assert!(has_fill(cx, MICA[0].tokens().popup_surface()));
    press(cx, "escape");
}

#[gpui::test]
fn missing_page_trigger_returns_to_shell_shortcuts(cx: &mut TestAppContext) {
    use skillport_desktop::shell::route::Route;
    let (h, cx) = mount(cx, "return", 2);
    tap(cx, "skill-card-return-00");
    press(cx, "enter");
    wait(cx, "skill-tabs");
    h.view
        .update(cx, |shell, cx| shell.navigate(Route::Settings, cx));
    wait(cx, "settings-search");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    press(cx, "ctrl-k");
    assert_eq!(modal_ids(cx), ["command-palette"]);
}

#[gpui::test]
fn installation_preserves_platform_filter_scroll_and_selection_under_editor(
    cx: &mut TestAppContext,
) {
    use skillport_desktop::i18n::{keys, t};
    let (_h, cx) = mount(cx, "stack", 2);
    cx.simulate_resize(gpui::size(px(1100.), px(640.)));
    cx.simulate_accessibility_activation();
    apply(cx, MICA[1]);
    let title = cx.debug_bounds("title-search").unwrap();
    tap(cx, "skill-card-action-stack-01-0");
    wait(cx, "install-target-codex");
    let checked = |cx: &mut VisualTestContext| {
        let area = cx.debug_bounds("install-target-codex").unwrap();
        cx.update(|w, _| {
            w.painted_quads().iter().any(|q| {
                area.scale(w.scale_factor()).contains(&q.bounds.center())
                    && q.background.as_solid() == Some(MICA[1].tokens().accent.into())
            })
        })
    };
    let initial = checked(cx);
    tap(cx, "install-target-codex");
    assert_ne!(checked(cx), initial);
    tap(cx, "central-manage-platforms");
    tap(cx, "settings-platform-search");
    assert!(cx.update(|w, _| w.context_stack().iter().any(|c| c.contains("Input"))));
    cx.simulate_input("codex");
    wait(cx, "visibility-codex");
    assert!(!painted(cx, "visibility-kiro"));
    cx.simulate_resize(gpui::size(px(1100.), px(480.)));
    redraw(cx);
    let position = |cx: &mut VisualTestContext| cx.debug_bounds("custom-platform-add").unwrap();
    let before = position(cx);
    let scroll = |cx: &mut VisualTestContext| {
        let position = position(cx).center();
        cx.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-24.))),
            ..Default::default()
        });
        redraw(cx);
    };
    scroll(cx);
    let scrolled = position(cx);
    assert!(scrolled.top() < before.top(), "parent actually scrolled");
    tap(cx, "custom-platform-add");
    wait(cx, "custom-platform-form");
    assert_eq!(
        modal_ids(cx),
        ["central-manage", "central-platforms", "edit-platform"]
    );
    assert_eq!(cx.debug_bounds("title-search"), Some(title));
    assert_eq!(
        fills(cx)
            .iter()
            .filter(|&&c| c == Hsla::from(MICA[1].tokens().scrim()))
            .count(),
        1
    );
    scroll(cx);
    assert_eq!(position(cx), scrolled);
    let tab_to = |cx: &mut VisualTestContext, key: &str, label: &str| {
        for _ in 0..6 {
            press(cx, key);
            let json = cx.update(|w, _| w.debug_a11y_tree_json().unwrap());
            let tree = support::ui::accessible_tree(&json);
            let focus = tree["gpui_focus"].as_str().unwrap_or_default();
            if tree["nodes"][focus]["aria"]["label"] == label {
                return;
            }
        }
        panic!("missing focused control {label}");
    };
    // 从目录输入框反向越过首项回到保存。名称留空，校验失败，不会写入。
    tab_to(cx, "tab", &t(keys::platformDialog::dirLabel));
    cx.simulate_input("isolated-folder");
    redraw(cx);
    let path_filled = cx.update(|w, _| w.debug_a11y_tree_json().unwrap());
    assert!(path_filled.contains("isolated-folder"));
    tab_to(cx, "shift-tab", &t(keys::common::save));
    press(cx, "enter");
    assert_eq!(
        modal_ids(cx),
        ["central-manage", "central-platforms", "edit-platform"]
    );
    let tree = cx.update(|w, _| w.debug_a11y_tree_json().unwrap());
    let labels = support::ui::accessible_tree(&tree);
    let required = t(keys::platformDialog::nameRequired);
    assert!(labels["nodes"]
        .as_object()
        .unwrap()
        .values()
        .any(|node| node["aria"]["role"] == "Alert" && node["aria"]["label"] == required.as_ref()));
    assert!(tree.contains("isolated-folder"));
    press(cx, "escape");
    assert_eq!(modal_ids(cx), ["central-manage", "central-platforms"]);
    assert_eq!(position(cx), scrolled);
    assert!(painted(cx, "visibility-codex"));
    assert!(!painted(cx, "visibility-kiro"));
    press(cx, "enter");
    assert_eq!(modal_ids(cx).last().unwrap(), "edit-platform");
    press(cx, "escape escape");
    assert_eq!(modal_ids(cx), ["central-manage"]);
    assert_ne!(checked(cx), initial);
    // 安装页为可能被刷掉的管理按钮指定了取消键作为返回焦点。
    press(cx, "enter");
    assert!(modal_ids(cx).is_empty());
    assert!(painted(cx, "skill-card-stack-01"));
    cx.simulate_resize(gpui::size(px(1100.), px(640.)));
    assert_workspace(cx, "returned to Central");
    assert_eq!(cx.debug_bounds("title-search"), Some(title));
}

#[gpui::test]
fn credentials_restore_the_masked_field_after_a_nested_confirmation(cx: &mut TestAppContext) {
    use skillport_desktop::shell::route::Route;
    let (h, cx) = mount(cx, "credential", 1);
    h.view
        .update(cx, |shell, cx| shell.navigate(Route::Settings, cx));
    cx.simulate_accessibility_activation();
    tap(cx, "settings-search");
    cx.simulate_input("ai_api_key");
    tap(cx, "settings-result-ai-key");
    tap(cx, "edit-ai-key");
    wait(cx, "secret-entry");
    let area = cx.debug_bounds("secret-entry").unwrap();
    click(cx, area.center().x, area.bottom() - px(10.));
    let field_visible = |cx: &mut VisualTestContext| {
        redraw(cx);
        cx.update(|w, _| w.debug_a11y_tree_json().unwrap().contains("PasswordInput"))
    };
    assert!(field_visible(cx));
    assert!(cx.update(|w, _| w.context_stack().iter().any(|c| c.contains("Input"))));
    cx.simulate_input("isolated");
    press(cx, "secondary-a");
    cx.update(|w, cx| Dialog::new("confirm", "Confirm").closable().open(w, cx));
    assert!(!field_visible(cx));
    cx.simulate_resize(gpui::size(px(1024.), px(640.)));
    apply(cx, MICA[1]);
    assert!(!field_visible(cx));
    press(cx, "escape");
    assert!(field_visible(cx));
    assert!(cx.update(|w, _| w.context_stack().iter().any(|c| c.contains("Input"))));
    // 删除原选区后仅触发空值校验，不提交任何凭据。
    press(cx, "backspace enter");
    assert!(painted(cx, "secret-required"));
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

#[gpui::test]
fn target_round_trip_invalidates_even_an_unchanged_modal(cx: &mut TestAppContext) {
    use skillport_desktop::ui::OverlayLayer;
    let (h, cx) = mount_shell_with(cx, ShellOptions::default());
    cx.update(|w, cx| Dialog::new("task", "Task").closable().open(w, cx));
    let generation = |cx: &mut VisualTestContext| {
        redraw(cx);
        cx.update(|w, cx| {
            OverlayLayer::of(w, cx)
                .unwrap()
                .read(cx)
                .glass_stats(w)
                .generation
        })
    };
    let mut previous = generation(cx);
    let at_switch = std::rc::Rc::new(std::cell::Cell::new(previous));
    let observed = at_switch.clone();
    let _watch = cx.update(|w, cx| {
        h.view.update(cx, |_, cx| {
            cx.subscribe_in(
                &h.target,
                w,
                move |_, _, _: &skillport_desktop::models::target::TargetSwitched, w, cx| {
                    observed.set(
                        OverlayLayer::of(w, cx)
                            .unwrap()
                            .read(cx)
                            .glass_stats(w)
                            .generation,
                    );
                },
            )
        })
    });
    for target in ["wsl-ubuntu", "local"] {
        h.target.update(cx, |m, cx| m.switch(target, cx));
        settle(cx, |cx| h.target.read(cx).state().active().id == target);
        assert_ne!(
            at_switch.get(),
            previous,
            "revoke before painting the next target"
        );
        let current = generation(cx);
        assert_eq!(current, at_switch.get());
        assert_eq!(modal_ids(cx), ["task"]);
        previous = current;
    }
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

#[gpui::test]
fn detail_stays_mounted_under_its_update_confirmation(cx: &mut TestAppContext) {
    let (h, cx) = mount(cx, "drawer", 2);
    for appearance in MICA {
        apply(cx, appearance);
        let tokens = appearance.tokens();
        let label = format!("{:?}", appearance.mode);
        cx.update(|window, cx| open_drawer(SkillKey::central("drawer-00"), window, cx));
        wait(cx, "detail-update");
        assert_workspace(cx, &label);
        assert_eq!(scrim_passes(cx, tokens.scrim()), 1, "{label}: detail scrim");
        assert_glass_surface(cx, tokens.dialog_surface());

        tap(cx, "detail-update");
        wait(cx, "update-select-drawer-00");
        settle(cx, |cx| !h.central.read(cx).mutating());
        assert_eq!(modal_ids(cx), ["skill-detail", "central-updates"]);
        for id in ["detail-update", "skill-tabs"] {
            assert!(painted(cx, id), "{label}: {id}");
        }
        assert_workspace(cx, &label);
        assert_eq!(
            scrim_passes(cx, tokens.scrim()),
            1,
            "{label}: exactly one dimming pass"
        );

        press(cx, "escape");
        assert_eq!(modal_ids(cx), ["skill-detail"]);
        for id in ["detail-update", "skill-tabs"] {
            assert!(painted(cx, id), "{label}: {id}");
        }
        assert_workspace(cx, &label);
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
        assert_workspace(cx, &label);
    }
}

#[gpui::test]
fn skill_detail_and_workspace_stay_painted_under_small_confirmations(cx: &mut TestAppContext) {
    let (_h, cx) = mount(cx, "detail-glass", 3);
    for appearance in MICA {
        apply(cx, appearance);
        let tokens = appearance.tokens();
        for path in ["button", "escape", "backdrop"] {
            let label = format!("{:?} {path}", appearance.mode);
            assert_workspace(cx, &label);
            tap(cx, "skill-card-detail-glass-00");
            press(cx, "enter");
            wait(cx, "skill-tabs");
            assert_eq!(modal_ids(cx), ["skill-detail"], "{label}");
            assert_workspace(cx, &label);
            assert!(has_fill(cx, tokens.scrim()), "{label}: scrim");
            assert_glass_surface(cx, tokens.dialog_surface());

            // Title bar and toasts stay painted; Tab never leaves the modal.
            cx.update(|window, cx| Toast::info("Detail toast").push(window, cx));
            assert!(painted(cx, "toast"), "{label}: toast");
            for _ in 0..8 {
                press(cx, "tab");
                assert_eq!(modal_ids(cx), ["skill-detail"], "{label}: Tab");
            }
            assert_workspace(cx, &label);
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(9));

            match path {
                "button" => tap(cx, "dialog-close"),
                "escape" => press(cx, "escape"),
                _ => click_backdrop(cx),
            }
            assert!(modal_ids(cx).is_empty(), "{label}");
            assert_workspace(cx, &label);

            // Focus returned to the card title trigger: Enter reopens Skill Detail.
            press(cx, "enter");
            assert_eq!(modal_ids(cx), ["skill-detail"], "{label}: focus restore");
            press(cx, "escape");
            assert!(modal_ids(cx).is_empty(), "{label}: cleanup");
        }

        // Confirmations leave the parent mounted and return focus to it.
        let label = format!("{:?} nested", appearance.mode);
        cx.update(|window, cx| open_drawer(SkillKey::central("detail-glass-00"), window, cx));
        wait(cx, "remove-installed-platform");
        assert_workspace(cx, &label);

        // 1. Uninstall platform confirmation.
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
        assert_workspace(cx, &label);
        press(cx, "escape");
        assert_eq!(
            modal_ids(cx),
            ["skill-detail"],
            "{label}: after remove-install"
        );
        assert_workspace(cx, &label);
        press(cx, "enter");
        assert_eq!(
            modal_ids(cx),
            ["skill-detail", "remove-install"],
            "{label}: focus restored to remove-installed-platform"
        );
        press(cx, "escape");

        // 2. Overwrite agent note confirmation.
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
        assert_workspace(cx, &label);
        press(cx, "escape");
        assert_eq!(
            modal_ids(cx),
            ["skill-detail"],
            "{label}: after overwrite-agent-note"
        );
        assert_workspace(cx, &label);
        press(cx, "enter");
        assert_eq!(
            modal_ids(cx),
            ["skill-detail", "overwrite-agent-note"],
            "{label}: focus restored to skill-regenerate"
        );
        press(cx, "escape");

        // 3. Header quick Install dialog (central-manage):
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
        assert_workspace(cx, &label);
        press(cx, "escape");
        assert_eq!(
            modal_ids(cx),
            ["skill-detail"],
            "{label}: after central-manage closes"
        );
        assert_workspace(cx, &label);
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
        assert_workspace(cx, &label);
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
        assert_workspace(cx, "opaque");
        assert!(has_fill(cx, tokens.scrim()));
        press(cx, "escape");

        cx.update(|window, cx| open_drawer(SkillKey::central("keep-00"), window, cx));
        wait(cx, "detail-update");
        assert_workspace(cx, "opaque: skill detail keeps workspace");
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
        assert_workspace(cx, "opaque: stacked update keeps workspace");
        press(cx, "escape");
        tap(cx, "remove-installed-platform");
        assert_eq!(modal_ids(cx), ["skill-detail", "remove-install"]);
        assert!(
            painted(cx, "skill-tabs"),
            "opaque: lower detail stays painted under remove-install"
        );
        assert_workspace(cx, "opaque: remove-install keeps workspace");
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
        assert_workspace(cx, "opaque: central-manage keeps workspace");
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
                .text("Plain dialog.")
                .open(window, cx)
        });
        redraw(cx);
    };
    plain(cx);
    assert_workspace(cx, "plain dialog");
    assert!(has_fill(cx, MICA[0].tokens().scrim()));
    press(cx, "escape");

    // The workspace stays visible, whichever dialog closes first.
    tap(cx, "central-check-updates");
    wait(cx, "update-check");
    plain(cx);
    assert_eq!(modal_ids(cx), ["central-updates", "plain"]);
    assert_workspace(cx, "stacked");
    assert!(
        painted(cx, "update-check"),
        "the lower dialog stays visible"
    );
    press(cx, "escape");
    assert_workspace(cx, "plain closed first");
    plain(cx);
    cx.update(|window, cx| {
        skillport_desktop::ui::close_dialog("central-updates", window, cx);
    });
    assert_eq!(modal_ids(cx), ["plain"]);
    assert_workspace(cx, "Update Center closed first");
    press(cx, "escape");

    // The chain can change while the dialog is open.
    tap(cx, "central-check-updates");
    wait(cx, "update-check");
    apply(cx, OPAQUE[0]);
    assert_workspace(cx, "switched to opaque");
    apply(cx, MICA[0]);
    assert_workspace(cx, "switched to Mica");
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
        assert_eq!(rows(cx), before, "{opener}: visible rows");
        // A wheel over the dialog must not scroll the underlying list.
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
        assert_eq!(rows(cx), before, "skill-detail {path}: visible rows");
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
