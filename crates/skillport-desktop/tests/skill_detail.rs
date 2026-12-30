//! Real core reads against an isolated library, exercised through the desktop shell.
#[path = "skill_detail/observation.rs"]
mod observation;
mod support;

use std::sync::OnceLock;

use gpui::{
    point, px, size, Hsla, Modifiers, Pixels, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext,
};
use skillport_core::{db, paths, runtime, targets::TargetKind, test_support};
use skillport_desktop::{
    core_state::CoreState,
    models::detail::{DetailServices, SkillKey},
    platform::material::Backdrop,
    shell::route::Route,
    theme::{
        self,
        tokens::{size as token_size, Mode},
        Appearance,
    },
    views::detail::open_drawer,
};
use support::shell::{mount_shell_with, settle, ShellOptions};
use support::ui::{bounds, click, modal_ids, press, redraw};

fn app_data_root() -> &'static std::path::Path {
    static APP: OnceLock<tempfile::TempDir> = OnceLock::new();
    APP.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        paths::set_app_data_dir_override(dir.path()).unwrap();
        dir
    })
    .path()
}

fn shown(cx: &mut VisualTestContext, selector: &'static str) {
    for _ in 0..300 {
        redraw(cx);
        if cx.debug_bounds(selector).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("{selector} not shown");
}

#[gpui::test]
fn source_remains_selectable_read_only_and_follows_document_changes(cx: &mut TestAppContext) {
    use gpui::{
        div, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
        Styled as _, Window,
    };
    use skillport_desktop::ui::DocumentReader;
    struct Source(DocumentReader, &'static str);
    impl Render for Source {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .debug_selector(|| "source".into())
                .child(self.0.source(self.1, window, cx))
        }
    }
    let (view, cx) = support::ui::mount(cx, |_, _| Source(DocumentReader::default(), "# First"));
    for document in ["# First", "# Second"] {
        view.update(cx, |view, cx| {
            view.1 = document;
            cx.notify();
        });
        shown(cx, "source");
        let source = cx.debug_bounds("source").unwrap().center();
        click(cx, source.x, source.y);
        press(cx, "secondary-a backspace secondary-a secondary-c");
        assert_eq!(
            cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()))
                .as_deref(),
            Some(document)
        );
    }
}

#[gpui::test]
fn skill_detail_page_and_drawer_switch_between_preview_and_source(cx: &mut TestAppContext) {
    let _lang = read_english_language();
    cx.executor().allow_parking();
    let root = app_data_root();
    let core = CoreState::new(paths::app_database_path());
    let path = root.join("viewer").join("SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap().join("docs")).unwrap();
    std::fs::write(path.parent().unwrap().join("docs/example.md"), "# Example").unwrap();
    std::fs::write(&path, "---\nname: Viewer\nversion: 2\n---\n# View docs").unwrap();
    let state = core.clone();
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = state.get().await.unwrap();
            db::upsert_skill(
                &state.db,
                &db::Skill {
                    id: "viewer".into(),
                    uid: "uid-123".into(),
                    name: "Viewer".into(),
                    file_path: path.to_string_lossy().into_owned(),
                    description: Some("Read the docs".into()),
                    canonical_path: None,
                    is_central: true,
                    source: None,
                    content: None,
                    scanned_at: "2026-01-01T00:00:00Z".into(),
                    fs_created_at: None,
                    fs_updated_at: None,
                },
            )
            .await
            .unwrap();
            db::upsert_skill_installation(
                &state.db,
                &db::SkillInstallation {
                    skill_id: "viewer".into(),
                    agent_id: "claude-code".into(),
                    installed_path: path.parent().unwrap().to_string_lossy().into_owned(),
                    link_type: "copy".into(),
                    symlink_target: None,
                    created_at: "2026-01-01T00:00:00Z".into(),
                },
            )
            .await
            .unwrap();
            skillport_core::operations::central_metadata::create_skill_tag(
                &state,
                "Viewer tag".into(),
                None,
                None,
            )
            .await
            .unwrap();
            skillport_core::operations::central_metadata::create_or_update_skill_repository(
                &state,
                None,
                "Viewer tools".into(),
                Some("github".into()),
                Some("sample".into()),
                Some("view-tools".into()),
                None,
                None,
                None,
            )
            .await
            .unwrap();
            // CLI-authored cache rows are visible without any provider call.
            use skillport_core::cli_api::{CliContext, NoteInput};
            let cli = CliContext::new(state.db.clone(), state.secrets.clone());
            cli.set_note(
                "viewer",
                NoteInput::Text("**Use this skill** for docs.".into()),
                "en",
                None,
                false,
                false,
            )
            .await
            .unwrap();
        }))
        .unwrap();
    let (shell, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_db: Some(paths::app_database_path()),
            ..Default::default()
        },
    );
    let key = SkillKey::central("viewer");
    cx.update(|_, cx| {
        DetailServices::install(
            core,
            shell.platforms.clone(),
            shell.central.clone(),
            shell.target.clone(),
            cx,
        )
    });
    shell
        .view
        .update(cx, |view, cx| view.navigate(Route::Skill(key.clone()), cx));
    shown(cx, "skill-markdown");
    shown(cx, "skill-frontmatter");
    shown(cx, "remove-installed-platform");
    let remove = cx
        .debug_bounds("remove-installed-platform")
        .unwrap()
        .center();
    click(cx, remove.x, remove.y);
    assert_eq!(
        modal_ids(cx),
        vec![gpui::SharedString::from("remove-install")]
    );
    press(cx, "escape");
    shown(cx, "remove-installed-platform");
    settle(cx, |cx| shell.central.read(cx).library().is_some());
    shown(cx, "detail-directory");
    assert!(cx.debug_bounds("detail-nested-file").is_none());
    let folder = cx.debug_bounds("detail-directory").unwrap().center();
    click(cx, folder.x, folder.y);
    shown(cx, "detail-nested-file");
    let folder = cx.debug_bounds("detail-directory").unwrap().center();
    click(cx, folder.x, folder.y);
    redraw(cx);
    assert!(cx.debug_bounds("detail-nested-file").is_none());
    shown(cx, "detail-technical");
    assert!(cx.debug_bounds("detail-paths").is_none());
    let toggle = cx.debug_bounds("detail-technical").unwrap().center();
    click(cx, toggle.x, toggle.y);
    shown(cx, "detail-paths");
    click(cx, toggle.x, toggle.y);
    redraw(cx);
    assert!(cx.debug_bounds("detail-paths").is_none());
    shown(cx, "detail-collections");
    shown(cx, "detail-projects");
    cx.simulate_resize(gpui::size(gpui::px(1300.), gpui::px(1080.)));
    shown(cx, "detail-assign-tag");
    let tag = cx.debug_bounds("detail-assign-tag").unwrap().center();
    click(cx, tag.x, tag.y);
    press(cx, "home enter");
    shown(cx, "detail-tags");
    shown(cx, "detail-assign-repo");
    let repository = cx.debug_bounds("detail-assign-repo").unwrap().center();
    click(cx, repository.x, repository.y);
    press(cx, "home enter");
    shown(cx, "detail-repository");
    let tabs = cx.debug_bounds("skill-tabs").unwrap();
    click(cx, tabs.left() + gpui::px(32.), tabs.center().y);
    press(cx, "right");
    shown(cx, "skill-source");
    press(cx, "right");
    shown(cx, "skill-explanation-cached");
    let regenerate = cx.debug_bounds("skill-regenerate").unwrap().center();
    click(cx, regenerate.x, regenerate.y);
    assert_eq!(
        modal_ids(cx),
        vec![gpui::SharedString::from("overwrite-agent-note")]
    );
    press(cx, "escape");
    shown(cx, "skill-explanation-cached");
    press(cx, "alt-left");
    assert_eq!(
        cx.update(|_, cx| shell.view.read(cx).route().clone()),
        Route::Central
    );
    shown(cx, "skill-card-viewer");
    let card = cx.debug_bounds("skill-card-viewer").unwrap().center();
    click(cx, card.x, card.y);
    shown(cx, "skill-markdown");
    assert_eq!(modal_ids(cx).len(), 1);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    press(cx, "enter");
    shown(cx, "skill-markdown");
    assert_eq!(modal_ids(cx).len(), 1);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // A nested destructive action cannot outlive the target it was opened for.
    cx.update(|window, cx| open_drawer(key, window, cx));
    shown(cx, "remove-installed-platform");
    let remove = cx
        .debug_bounds("remove-installed-platform")
        .unwrap()
        .center();
    click(cx, remove.x, remove.y);
    assert_eq!(modal_ids(cx).len(), 2);
    shell.target.update(cx, |m, cx| m.switch("wsl-ubuntu", cx));
    settle(cx, |cx| {
        shell.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    redraw(cx);
    assert!(modal_ids(cx).is_empty());

    shell.target.update(cx, |m, cx| m.switch("local", cx));
    settle(cx, |cx| {
        shell.target.read(cx).state().active().id == "local"
    });
    cx.update(|window, cx| open_drawer(SkillKey::central("viewer"), window, cx));
    open_note_confirmation(cx);
    shell.target.update(cx, |m, cx| m.switch("wsl-ubuntu", cx));
    settle(cx, |cx| {
        shell.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    assert!(modal_ids(cx).is_empty());
}

fn open_note_confirmation(cx: &mut VisualTestContext) {
    shown(cx, "skill-tabs");
    let tabs = bounds(cx, "skill-tabs");
    click(cx, tabs.left() + px(24.), tabs.center().y);
    press(cx, "right right");
    shown(cx, "skill-explanation-cached");
    let regenerate = bounds(cx, "skill-regenerate").center();
    click(cx, regenerate.x, regenerate.y);
    assert_eq!(modal_ids(cx), ["skill-detail", "overwrite-agent-note"]);
}

fn mount_detail_fixture<'a>(
    cx: &'a mut TestAppContext,
    skill_id: &'static str,
    name: &'static str,
    description: &'static str,
    markdown_body: &'static str,
) -> (support::shell::Harness, &'a mut VisualTestContext) {
    cx.executor().allow_parking();
    let root = app_data_root();
    let core = CoreState::pending();
    let skill_dir = root.join("detail-modal-fixtures").join(skill_id);
    let skill_file = skill_dir.join("SKILL.md");
    std::fs::create_dir_all(skill_dir.join("refs")).unwrap();
    std::fs::write(skill_dir.join("refs/guide.md"), "# Guide").unwrap();
    std::fs::write(
        &skill_file,
        format!("---\nname: {name}\nversion: 3\nowner: core\n---\n{markdown_body}"),
    )
    .unwrap();
    let state = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = test_support::app_state(test_support::mem_pool_single_conn().await);
            for agent in db::get_all_agents(&state.db).await.unwrap() {
                let dir = if agent.id == "central" {
                    paths::central_skills_dir()
                } else {
                    paths::app_data_dir().join("platforms").join(&agent.id)
                };
                test_support::set_agent_dir(&state.db, &agent.id, &dir).await;
            }
            db::upsert_skill(
                &state.db,
                &db::Skill {
                    id: skill_id.into(),
                    uid: format!("uid-{skill_id}"),
                    name: name.into(),
                    file_path: skill_file.to_string_lossy().into_owned(),
                    description: Some(description.into()),
                    canonical_path: None,
                    is_central: true,
                    source: Some("manual".into()),
                    content: None,
                    scanned_at: "2026-12-22T00:00:00Z".into(),
                    fs_created_at: None,
                    fs_updated_at: None,
                },
            )
            .await
            .unwrap();
            db::upsert_skill_installation(
                &state.db,
                &db::SkillInstallation {
                    skill_id: skill_id.into(),
                    agent_id: "claude-code".into(),
                    installed_path: skill_dir.to_string_lossy().into_owned(),
                    link_type: "copy".into(),
                    symlink_target: None,
                    created_at: "2026-12-22T00:00:00Z".into(),
                },
            )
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
    settle(cx, |cx| h.central.read(cx).library().is_some());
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

#[gpui::test]
fn skill_detail_modal_clamps_merges_header_splits_on_clamped_width_and_scrolls_independently(
    cx: &mut TestAppContext,
) {
    let _lang = read_english_language();
    let long_doc: &'static str = Box::leak(
        std::iter::once("```rust\nfn top_marker() {}\n```\n\n".to_owned())
            .chain((0..60).map(|i| {
                format!("Paragraph {i}: detailed documentation line for scroll verification.\n\n")
            }))
            .collect::<String>()
            .into_boxed_str(),
    );
    let long_name = "Ultra Long Skill Name For Modal Header Truncation Check";
    let long_desc = "Detailed single-line truncated description that reveals its full text in a flat tooltip on hover.";
    let (h, cx) = mount_detail_fixture(cx, "modal-reader", long_name, long_desc, long_doc);
    cx.update(|_, cx| {
        theme::set_appearance(
            Appearance {
                backdrop: Backdrop::Opaque,
                mode: Mode::Dark,
            },
            cx,
        )
    });
    redraw(cx);

    // 1. Failed state: merged single header with preview fallback title + dialog-close, Retry in body.
    cx.update(|window, cx| open_drawer(SkillKey::central("does-not-exist"), window, cx));
    shown(cx, "skill-failed");
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    assert!(
        cx.debug_bounds("detail-modal-install").is_none(),
        "failed state must hide header quick install button"
    );
    let failed_surface = bounds(cx, "modal-surface");
    let failed_header = bounds(cx, "detail-modal-header");
    assert!(
        (failed_header.origin.y - failed_surface.origin.y).abs() <= px(2.),
        "failed state must have a single merged header at top of modal-surface"
    );
    assert!(
        (failed_header.size.height - token_size::DIALOG_HEADER_H).abs() <= px(1.),
        "merged header height should align to 52 px: {failed_header:?}"
    );
    assert!(cx.debug_bounds("dialog-close").is_some());
    let close = bounds(cx, "dialog-close").center();
    click(cx, close.x, close.y);
    assert!(modal_ids(cx).is_empty());

    // 2. Ready state: open from Central skill card and verify clamping across 760x480, 1024x640, 1920x1080.
    shown(cx, "skill-card-modal-reader");
    let card_title = bounds(cx, "skill-card-name-modal-reader").center();
    click(cx, card_title.x, card_title.y);
    shown(cx, "skill-markdown");
    assert_eq!(modal_ids(cx), ["skill-detail"]);

    for (vw, vh, want_w, want_h) in [
        (760., 480., 728., 408.),
        (1024., 640., 992., 568.),
        (1280., 800., 1248., 728.),
        (1920., 1080., 1320., 860.),
    ] {
        cx.simulate_resize(size(px(vw), px(vh)));
        redraw(cx);
        let surface = bounds(cx, "modal-surface");
        let header = bounds(cx, "detail-modal-header");
        let center_y = (px(vh) + token_size::TITLE_BAR) / 2.;
        assert!(
            (surface.size.width - px(want_w)).abs() <= px(1.)
                && (surface.size.height - px(want_h)).abs() <= px(1.),
            "viewport {vw}x{vh}: got {:?}, expected {want_w}x{want_h}",
            surface.size
        );
        assert!(
            (surface.center().x - px(vw / 2.)).abs() <= px(1.5)
                && (surface.center().y - center_y).abs() <= px(1.5),
            "viewport {vw}x{vh}: must stay centered below title bar: {surface:?}"
        );
        assert!(
            (header.origin.y - surface.origin.y).abs() <= px(2.),
            "viewport {vw}x{vh}: single merged header must sit at top of modal-surface"
        );
    }

    // At 1920x1080 (clamped width 1120 px), modal body fills clamped width (> 980 px standalone cap).
    let modal_body = bounds(cx, "detail-modal-content");
    assert!(
        modal_body.size.width > token_size::DETAIL_W + px(40.),
        "modal mode must remove 980 px inner cap: got {:?}",
        modal_body.size.width
    );

    // Ready header tooltips on title and subtitle.
    for (selector, tooltip) in [
        (
            "detail-modal-title",
            Box::leak(format!("flat-tooltip:{long_name}").into_boxed_str()) as &'static str,
        ),
        (
            "detail-modal-subtitle",
            Box::leak(format!("flat-tooltip:{long_desc}").into_boxed_str()) as &'static str,
        ),
    ] {
        let pos = bounds(cx, selector).center();
        cx.simulate_mouse_move(pos, None, Modifiers::default());
        redraw(cx);
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        redraw(cx);
        assert!(
            cx.debug_bounds(tooltip).is_some(),
            "hovering {selector} must show full flat tooltip {tooltip}"
        );
    }

    // Opaque cards need a decorative line computed on the modal ground.
    let dark_opaque = Appearance {
        backdrop: Backdrop::Opaque,
        mode: Mode::Dark,
    }
    .tokens();
    let want_hairline = Hsla::from(dark_opaque.surface_hairline(dark_opaque.dialog_ground()));
    let modal_hairline_quads = cx.update(|window, _| {
        window
            .painted_quads()
            .iter()
            .filter(|q| q.border_color == want_hairline)
            .count()
    });
    assert!(
        modal_hairline_quads >= 2,
        "reader card and inspector sections must paint surface_hairline(dialog_ground()), found {modal_hairline_quads}"
    );

    // 3. Discriminator viewports for clamped-width 800 px split threshold + live resize.
    // 760x480 -> clamped 728 < 800 -> 4th Metadata tab (no side inspector).
    cx.simulate_resize(size(px(760.), px(480.)));
    redraw(cx);
    assert!(
        cx.debug_bounds("detail-inspector").is_none(),
        "760x480 (clamped 728) must fold inspector into 4th Metadata tab"
    );

    // 831x640 -> clamped 799 < 800 -> 4th Metadata tab.
    cx.simulate_resize(size(px(831.), px(640.)));
    redraw(cx);
    assert!(
        cx.debug_bounds("detail-inspector").is_none(),
        "831x640 (clamped 799 < 800) must fold inspector into 4th Metadata tab"
    );
    // Navigate to 4th tab (Metadata) and verify inspector renders there
    // without a double-stacked modal_card_surface wrapper around it.
    let tabs = bounds(cx, "skill-tabs");
    click(cx, tabs.left() + px(24.), tabs.center().y);
    press(cx, "right right right");
    shown(cx, "detail-inspector");
    assert!(
        cx.debug_bounds("detail-reader-card").is_none(),
        "folded Metadata tab must not wrap the inspector in an extra reader card"
    );

    // Live resize across threshold to 832x640 -> clamped 800 >= 800 -> two columns!
    cx.simulate_resize(size(px(832.), px(640.)));
    redraw(cx);
    shown(cx, "skill-markdown");
    shown(cx, "detail-inspector");
    let inspector_832 = bounds(cx, "detail-inspector");
    assert!(
        (inspector_832.size.width - token_size::DETAIL_ASIDE).abs() <= px(2.),
        "832x640 (clamped 800) must show 336 px right inspector: {inspector_832:?}"
    );
    assert_eq!(token_size::DETAIL_ASIDE, px(336.));

    // Live resize back below threshold to 831x640 -> folds back into 4th tab immediately.
    cx.simulate_resize(size(px(831.), px(640.)));
    redraw(cx);
    assert!(
        cx.debug_bounds("detail-inspector").is_none(),
        "live resize 832 -> 831 must immediately fold inspector back into 4th tab"
    );

    // 4. Independent scrolling at 1024x640 (two columns, 992x568).
    cx.simulate_resize(size(px(1024.), px(640.)));
    redraw(cx);
    shown(cx, "skill-markdown");
    shown(cx, "detail-inspector");
    let header_before = bounds(cx, "detail-modal-header");
    let inspector_rect = bounds(cx, "detail-inspector");
    let markdown_rect = bounds(cx, "skill-markdown");
    let platforms_before = bounds(cx, "detail-platforms").origin.y;

    // Inspector sections follow priority order: platforms < metadata < files < collections < projects < frontmatter.
    let p_y = bounds(cx, "detail-platforms").origin.y;
    let m_y = bounds(cx, "detail-metadata").origin.y;
    let f_y = bounds(cx, "detail-files").origin.y;
    let c_y = bounds(cx, "detail-collections").origin.y;
    let pr_y = bounds(cx, "detail-projects").origin.y;
    let fm_y = bounds(cx, "skill-frontmatter").origin.y;
    assert!(
        p_y < m_y && m_y < f_y && f_y < c_y && c_y < pr_y && pr_y < fm_y,
        "unexpected inspector section order: platforms={p_y:?}, metadata={m_y:?}, files={f_y:?}, collections={c_y:?}, projects={pr_y:?}, frontmatter={fm_y:?}"
    );

    // Scroll right inspector down -> platforms moves up, header stays fixed.
    cx.simulate_event(ScrollEvent {
        position: inspector_rect.center(),
        delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-200.))),
        ..Default::default()
    });
    redraw(cx);
    redraw(cx);
    let platforms_after_right = bounds(cx, "detail-platforms").origin.y;
    assert!(
        platforms_after_right < platforms_before,
        "right inspector must scroll independently: before={platforms_before:?}, after={platforms_after_right:?}"
    );
    assert_eq!(bounds(cx, "detail-modal-header"), header_before);

    // Scroll left markdown reader -> right inspector does NOT move.
    let inner_quad_y = |cx: &mut VisualTestContext| {
        cx.update(|window, _| {
            let scale = window.scale_factor();
            let rect = markdown_rect.scale(scale);
            let min_h = px(16.).scale(scale);
            let max_h = (markdown_rect.size.height - px(40.)).scale(scale);
            window
                .painted_quads()
                .iter()
                .filter(|q| {
                    q.bounds.origin.x >= rect.left()
                        && q.bounds.right() <= rect.right()
                        && q.bounds.origin.y >= rect.top()
                        && q.bounds.size.height >= min_h
                        && q.bounds.size.height < max_h
                })
                .map(|q| q.bounds.origin.y)
                .min()
        })
    };
    let top_code_y_before = inner_quad_y(cx);
    cx.simulate_event(ScrollEvent {
        position: markdown_rect.center(),
        delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-240.))),
        ..Default::default()
    });
    redraw(cx);
    redraw(cx);
    let platforms_after_left = bounds(cx, "detail-platforms").origin.y;
    assert_eq!(
        platforms_after_left, platforms_after_right,
        "scrolling left reader must not scroll right inspector"
    );
    let before_y =
        top_code_y_before.expect("expected fenced code block quad inside left markdown reader");
    let top_code_y_after = inner_quad_y(cx);
    assert!(
        top_code_y_after != Some(before_y),
        "left markdown reader must scroll independently: before={before_y:?}, after={top_code_y_after:?}"
    );

    // Close modal via close button -> returns cleanly.
    let close = bounds(cx, "dialog-close").center();
    click(cx, close.x, close.y);
    assert!(modal_ids(cx).is_empty());

    // 5. Standalone Route::Skill stays intact (PageHeader, detail-back, 980 px cap, tokens.border).
    cx.simulate_resize(size(px(1920.), px(1080.)));
    redraw(cx);
    h.view.update(cx, |v, cx| {
        v.navigate(Route::Skill(SkillKey::central("modal-reader")), cx)
    });
    shown(cx, "skill-markdown");
    assert!(cx.debug_bounds("detail-modal-header").is_none());
    assert!(cx.debug_bounds("page-header-title").is_some());
    let standalone_body = bounds(cx, "detail-standalone-content");
    assert!(
        standalone_body.size.width <= token_size::DETAIL_W + px(1.),
        "standalone Route::Skill must keep 980 px cap: {:?}",
        standalone_body.size.width
    );
    // In Opaque chains `dialog_ground()` equals `flyout() == card_bg`, so the
    // inner `preview_inline` code-block hairline matches `want_hairline` while
    // outer standalone cards keep plain `tokens.border`.
    let standalone_md = bounds(cx, "skill-markdown");
    let standalone_hairline_quads = cx.update(|window, _| {
        let md_scaled = standalone_md.scale(window.scale_factor());
        window
            .painted_quads()
            .iter()
            .filter(|q| q.border_color == want_hairline && !md_scaled.contains(&q.bounds.origin))
            .count()
    });
    assert_eq!(
        standalone_hairline_quads, 0,
        "standalone Route::Skill cards must keep plain page borders instead of modal hairline"
    );
    let sp_y = bounds(cx, "detail-platforms").origin.y;
    let sm_y = bounds(cx, "detail-metadata").origin.y;
    let sf_y = bounds(cx, "detail-files").origin.y;
    let sc_y = bounds(cx, "detail-collections").origin.y;
    let spr_y = bounds(cx, "detail-projects").origin.y;
    let sfm_y = bounds(cx, "skill-frontmatter").origin.y;
    assert!(
        sp_y < sm_y && sm_y < sf_y && sf_y < sc_y && sc_y < spr_y && spr_y < sfm_y,
        "standalone Route::Skill must share inspector order"
    );
}

#[gpui::test]
fn skill_detail_modal_loading_state_shows_single_merged_header_and_close_button(
    cx: &mut TestAppContext,
) {
    let _lang = read_english_language();
    cx.executor().allow_parking();
    let _ = app_data_root();
    let pending = CoreState::pending();
    let (h, cx) = mount_shell_with(cx, ShellOptions::default());
    cx.update(|_, cx| {
        DetailServices::install(
            pending,
            h.platforms.clone(),
            h.central.clone(),
            h.target.clone(),
            cx,
        )
    });
    cx.update(|window, cx| open_drawer(SkillKey::central("pending-skill"), window, cx));
    shown(cx, "skill-loading");
    let surface = bounds(cx, "modal-surface");
    let header = bounds(cx, "detail-modal-header");
    assert!(
        (header.origin.y - surface.origin.y).abs() <= px(2.),
        "loading state must render a single merged header at top of modal-surface"
    );
    assert!(
        cx.debug_bounds("detail-modal-install").is_none(),
        "loading state must hide header quick install button"
    );
    assert!(cx.debug_bounds("dialog-close").is_some());
    let close = bounds(cx, "dialog-close").center();
    click(cx, close.x, close.y);
    assert!(modal_ids(cx).is_empty());
}

fn hover_tooltip(cx: &mut VisualTestContext, selector: &'static str, tooltip: &'static str) {
    let pos = bounds(cx, selector).center();
    cx.simulate_mouse_move(pos, None, Modifiers::default());
    redraw(cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    redraw(cx);
    assert!(
        cx.debug_bounds(tooltip).is_some(),
        "hovering {selector} must show flat tooltip {tooltip}"
    );
}

fn language_lock() -> &'static std::sync::RwLock<()> {
    static LOCK: OnceLock<std::sync::RwLock<()>> = OnceLock::new();
    LOCK.get_or_init(|| std::sync::RwLock::new(()))
}

fn read_english_language() -> std::sync::RwLockReadGuard<'static, ()> {
    language_lock().read().unwrap_or_else(|e| e.into_inner())
}

struct ExclusiveLanguageGuard(#[allow(dead_code)] std::sync::RwLockWriteGuard<'static, ()>);

impl Drop for ExclusiveLanguageGuard {
    fn drop(&mut self) {
        skillport_desktop::i18n::set_language(skillport_desktop::i18n::Language::En);
    }
}

fn lock_language_exclusive(language: skillport_desktop::i18n::Language) -> ExclusiveLanguageGuard {
    let guard = language_lock().write().unwrap_or_else(|e| e.into_inner());
    skillport_desktop::i18n::set_language(language);
    ExclusiveLanguageGuard(guard)
}

#[gpui::test]
fn skill_detail_modal_header_install_visibility_preconditions_and_all_global_installed(
    cx: &mut TestAppContext,
) {
    let _lang = read_english_language();
    use skillport_core::services::central_mutation::{
        acquire_target_mutation_guard, DEFAULT_CENTRAL_MUTATION_TIMEOUT,
    };
    use skillport_core::targets::{ActiveTarget, TargetKind, TargetSummary};
    use skillport_desktop::models::{
        central::management::Change,
        core_future::CoreFuture,
        target::{local_target, TargetSource},
    };
    use skillport_desktop::views::central::actions::InstallRequest;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    };

    struct PausableTargets {
        active_wsl: Mutex<bool>,
        switch_started: Arc<AtomicBool>,
        switch_gate: Arc<Mutex<Option<tokio::sync::oneshot::Sender<()>>>>,
    }

    impl PausableTargets {
        fn wsl(active: bool) -> TargetSummary {
            TargetSummary {
                id: "wsl-ubuntu".into(),
                kind: TargetKind::Wsl,
                label: "Ubuntu".into(),
                is_active: active,
                ..local_target()
            }
        }
    }

    impl TargetSource for PausableTargets {
        fn list(&self) -> CoreFuture<Vec<TargetSummary>> {
            let wsl = *self.active_wsl.lock().unwrap();
            Box::pin(async move {
                let mut local = local_target();
                local.is_active = !wsl;
                Ok(vec![local, Self::wsl(wsl)])
            })
        }

        fn activate(&self, target: String) -> CoreFuture<TargetSummary> {
            let switch_started = self.switch_started.clone();
            let switch_gate = self.switch_gate.clone();
            let active_wsl = target == "wsl-ubuntu";
            Box::pin(async move {
                if active_wsl {
                    let (tx, rx) = tokio::sync::oneshot::channel();
                    *switch_gate.lock().unwrap() = Some(tx);
                    switch_started.store(true, Ordering::Release);
                    let _ = rx.await;
                    return Err(skillport_core::ipc_error::IpcError::new(
                        "target.cancelled",
                        "switch cancelled in fixture",
                        false,
                    ));
                }
                Ok(local_target())
            })
        }

        fn probe_ssh(&self, _: String) -> CoreFuture<bool> {
            Box::pin(async { Ok(false) })
        }
    }

    cx.executor().allow_parking();
    let root = app_data_root();
    let core = CoreState::pending();
    let state = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = test_support::app_state(test_support::mem_pool_single_conn().await);
            for agent in db::get_all_agents(&state.db).await.unwrap() {
                let dir = if agent.id == "central" {
                    paths::central_skills_dir()
                } else {
                    paths::app_data_dir().join("sd03-platforms").join(&agent.id)
                };
                test_support::set_agent_dir(&state.db, &agent.id, &dir).await;
            }
            // Central skill already installed on every enabled global platform.
            let central_dir = paths::central_skills_dir().join("all-global");
            test_support::seed_central_skill(
                &state.db,
                &central_dir,
                "all-global",
                "Installed everywhere globally",
            )
            .await;
            for agent_id in ["claude-code", "codex", "cursor", "kiro"] {
                let inst_dir = paths::app_data_dir()
                    .join("sd03-platforms")
                    .join(agent_id)
                    .join("all-global");
                test_support::write_skill_md(&inst_dir, "all-global", Some("installed"));
                db::upsert_skill_installation(
                    &state.db,
                    &db::SkillInstallation {
                        skill_id: "all-global".into(),
                        agent_id: agent_id.into(),
                        installed_path: inst_dir.to_string_lossy().into_owned(),
                        link_type: "copy".into(),
                        symlink_target: None,
                        created_at: "2026-12-22T00:00:00Z".into(),
                    },
                )
                .await
                .unwrap();
            }
            // Read-only plugin observation on claude-code (even with matching Central skill).
            let plugin_dir = paths::app_data_dir().join("sd03-plugins/ro-plugin");
            let plugin_file =
                test_support::write_skill_md(&plugin_dir, "all-global", Some("plugin"))
                    .join("SKILL.md");
            db::upsert_agent_skill_observation(
                &state.db,
                &db::AgentSkillObservation {
                    row_id: "ro-plugin-row".into(),
                    agent_id: "claude-code".into(),
                    skill_id: "all-global".into(),
                    name: "Read-only Plugin".into(),
                    description: Some("Plugin copy".into()),
                    file_path: plugin_file.to_string_lossy().into(),
                    dir_path: plugin_dir.to_string_lossy().into(),
                    source_kind: "plugin".into(),
                    source_root: plugin_dir.parent().unwrap().to_string_lossy().into(),
                    link_type: "copy".into(),
                    symlink_target: None,
                    is_read_only: true,
                    scanned_at: "2026-12-22T00:00:00Z".into(),
                    fs_created_at: None,
                    fs_updated_at: None,
                },
            )
            .await
            .unwrap();
            // Standalone non-central platform skill (no Central skills table row).
            let standalone_dir = paths::app_data_dir().join("sd03-platforms/claude-code/solo");
            let standalone_file =
                test_support::write_skill_md(&standalone_dir, "solo-skill", Some("standalone"))
                    .join("SKILL.md");
            db::upsert_agent_skill_observation(
                &state.db,
                &db::AgentSkillObservation {
                    row_id: "solo-row".into(),
                    agent_id: "claude-code".into(),
                    skill_id: "solo-skill".into(),
                    name: "Solo Platform Skill".into(),
                    description: Some("Standalone only".into()),
                    file_path: standalone_file.to_string_lossy().into(),
                    dir_path: standalone_dir.to_string_lossy().into(),
                    source_kind: "user".into(),
                    source_root: standalone_dir.parent().unwrap().to_string_lossy().into(),
                    link_type: "copy".into(),
                    symlink_target: None,
                    is_read_only: false,
                    scanned_at: "2026-12-22T00:00:00Z".into(),
                    fs_created_at: None,
                    fs_updated_at: None,
                },
            )
            .await
            .unwrap();
            state
        }))
        .unwrap();
    let db_pool = state.db.clone();
    assert!(core.install(state));
    let switch_started = Arc::new(AtomicBool::new(false));
    let switch_gate = Arc::new(Mutex::new(None));
    let target_source = Arc::new(PausableTargets {
        active_wsl: Mutex::new(false),
        switch_started: switch_started.clone(),
        switch_gate: switch_gate.clone(),
    });
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core.clone()),
            target_source: Some(target_source),
            ..Default::default()
        },
    );
    settle(cx, |cx| h.central.read(cx).library().is_some());
    cx.update(|_, cx| {
        DetailServices::install(
            core.clone(),
            h.platforms.clone(),
            h.central.clone(),
            h.target.clone(),
            cx,
        )
    });

    // 1. Read-only skill hides header install button.
    cx.update(|window, cx| {
        open_drawer(
            SkillKey::platform("all-global", "claude-code", "ro-plugin-row"),
            window,
            cx,
        )
    });
    shown(cx, "skill-markdown");
    assert!(
        cx.debug_bounds("detail-modal-install").is_none(),
        "read-only plugin skill must hide header install button"
    );
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // 2. Non-central standalone platform skill hides header install button.
    cx.update(|window, cx| {
        open_drawer(
            SkillKey::platform("solo-skill", "claude-code", "solo-row"),
            window,
            cx,
        )
    });
    shown(cx, "skill-markdown");
    assert!(
        cx.debug_bounds("detail-modal-install").is_none(),
        "standalone non-central platform skill must hide header install button"
    );
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // 3. Central skill present in DB (detail loads) but missing from retained Central snapshot:
    // button renders disabled with tooltip and never silently no-ops.
    let late_dir = paths::central_skills_dir().join("late-central");
    let pool_for_late = db_pool.clone();
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            test_support::seed_central_skill(
                &pool_for_late,
                &late_dir,
                "late-central",
                "Not yet in Central snapshot",
            )
            .await;
        }))
        .unwrap();
    cx.update(|window, cx| open_drawer(SkillKey::central("late-central"), window, cx));
    shown(cx, "skill-markdown");
    shown(cx, "detail-modal-install");
    hover_tooltip(
        cx,
        "detail-modal-install",
        "flat-tooltip:This skill is not in the current Central Skills snapshot yet.",
    );
    let pos = bounds(cx, "detail-modal-install").center();
    click(cx, pos.x, pos.y);
    assert_eq!(
        modal_ids(cx),
        ["skill-detail"],
        "disabled button for missing snapshot row must not open central-manage"
    );
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // 4. All enabled global platforms already installed: header install button stays ENABLED,
    // sits left of dialog-close, opens central-manage, and allows switching to Project mode to install.
    cx.update(|window, cx| open_drawer(SkillKey::central("all-global"), window, cx));
    shown(cx, "skill-markdown");
    shown(cx, "detail-modal-install");
    let install_bounds = bounds(cx, "detail-modal-install");
    let close_bounds = bounds(cx, "dialog-close");
    assert!(
        install_bounds.right() <= close_bounds.left(),
        "quick install button must sit left of close button: install={install_bounds:?}, close={close_bounds:?}"
    );
    click(cx, install_bounds.center().x, install_bounds.center().y);
    shown(cx, "central-confirm");
    assert_eq!(modal_ids(cx), ["skill-detail", "central-manage"]);

    // Switch to Project mode and submit install to a local project directory.
    let project_dir = root.join("sd03-project-workspace");
    std::fs::create_dir_all(&project_dir).unwrap();
    let project_tab = bounds(cx, "target-mode-1").center();
    click(cx, project_tab.x, project_tab.y);
    shown(cx, "install-project-path");
    let path_field = bounds(cx, "install-project-path").center();
    click(cx, path_field.x, path_field.y);
    cx.simulate_input(&project_dir.to_string_lossy());
    redraw(cx);
    let copy_radio = bounds(cx, "install-copy").center();
    click(cx, copy_radio.x, copy_radio.y);
    let confirm = bounds(cx, "central-confirm").center();
    click(cx, confirm.x, confirm.y);
    settle(cx, |cx| !h.central.read(cx).mutating());
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    assert!(
        project_dir
            .join(".kiro/skills/all-global/SKILL.md")
            .is_file()
            || project_dir
                .join(".agents/skills/all-global/SKILL.md")
                .is_file(),
        "project mode install from header quick install must write into the project directory"
    );
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // 5. Projecting precondition: typing in Central search starts a real debounced projection ->
    // button is disabled until projection finishes, then re-enables; holding projecting also shows tooltip.
    let search = bounds(cx, "central-search").center();
    click(cx, search.x, search.y);
    cx.simulate_input("a");
    redraw(cx);
    cx.update(|window, cx| open_drawer(SkillKey::central("all-global"), window, cx));
    shown(cx, "skill-markdown");
    shown(cx, "detail-modal-install");
    assert!(
        h.central.read_with(cx, |m, _| m.projecting()),
        "debounced search projection must report projecting on CentralModel"
    );
    let pos = bounds(cx, "detail-modal-install").center();
    click(cx, pos.x, pos.y);
    assert_eq!(
        modal_ids(cx),
        ["skill-detail"],
        "must stay disabled while Central is projecting"
    );
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(40));
    settle(cx, |cx| !h.central.read(cx).projecting());
    // Also verify the projecting flat tooltip while projecting is active across the hover delay.
    h.central.update(cx, |m, cx| m.set_projecting(true, cx));
    redraw(cx);
    hover_tooltip(
        cx,
        "detail-modal-install",
        "flat-tooltip:Central Skills list is refreshing. Try again in a moment.",
    );
    h.central.update(cx, |m, cx| m.set_projecting(false, cx));
    redraw(cx);
    let pos = bounds(cx, "detail-modal-install").center();
    click(cx, pos.x, pos.y);
    shown(cx, "central-confirm");
    assert_eq!(modal_ids(cx), ["skill-detail", "central-manage"]);
    press(cx, "escape");
    assert_eq!(modal_ids(cx), ["skill-detail"]);

    // 6. Target switching precondition: real TargetModel switch in flight disables button with tooltip.
    h.target.update(cx, |m, cx| m.switch("wsl-ubuntu", cx));
    settle(cx, |_| switch_started.load(Ordering::Acquire));
    redraw(cx);
    let pos = bounds(cx, "detail-modal-install").center();
    click(cx, pos.x, pos.y);
    assert_eq!(
        modal_ids(cx),
        ["skill-detail"],
        "must stay disabled while switching target"
    );
    hover_tooltip(
        cx,
        "detail-modal-install",
        "flat-tooltip:Unavailable while switching deployment targets.",
    );
    if let Some(tx) = switch_gate.lock().unwrap().take() {
        let _ = tx.send(());
    }
    settle(cx, |cx| h.target.read(cx).state().switching().is_none());

    // 7. Mutating precondition: real in-flight Central mutation disables button with tooltip.
    let (guard_ready_tx, guard_ready_rx) = std::sync::mpsc::channel();
    let (release_guard_tx, release_guard_rx) = tokio::sync::oneshot::channel::<()>();
    let _guard_task = runtime::spawn(async move {
        let _guard = acquire_target_mutation_guard(
            &ActiveTarget::Local,
            "sd03-test-hold",
            DEFAULT_CENTRAL_MUTATION_TIMEOUT,
        )
        .await
        .unwrap();
        let _ = guard_ready_tx.send(());
        let _ = release_guard_rx.await;
    });
    guard_ready_rx.recv().unwrap();
    let started = h.central.update(cx, |m, cx| {
        m.change(
            Change::Install(
                vec!["all-global".into()],
                InstallRequest {
                    agents: vec!["kiro".into()],
                    symlink: false,
                    project: None,
                },
            ),
            "local",
            cx,
        )
    });
    assert!(started);
    redraw(cx);
    let pos = bounds(cx, "detail-modal-install").center();
    click(cx, pos.x, pos.y);
    assert_eq!(
        modal_ids(cx),
        ["skill-detail"],
        "must stay disabled while Central mutation is running"
    );
    hover_tooltip(
        cx,
        "detail-modal-install",
        "flat-tooltip:Wait for the current Central Skills operation to finish.",
    );
    let _ = release_guard_tx.send(());
    settle(cx, |cx| !h.central.read(cx).mutating());
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

#[gpui::test]
fn skill_detail_modal_header_install_disabled_when_central_not_ready(cx: &mut TestAppContext) {
    let _lang = read_english_language();
    cx.executor().allow_parking();
    let _ = app_data_root();
    let core = CoreState::pending();
    let state = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = test_support::app_state(test_support::mem_pool_single_conn().await);
            for agent in db::get_all_agents(&state.db).await.unwrap() {
                let dir = if agent.id == "central" {
                    paths::central_skills_dir()
                } else {
                    paths::app_data_dir().join("sd03-unready").join(&agent.id)
                };
                test_support::set_agent_dir(&state.db, &agent.id, &dir).await;
            }
            test_support::seed_central_skill(
                &state.db,
                &paths::central_skills_dir().join("unready-skill"),
                "unready-skill",
                "Central not loaded fixture",
            )
            .await;
            state
        }))
        .unwrap();
    assert!(core.install(state));
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_error: Some("library offline"),
            ..Default::default()
        },
    );
    cx.update(|_, cx| {
        DetailServices::install(
            core,
            h.platforms.clone(),
            h.central.clone(),
            h.target.clone(),
            cx,
        )
    });
    cx.update(|window, cx| open_drawer(SkillKey::central("unready-skill"), window, cx));
    shown(cx, "skill-markdown");
    shown(cx, "detail-modal-install");
    let pos = bounds(cx, "detail-modal-install").center();
    click(cx, pos.x, pos.y);
    assert_eq!(
        modal_ids(cx),
        ["skill-detail"],
        "must stay disabled when Central library is not ready"
    );
    hover_tooltip(
        cx,
        "detail-modal-install",
        "flat-tooltip:Central Skills library is not ready for this target yet.",
    );
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

#[gpui::test]
fn skill_detail_modal_auto_reloads_platforms_and_projects_on_local_install_and_respects_target_isolation(
    cx: &mut TestAppContext,
) {
    use skillport_desktop::models::central::management::{Finished, Report};

    let _lang = read_english_language();
    cx.executor().allow_parking();
    let root = app_data_root();
    let core = CoreState::pending();
    let state = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = test_support::app_state(test_support::mem_pool_single_conn().await);
            for agent in db::get_all_agents(&state.db).await.unwrap() {
                let dir = if agent.id == "central" {
                    paths::central_skills_dir()
                } else {
                    paths::app_data_dir()
                        .join("sd03-sync-platforms")
                        .join(&agent.id)
                };
                test_support::set_agent_dir(&state.db, &agent.id, &dir).await;
            }
            let central_dir = paths::central_skills_dir().join("sync-alpha");
            test_support::seed_central_skill(
                &state.db,
                &central_dir,
                "sync-alpha",
                "Auto reload verification skill",
            )
            .await;
            let claude_dir =
                paths::app_data_dir().join("sd03-sync-platforms/claude-code/sync-alpha");
            test_support::write_skill_md(&claude_dir, "sync-alpha", Some("installed"));
            db::upsert_skill_installation(
                &state.db,
                &db::SkillInstallation {
                    skill_id: "sync-alpha".into(),
                    agent_id: "claude-code".into(),
                    installed_path: claude_dir.to_string_lossy().into_owned(),
                    link_type: "copy".into(),
                    symlink_target: None,
                    created_at: "2026-12-22T00:00:00Z".into(),
                },
            )
            .await
            .unwrap();
            state
        }))
        .unwrap();
    let pool = state.db.clone();
    assert!(core.install(state));
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core.clone()),
            ..Default::default()
        },
    );
    settle(cx, |cx| h.central.read(cx).library().is_some());
    cx.update(|_, cx| {
        DetailServices::install(
            core,
            h.platforms.clone(),
            h.central.clone(),
            h.target.clone(),
            cx,
        )
    });

    // Open Skill Detail at wide viewport so inspector is visible right away.
    cx.simulate_resize(size(px(1200.), px(900.)));
    redraw(cx);
    cx.update(|window, cx| open_drawer(SkillKey::central("sync-alpha"), window, cx));
    shown(cx, "skill-markdown");
    shown(cx, "detail-installed-platform-claude-code");
    assert!(cx.debug_bounds("detail-installed-platform-kiro").is_none());
    shown(cx, "detail-projects");
    assert!(cx.debug_bounds("detail-project-sd03-sync-proj").is_none());

    // 1. Install to Kiro via header quick install button -> Installed platforms reloads automatically.
    let install = bounds(cx, "detail-modal-install").center();
    click(cx, install.x, install.y);
    shown(cx, "central-confirm");
    assert_eq!(modal_ids(cx), ["skill-detail", "central-manage"]);
    let copy_radio = bounds(cx, "install-copy").center();
    click(cx, copy_radio.x, copy_radio.y);
    let uncheck_claude = bounds(cx, "install-target-claude-code").center();
    click(cx, uncheck_claude.x, uncheck_claude.y);
    let uncheck_codex = bounds(cx, "install-target-codex").center();
    click(cx, uncheck_codex.x, uncheck_codex.y);
    let confirm = bounds(cx, "central-confirm").center();
    click(cx, confirm.x, confirm.y);
    settle(cx, |cx| !h.central.read(cx).mutating());
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    shown(cx, "detail-installed-platform-kiro");

    // 2. Install into a local project directory via Project mode -> Projects section reloads automatically.
    let project_dir = root.join("sd03-sync-proj");
    std::fs::create_dir_all(&project_dir).unwrap();
    let install = bounds(cx, "detail-modal-install").center();
    click(cx, install.x, install.y);
    shown(cx, "central-confirm");
    let project_tab = bounds(cx, "target-mode-1").center();
    click(cx, project_tab.x, project_tab.y);
    shown(cx, "install-project-path");
    let path_field = bounds(cx, "install-project-path").center();
    click(cx, path_field.x, path_field.y);
    cx.simulate_input(&project_dir.to_string_lossy());
    redraw(cx);
    let copy_radio = bounds(cx, "install-copy").center();
    click(cx, copy_radio.x, copy_radio.y);
    let confirm = bounds(cx, "central-confirm").center();
    click(cx, confirm.x, confirm.y);
    settle(cx, |cx| !h.central.read(cx).mutating());
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    // Scroll inspector down to reveal Projects section if needed.
    shown(cx, "detail-inspector");
    let inspector = bounds(cx, "detail-inspector");
    cx.simulate_event(ScrollEvent {
        position: inspector.center(),
        delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-400.))),
        ..Default::default()
    });
    redraw(cx);
    shown(cx, "detail-project-sd03-sync-proj");

    // 3. Target-mismatch and zero-succeeded management completion events must NOT reload the modal;
    // only a matching-target completion with succeeded > 0 triggers reload.
    let codex_dir = paths::app_data_dir().join("sd03-sync-platforms/codex/sync-alpha");
    let pool_for_codex = pool.clone();
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            test_support::write_skill_md(&codex_dir, "sync-alpha", Some("codex"));
            db::upsert_skill_installation(
                &pool_for_codex,
                &db::SkillInstallation {
                    skill_id: "sync-alpha".into(),
                    agent_id: "codex".into(),
                    installed_path: codex_dir.to_string_lossy().into_owned(),
                    link_type: "copy".into(),
                    symlink_target: None,
                    created_at: "2026-12-22T00:00:00Z".into(),
                },
            )
            .await
            .unwrap();
        }))
        .unwrap();
    // Scroll inspector back to top so Installed platforms is visible.
    cx.simulate_event(ScrollEvent {
        position: inspector.center(),
        delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(400.))),
        ..Default::default()
    });
    redraw(cx);
    assert!(cx.debug_bounds("detail-installed-platform-codex").is_none());

    h.central.update(cx, |_, cx| {
        cx.emit(Finished {
            target: "wsl-ubuntu".into(),
            refresh: true,
            projects: false,
            result: Ok(Report {
                succeeded: 1,
                ..Default::default()
            }),
        });
    });
    for _ in 0..10 {
        redraw(cx);
    }
    assert!(cx.debug_bounds("detail-installed-platform-kiro").is_some());
    assert!(
        cx.debug_bounds("detail-installed-platform-codex").is_none(),
        "foreign-target Finished event must not reload local skill detail"
    );

    h.central.update(cx, |_, cx| {
        cx.emit(Finished {
            target: "local".into(),
            refresh: true,
            projects: false,
            result: Ok(Report {
                succeeded: 0,
                skipped: 1,
                ..Default::default()
            }),
        });
    });
    for _ in 0..10 {
        redraw(cx);
    }
    assert!(cx.debug_bounds("detail-installed-platform-kiro").is_some());
    assert!(
        cx.debug_bounds("detail-installed-platform-codex").is_none(),
        "Finished event with succeeded == 0 must not reload skill detail"
    );

    h.central.update(cx, |_, cx| {
        cx.emit(Finished {
            target: "local".into(),
            refresh: true,
            projects: false,
            result: Ok(Report {
                succeeded: 1,
                ..Default::default()
            }),
        });
    });
    shown(cx, "detail-installed-platform-codex");

    // Update completion has a nested report, not management's target and report fields.
    use skillport_desktop::models::central::updates::{self, Kind, Outcome, Updated};
    use skillport_desktop::views::central::updates::Review;
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            db::delete_skill_installation(&pool, "sync-alpha", "codex")
                .await
                .unwrap();
        }))
        .unwrap();
    h.central.update(cx, |model, cx| {
        cx.emit(Updated {
            request: model.update_request(),
            kind: Kind::Write,
            result: Ok(Outcome {
                mirror: None,
                reset: None,
                before_sync: Vec::new(),
                report: Some(updates::Report {
                    succeeded: 1,
                    ..Default::default()
                }),
                review: Ok(Review::empty().into()),
            }),
        });
    });
    shown(cx, "detail-installed-platform-kiro");
    assert!(cx.debug_bounds("detail-installed-platform-codex").is_none());
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

#[gpui::test]
fn skill_detail_modal_remote_target_reloads_installed_platforms_and_omits_local_projects(
    cx: &mut TestAppContext,
) {
    check_remote_reload(cx, TargetKind::Wsl);
}

#[gpui::test]
fn skill_detail_ssh_reloads_installed_platforms_and_omits_local_projects(cx: &mut TestAppContext) {
    check_remote_reload(cx, TargetKind::Ssh);
}

fn check_remote_reload(cx: &mut TestAppContext, kind: TargetKind) {
    use skillport_core::services::central_skills::DirectoryTreeEntry;
    use skillport_core::targets::TargetSummary;
    use skillport_desktop::models::{
        central::management::{Finished, Report},
        core_future::CoreFuture,
        detail::DetailFileSource,
        target::{local_target, TargetSource},
    };
    use std::sync::Arc;

    struct RemoteStubFiles;
    impl DetailFileSource for RemoteStubFiles {
        fn read_file(
            &self,
            _: Arc<skillport_core::AppState>,
            _: String,
            _: SkillKey,
        ) -> CoreFuture<String> {
            Box::pin(async { Ok("# Remote SKILL.md".into()) })
        }
        fn list_tree(
            &self,
            _: Arc<skillport_core::AppState>,
            _: String,
            _: SkillKey,
        ) -> CoreFuture<Vec<DirectoryTreeEntry>> {
            Box::pin(async { Ok(Vec::new()) })
        }
    }

    struct RemoteTargets(TargetSummary);
    impl TargetSource for RemoteTargets {
        fn list(&self) -> CoreFuture<Vec<TargetSummary>> {
            let remote = self.0.clone();
            Box::pin(async move {
                let mut local = local_target();
                local.is_active = false;
                Ok(vec![local, remote])
            })
        }
        fn activate(&self, target: String) -> CoreFuture<TargetSummary> {
            let remote = self.0.clone();
            Box::pin(async move {
                Ok(if target == remote.id {
                    remote
                } else {
                    local_target()
                })
            })
        }
        fn probe_ssh(&self, _: String) -> CoreFuture<bool> {
            Box::pin(async { Ok(true) })
        }
    }

    let (remote_id, setting, config) = match kind {
        TargetKind::Wsl => (
            "wsl-test",
            "wsl_targets_v1",
            r#"[{"id":"wsl-test","label":"Ubuntu WSL","distribution":"Ubuntu","remoteHome":"/home/test","remoteOs":"linux","symlinkEnabled":false}]"#,
        ),
        TargetKind::Ssh => (
            "ssh-test",
            "ssh_targets_v1",
            r#"[{"id":"ssh-test","label":"Lab","host":"lab.example","username":"test","port":22,"authMethod":"key","keyPath":"fixture-key","remoteHome":"/home/test","remoteOs":"linux","symlinkEnabled":false}]"#,
        ),
        TargetKind::Local => unreachable!(),
    };
    let _lang = read_english_language();
    cx.executor().allow_parking();
    let root = app_data_root();
    let core = CoreState::new(root.join(format!("sd03-{remote_id}-state.sqlite")));
    let local_proj_dir = root
        .join(remote_id)
        .join("local-only-project-for-remote-test");
    std::fs::create_dir_all(&local_proj_dir).unwrap();
    let local_proj_path = local_proj_dir.to_string_lossy().into_owned();
    let remote_db_core = core.clone();
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = remote_db_core.get().await.unwrap();
            // The local project and the remote cache deliberately use the same skill ID.
            db::set_setting(&state.db, setting, config).await.unwrap();
            let local_central = paths::app_data_dir().join(remote_id).join("remote-shared");
            test_support::seed_central_skill(
                &state.db,
                &local_central,
                "remote-shared",
                "Local copy with local project",
            )
            .await;
            let project = db::Project {
                id: "local-proj-1".into(),
                path: local_proj_path.clone(),
                name: "local-only-proj".into(),
                pinned: false,
                last_scanned_at: None,
                added_at: "2026-12-22T00:00:00Z".into(),
            };
            db::insert_project(&state.db, &project).await.unwrap();
            db::upsert_project_skill_installation(
                &state.db,
                &db::ProjectSkillInstallation {
                    project_id: "local-proj-1".into(),
                    skill_id: "remote-shared".into(),
                    name: "remote-shared".into(),
                    description: None,
                    file_path: format!("{local_proj_path}/.kiro/skills/remote-shared/SKILL.md"),
                    agent_id: "kiro".into(),
                    installed_path: format!("{local_proj_path}/.kiro/skills/remote-shared"),
                    link_type: "copy".into(),
                    symlink_target: None,
                    source_origin: "central".into(),
                    created_at: "2026-12-22T00:00:00Z".into(),
                },
            )
            .await
            .unwrap();

            db::set_setting(&state.db, "active_target_id_v1", remote_id)
                .await
                .unwrap();
            let ctx = state.resolve_target_context().await.unwrap();
            assert_eq!(ctx.target().id(), remote_id);
            let remote_db = ctx.db();
            db::upsert_skill(
                remote_db,
                &db::Skill {
                    id: "remote-shared".into(),
                    uid: "uid-remote-shared".into(),
                    name: "Remote Shared Skill".into(),
                    file_path: "/home/test/.skillsmanage/skills/remote-shared/SKILL.md".into(),
                    description: Some("Seeded in remote cache".into()),
                    canonical_path: Some("/home/test/.skillsmanage/skills/remote-shared".into()),
                    is_central: true,
                    source: Some("manual".into()),
                    content: None,
                    scanned_at: "2026-12-22T00:00:00Z".into(),
                    fs_created_at: None,
                    fs_updated_at: None,
                },
            )
            .await
            .unwrap();
            db::upsert_skill_installation(
                remote_db,
                &db::SkillInstallation {
                    skill_id: "remote-shared".into(),
                    agent_id: "claude-code".into(),
                    installed_path: "/home/test/.claude/skills/remote-shared".into(),
                    link_type: "copy".into(),
                    symlink_target: None,
                    created_at: "2026-12-22T00:00:00Z".into(),
                },
            )
            .await
            .unwrap();
        }))
        .unwrap();

    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core.clone()),
            target_source: Some(Arc::new(RemoteTargets(TargetSummary {
                id: remote_id.into(),
                kind,
                label: remote_id.into(),
                is_active: true,
                symlink_enabled: Some(false),
                ..local_target()
            }))),
            ..Default::default()
        },
    );
    settle(cx, |cx| {
        h.target.read(cx).state().active().id == remote_id
            && h.target.read(cx).state().is_live()
            && h.central
                .read(cx)
                .library()
                .is_some_and(|lib| lib.target == remote_id)
    });
    cx.update(|_, cx| {
        DetailServices::install_with_file_source(
            core.clone(),
            h.platforms.clone(),
            h.central.clone(),
            h.target.clone(),
            Arc::new(RemoteStubFiles),
            cx,
        );
    });

    cx.simulate_resize(size(px(1200.), px(900.)));
    redraw(cx);
    cx.update(|window, cx| open_drawer(SkillKey::central("remote-shared"), window, cx));
    shown(cx, "skill-markdown");
    shown(cx, "detail-installed-platform-claude-code");
    assert!(
        cx.debug_bounds("detail-installed-platform-kiro").is_none(),
        "kiro is not installed on {remote_id} yet"
    );
    assert!(
        cx.debug_bounds("detail-projects").is_none(),
        "{remote_id} must omit Projects even when the local DB has a matching project"
    );

    // Header install button is enabled on remote target and opens central-manage in remote mode.
    shown(cx, "detail-modal-install");
    let install = bounds(cx, "detail-modal-install").center();
    click(cx, install.x, install.y);
    shown(cx, "central-confirm");
    assert_eq!(modal_ids(cx), ["skill-detail", "central-manage"]);
    press(cx, "escape");
    assert_eq!(modal_ids(cx), ["skill-detail"]);

    // Record a completed install in the isolated remote cache.
    let update_core = core.clone();
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = update_core.get().await.unwrap();
            let ctx = state.resolve_target_context().await.unwrap();
            db::upsert_skill_installation(
                ctx.db(),
                &db::SkillInstallation {
                    skill_id: "remote-shared".into(),
                    agent_id: "kiro".into(),
                    installed_path: "/home/test/.kiro/skills/remote-shared".into(),
                    link_type: "copy".into(),
                    symlink_target: None,
                    created_at: "2026-12-22T00:00:00Z".into(),
                },
            )
            .await
            .unwrap();
        }))
        .unwrap();

    // Foreign target Finished event ("local") must not reload the open remote detail modal.
    h.central.update(cx, |_, cx| {
        cx.emit(Finished {
            target: "local".into(),
            refresh: true,
            projects: false,
            result: Ok(Report {
                succeeded: 1,
                ..Default::default()
            }),
        });
    });
    for _ in 0..10 {
        redraw(cx);
    }
    assert!(cx
        .debug_bounds("detail-installed-platform-claude-code")
        .is_some());
    assert!(
        cx.debug_bounds("detail-installed-platform-kiro").is_none(),
        "foreign local Finished event must not reload {remote_id} detail modal"
    );

    // A matching completion reloads detail: Kiro appears, Projects are still omitted.
    h.central.update(cx, |_, cx| {
        cx.emit(Finished {
            target: remote_id.into(),
            refresh: true,
            projects: false,
            result: Ok(Report {
                succeeded: 1,
                ..Default::default()
            }),
        });
    });
    shown(cx, "detail-installed-platform-kiro");
    assert!(
        cx.debug_bounds("detail-projects").is_none(),
        "{remote_id} must continue omitting local Projects after reload"
    );
    // Restore active_target_id_v1 to local for any sibling tests sharing app_data_root.
    let restore_core = core;
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = restore_core.get().await.unwrap();
            db::set_setting(&state.db, "active_target_id_v1", "local")
                .await
                .unwrap();
        }))
        .unwrap();
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

fn assert_shell_keyboard_reachable(h: &support::shell::Harness, cx: &mut VisualTestContext) {
    let expanded = bounds(cx, "sidebar").size.width;
    assert!(expanded > token_size::SIDEBAR_RAIL_W);
    press(cx, "tab");
    assert!(cx.update(|window, cx| {
        window.focused(cx).is_some()
            && window
                .context_stack()
                .iter()
                .any(|context| context.contains("AppShell"))
    }));
    // The shell root also handles Ctrl+K. Activate the focused sidebar toggle first.
    press(cx, "enter");
    assert_eq!(bounds(cx, "sidebar").size.width, token_size::SIDEBAR_RAIL_W);
    press(cx, "enter");
    assert_eq!(bounds(cx, "sidebar").size.width, expanded);
    press(cx, "ctrl-k");
    assert!(cx.update(|window, cx| h.view.read(cx).palette(window, cx).is_some()));
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

fn failed_switch_preserves_stack(h: &support::shell::Harness, cx: &mut VisualTestContext) {
    // The fixture rejects the SSH probe, so the real TargetModel never commits activation.
    let before = modal_ids(cx);
    h.target.update(cx, |m, cx| m.switch("ssh-lab", cx));
    assert!(cx.update(|_, cx| h.target.read(cx).state().switching() == Some("ssh-lab")));
    assert_eq!(modal_ids(cx), before, "pending switch");
    settle(cx, |cx| h.target.read(cx).state().switching().is_none());
    assert!(cx.update(|_, cx| h.target.read(cx).state().active().id == "local"));
    assert_eq!(modal_ids(cx), before, "failed switch");
}

#[gpui::test]
fn skill_detail_real_target_switch_unlocks_and_closes_nested_manage_and_collection_picker(
    cx: &mut TestAppContext,
) {
    use skillport_core::operations::collections as col_ops;
    use skillport_core::services::central_mutation::{
        acquire_target_mutation_guard, DEFAULT_CENTRAL_MUTATION_TIMEOUT,
    };
    use skillport_core::targets::ActiveTarget;
    use skillport_desktop::ui::modal_locked;

    let _lang = read_english_language();
    cx.executor().allow_parking();
    let _ = app_data_root();
    let core = CoreState::pending();
    let state = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = test_support::app_state(test_support::mem_pool_single_conn().await);
            for agent in db::get_all_agents(&state.db).await.unwrap() {
                let dir = if agent.id == "central" {
                    paths::central_skills_dir()
                } else {
                    paths::app_data_dir()
                        .join("sd03-switch-platforms")
                        .join(&agent.id)
                };
                test_support::set_agent_dir(&state.db, &agent.id, &dir).await;
            }
            test_support::seed_central_skill(
                &state.db,
                &paths::central_skills_dir().join("switch-skill"),
                "switch-skill",
                "Target switch teardown fixture",
            )
            .await;
            col_ops::create_collection(&state, "Switch Set".into(), None)
                .await
                .unwrap();
            state
        }))
        .unwrap();
    let pool = state.db.clone();
    assert!(core.install(state));
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core.clone()),
            ..Default::default()
        },
    );
    settle(cx, |cx| h.central.read(cx).library().is_some());
    cx.update(|_, cx| {
        DetailServices::install(
            core,
            h.platforms.clone(),
            h.central.clone(),
            h.target.clone(),
            cx,
        )
    });
    cx.simulate_resize(size(px(1200.), px(900.)));
    redraw(cx);

    // 1. Real TargetModel switch while skill-detail -> central-manage -> central-platforms -> edit-platform are open.
    cx.update(|window, cx| open_drawer(SkillKey::central("switch-skill"), window, cx));
    shown(cx, "detail-modal-install");
    let install = bounds(cx, "detail-modal-install").center();
    click(cx, install.x, install.y);
    shown(cx, "central-manage-platforms");
    let manage_platforms = bounds(cx, "central-manage-platforms").center();
    click(cx, manage_platforms.x, manage_platforms.y);
    shown(cx, "custom-platform-add");
    let add_platform = bounds(cx, "custom-platform-add").center();
    click(cx, add_platform.x, add_platform.y);
    shown(cx, "custom-platform-form");
    assert_eq!(
        modal_ids(cx),
        [
            "skill-detail",
            "central-manage",
            "central-platforms",
            "edit-platform"
        ]
    );
    failed_switch_preserves_stack(&h, cx);
    h.target.update(cx, |m, cx| m.switch("wsl-ubuntu", cx));
    settle(cx, |cx| {
        h.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    redraw(cx);
    assert!(
        modal_ids(cx).is_empty(),
        "real TargetModel switch must close skill-detail, central-manage, central-platforms, and edit-platform: {:?}",
        modal_ids(cx)
    );

    // Switch back to local and wait for live Central snapshot.
    h.target.update(cx, |m, cx| m.switch("local", cx));
    settle(cx, |cx| {
        h.target.read(cx).state().active().id == "local"
            && h.central
                .read(cx)
                .library()
                .is_some_and(|lib| lib.target == "local")
    });

    // 2. Real TargetModel switch while central-manage is LOCKED mid-write.
    cx.update(|window, cx| open_drawer(SkillKey::central("switch-skill"), window, cx));
    shown(cx, "detail-modal-install");
    let install = bounds(cx, "detail-modal-install").center();
    click(cx, install.x, install.y);
    shown(cx, "central-confirm");
    let copy_radio = bounds(cx, "install-copy").center();
    click(cx, copy_radio.x, copy_radio.y);

    let (guard_ready_tx, guard_ready_rx) = std::sync::mpsc::channel();
    let (release_guard_tx, release_guard_rx) = tokio::sync::oneshot::channel::<()>();
    let _guard_task = runtime::spawn(async move {
        let _guard = acquire_target_mutation_guard(
            &ActiveTarget::Local,
            "sd03-locked-manage-switch",
            DEFAULT_CENTRAL_MUTATION_TIMEOUT,
        )
        .await
        .unwrap();
        let _ = guard_ready_tx.send(());
        let _ = release_guard_rx.await;
    });
    guard_ready_rx.recv().unwrap();

    let confirm = bounds(cx, "central-confirm").center();
    click(cx, confirm.x, confirm.y);
    settle(cx, |cx| h.central.read(cx).mutating());
    assert!(
        cx.update(|w, cx| modal_locked("central-manage", w, cx)),
        "central-manage must be locked while install is in flight"
    );
    press(cx, "escape");
    assert_eq!(
        modal_ids(cx),
        ["skill-detail", "central-manage"],
        "Escape must not dismiss locked central-manage"
    );
    failed_switch_preserves_stack(&h, cx);
    assert!(cx.update(|w, cx| modal_locked("central-manage", w, cx)));

    h.target.update(cx, |m, cx| m.switch("wsl-ubuntu", cx));
    settle(cx, |cx| {
        h.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    redraw(cx);
    assert!(
        modal_ids(cx).is_empty(),
        "real TargetModel switch must unlock and close locked central-manage along with skill-detail: {:?}",
        modal_ids(cx)
    );
    let _ = release_guard_tx.send(());
    assert_shell_keyboard_reachable(&h, cx);

    // Switch back to local and wait for live Central snapshot.
    h.target.update(cx, |m, cx| m.switch("local", cx));
    settle(cx, |cx| {
        h.target.read(cx).state().active().id == "local"
            && h.central
                .read(cx)
                .library()
                .is_some_and(|lib| lib.target == "local")
    });

    // 3. Real TargetModel switch while collection-picker is LOCKED mid-write.
    cx.update(|window, cx| open_drawer(SkillKey::central("switch-skill"), window, cx));
    shown(cx, "detail-inspector");
    let inspector = bounds(cx, "detail-inspector");
    cx.simulate_event(ScrollEvent {
        position: inspector.center(),
        delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-320.))),
        ..Default::default()
    });
    redraw(cx);
    redraw(cx);
    shown(cx, "detail-add-collection");
    let add_col = bounds(cx, "detail-add-collection").center();
    click(cx, add_col.x, add_col.y);
    shown(cx, "choice-0");
    assert_eq!(modal_ids(cx), ["skill-detail", "collection-picker"]);
    let choice = bounds(cx, "choice-0").center();
    click(cx, choice.x, choice.y);

    // Hold the single SQLite pool connection so collection-picker's submit stays genuinely locked.
    let (db_held_tx, db_held_rx) = std::sync::mpsc::channel();
    let (release_db_tx, release_db_rx) = tokio::sync::oneshot::channel::<()>();
    let hold_pool = pool.clone();
    let _db_hold = runtime::spawn(async move {
        let _conn = hold_pool.acquire().await.unwrap();
        let _ = db_held_tx.send(());
        let _ = release_db_rx.await;
    });
    db_held_rx.recv().unwrap();

    let submit = bounds(cx, "picker-submit").center();
    click(cx, submit.x, submit.y);
    redraw(cx);
    assert!(
        cx.update(|w, cx| modal_locked("collection-picker", w, cx)),
        "collection-picker must be locked while submit is in flight"
    );
    press(cx, "escape");
    assert_eq!(
        modal_ids(cx),
        ["skill-detail", "collection-picker"],
        "Escape must not dismiss locked collection-picker"
    );
    failed_switch_preserves_stack(&h, cx);
    assert!(cx.update(|w, cx| modal_locked("collection-picker", w, cx)));

    h.target.update(cx, |m, cx| m.switch("wsl-ubuntu", cx));
    settle(cx, |cx| {
        h.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    redraw(cx);
    assert!(
        modal_ids(cx).is_empty(),
        "real TargetModel switch must unlock and close locked collection-picker along with skill-detail: {:?}",
        modal_ids(cx)
    );
    let _ = release_db_tx.send(());
}

fn mount_platform_observation<'a>(
    cx: &'a mut TestAppContext,
    id: &'static str,
    row: &'static str,
) -> (
    support::shell::Harness,
    db::DbPool,
    &'a mut VisualTestContext,
) {
    cx.executor().allow_parking();
    let _ = app_data_root();
    let core = CoreState::pending();
    let state = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = test_support::app_state(test_support::mem_pool().await);
            for agent in db::get_all_agents(&state.db).await.unwrap() {
                let dir = if agent.id == "central" {
                    paths::central_skills_dir()
                } else {
                    paths::app_data_dir()
                        .join(format!("{id}-platforms"))
                        .join(&agent.id)
                };
                test_support::set_agent_dir(&state.db, &agent.id, &dir).await;
            }
            test_support::seed_central_skill(
                &state.db,
                &paths::central_skills_dir().join(id),
                id,
                "Rescan boundary skill",
            )
            .await;
            let folder = paths::app_data_dir().join(format!("{id}-platforms/claude-code/{id}"));
            let file = test_support::write_skill_md(&folder, id, Some("user")).join("SKILL.md");
            db::upsert_agent_skill_observation(
                &state.db,
                &db::AgentSkillObservation {
                    row_id: row.into(),
                    agent_id: "claude-code".into(),
                    skill_id: id.into(),
                    name: id.into(),
                    description: Some("user".into()),
                    file_path: file.to_string_lossy().into(),
                    dir_path: folder.to_string_lossy().into(),
                    source_kind: "user".into(),
                    source_root: folder.parent().unwrap().to_string_lossy().into(),
                    link_type: "copy".into(),
                    symlink_target: None,
                    is_read_only: false,
                    scanned_at: "2026-12-22T00:00:00Z".into(),
                    fs_created_at: None,
                    fs_updated_at: None,
                },
            )
            .await
            .unwrap();
            state
        }))
        .unwrap();
    let pool = state.db.clone();
    assert!(core.install(state));
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core.clone()),
            ..Default::default()
        },
    );
    settle(cx, |cx| h.central.read(cx).library().is_some());
    cx.update(|_, cx| {
        DetailServices::install(
            core,
            h.platforms.clone(),
            h.central.clone(),
            h.target.clone(),
            cx,
        )
    });

    h.view.update(cx, |v, cx| {
        v.navigate(Route::Platform("claude-code".into()), cx)
    });
    (h, pool, cx)
}

#[gpui::test]
fn skill_detail_same_target_platform_rescan_closes_only_detail_and_preserves_locked_central_manage(
    cx: &mut TestAppContext,
) {
    use skillport_core::services::central_mutation::{
        acquire_target_mutation_guard, DEFAULT_CENTRAL_MUTATION_TIMEOUT,
    };
    use skillport_core::targets::ActiveTarget;
    use skillport_desktop::ui::modal_locked;

    let _lang = read_english_language();
    let (h, pool, cx) = mount_platform_observation(cx, "rescan-shared", "rescan-user-row");
    shown(cx, "skill-card-rescan-user-row");
    cx.update(|_, cx| {
        theme::set_appearance(
            Appearance {
                backdrop: Backdrop::Mica,
                mode: Mode::Light,
            },
            cx,
        )
    });
    let card = bounds(cx, "skill-card-rescan-user-row").center();
    click(cx, card.x, card.y);
    shown(cx, "detail-modal-install");
    assert_eq!(modal_ids(cx), ["skill-detail"]);

    shown(cx, "platform-search");
    assert!(cx.update(|w, _| w.context_stack().iter().any(|c| c.contains("UiModal"))));
    // Open central-manage from detail header and lock it mid-flight via real mutation guard.
    let install = bounds(cx, "detail-modal-install").center();
    click(cx, install.x, install.y);
    shown(cx, "central-confirm");
    assert_eq!(modal_ids(cx), ["skill-detail", "central-manage"]);
    let copy_radio = bounds(cx, "install-copy").center();
    click(cx, copy_radio.x, copy_radio.y);
    let uncheck_claude = bounds(cx, "install-target-claude-code").center();
    click(cx, uncheck_claude.x, uncheck_claude.y);
    let uncheck_codex = bounds(cx, "install-target-codex").center();
    click(cx, uncheck_codex.x, uncheck_codex.y);

    let (guard_ready_tx, guard_ready_rx) = std::sync::mpsc::channel();
    let (release_guard_tx, release_guard_rx) = tokio::sync::oneshot::channel::<()>();
    let _guard_task = runtime::spawn(async move {
        let _guard = acquire_target_mutation_guard(
            &ActiveTarget::Local,
            "sd03-rescan-hold",
            DEFAULT_CENTRAL_MUTATION_TIMEOUT,
        )
        .await
        .unwrap();
        let _ = guard_ready_tx.send(());
        let _ = release_guard_rx.await;
    });
    guard_ready_rx.recv().unwrap();

    let confirm = bounds(cx, "central-confirm").center();
    click(cx, confirm.x, confirm.y);
    settle(cx, |cx| h.central.read(cx).mutating());
    assert!(cx.update(|w, cx| modal_locked("central-manage", w, cx)));

    // Same-target observation loss must leave the active write and its focus trap intact.
    let delete_pool = pool.clone();
    cx.foreground_executor()
        .block_test(runtime::spawn(async move {
            db::delete_agent_skill_observation(&delete_pool, "rescan-user-row")
                .await
                .unwrap();
        }))
        .unwrap();
    h.platforms.update(cx, |m, cx| m.rescan(cx));
    for _ in 0..200 {
        redraw(cx);
        if modal_ids(cx) == ["central-manage"] {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(
        modal_ids(cx),
        ["central-manage"],
        "same-target Platform rescan observation loss must close only skill-detail and keep locked central-manage intact"
    );
    assert!(
        cx.update(|w, cx| modal_locked("central-manage", w, cx)),
        "locked central-manage write ownership must remain locked after same-target Platform rescan"
    );
    shown(cx, "platform-search");
    press(cx, "tab");
    assert!(cx.update(|window, _| window
        .context_stack()
        .iter()
        .any(|context| context.contains("UiModal"))));
    press(cx, "escape");
    assert_eq!(modal_ids(cx), ["central-manage"]);

    // Release the mutation guard -> locked central-manage completes cleanly and closes itself.
    let _ = release_guard_tx.send(());
    settle(cx, |cx| !h.central.read(cx).mutating());
    redraw(cx);
    assert!(modal_ids(cx).is_empty());

    // The opener disappeared. The next Tab must still reach a live shell control.
    assert_shell_keyboard_reachable(&h, cx);
}

#[gpui::test]
fn skill_detail_modal_merged_header_fits_without_overlap_across_viewports_scales_and_locales(
    cx: &mut TestAppContext,
) {
    use skillport_desktop::{
        i18n::{set_language, Language},
        theme::typography::{FontPreference, FontScale},
    };

    let _lang = lock_language_exclusive(Language::En);
    let long_name =
        "Ultra Long Enterprise Multi-Platform Skill Name For Responsive Merged Header Check";
    let long_desc = "Detailed single-line truncated description verifying that title, subtitle, quick install button, and close icon never overlap or clip.";
    let (h, cx) = mount_detail_fixture(cx, "responsive-header", long_name, long_desc, "# Doc");

    cx.update(|window, cx| open_drawer(SkillKey::central("responsive-header"), window, cx));
    shown(cx, "skill-markdown");
    shown(cx, "detail-modal-install");

    for lang in [Language::En, Language::Zh] {
        set_language(lang);
        for percent in [100_u16, 150_u16] {
            cx.update(|_, cx| {
                theme::set_font_preference(
                    FontPreference {
                        scale: FontScale::from_percent(percent).unwrap(),
                        ..Default::default()
                    },
                    cx,
                );
            });
            for (vw, vh) in [(760., 480.), (1024., 640.)] {
                cx.simulate_resize(size(px(vw), px(vh)));
                redraw(cx);
                redraw(cx);
                let label = format!("{lang:?} {percent}% {vw}x{vh}");
                let surface = bounds(cx, "modal-surface");
                let header = bounds(cx, "detail-modal-header");
                let title = bounds(cx, "detail-modal-title");
                let subtitle = bounds(cx, "detail-modal-subtitle");
                let actions = bounds(cx, "detail-modal-actions");
                let install = bounds(cx, "detail-modal-install");
                let close = bounds(cx, "dialog-close");

                assert!(
                    header.left() >= surface.left() - px(1.)
                        && header.right() <= surface.right() + px(1.),
                    "{label}: header exceeds modal-surface: header={header:?}, surface={surface:?}"
                );
                assert!(
                    title.right() <= actions.left() + px(0.5),
                    "{label}: title overlaps actions: title={title:?}, actions={actions:?}"
                );
                assert!(
                    subtitle.right() <= actions.left() + px(0.5),
                    "{label}: subtitle overlaps actions: subtitle={subtitle:?}, actions={actions:?}"
                );
                assert!(
                    install.right() <= close.left() + px(0.5),
                    "{label}: install button overlaps close button: install={install:?}, close={close:?}"
                );
                assert!(
                    install.left() >= header.left() - px(0.5)
                        && close.right() <= header.right() + px(0.5)
                        && close.right() <= surface.right() + px(0.5),
                    "{label}: buttons clipped outside header/modal: install={install:?}, close={close:?}, header={header:?}, surface={surface:?}"
                );
                assert!(
                    install.top() >= header.top() - px(0.5)
                        && install.bottom() <= header.bottom() + px(0.5)
                        && close.top() >= header.top() - px(0.5)
                        && close.bottom() <= header.bottom() + px(0.5),
                    "{label}: buttons vertically clipped outside header: install={install:?}, close={close:?}, header={header:?}"
                );
                assert!(
                    title.top() >= header.top() - px(0.5)
                        && subtitle.bottom() <= header.bottom() + px(0.5),
                    "{label}: heading text vertically clipped outside header: title={title:?}, subtitle={subtitle:?}, header={header:?}"
                );
                assert!(
                    title.size.width >= px(40.) && subtitle.size.width >= px(40.),
                    "{label}: heading text squeezed too narrow: title={title:?}, subtitle={subtitle:?}"
                );
                assert!(
                    install.size.width >= px(80.) && close.size.width >= px(28.),
                    "{label}: action buttons collapsed: install={install:?}, close={close:?}"
                );
            }
        }
    }

    // Verify Chinese localized disabled tooltip text as well.
    set_language(Language::Zh);
    h.central.update(cx, |m, cx| m.set_projecting(true, cx));
    redraw(cx);
    hover_tooltip(
        cx,
        "detail-modal-install",
        "flat-tooltip:中央技能列表正在刷新，请稍候。",
    );
    h.central.update(cx, |m, cx| m.set_projecting(false, cx));
    cx.update(|_, cx| theme::set_font_preference(FontPreference::default(), cx));
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

#[gpui::test]
fn skill_detail_frontmatter_collapses_dedups_renders_badges_and_handles_malformed_yaml(
    cx: &mut TestAppContext,
) {
    let _lang = read_english_language();
    cx.executor().allow_parking();
    let root = app_data_root();
    let core = CoreState::pending();
    let base_dir = root.join("fm-fixtures");
    let rich_file = base_dir.join("rich/SKILL.md");
    let dup_file = base_dir.join("dup/SKILL.md");
    let bad_file = base_dir.join("bad/SKILL.md");
    std::fs::create_dir_all(rich_file.parent().unwrap()).unwrap();
    std::fs::create_dir_all(dup_file.parent().unwrap()).unwrap();
    std::fs::create_dir_all(bad_file.parent().unwrap()).unwrap();
    std::fs::write(
        &rich_file,
        "---\nname: Rich Skill\ndescription_zh: Rich desc\ntags:\n  - ops\n  - extra\nallowed-tools:\n  - Read\n  - Grep\ncategory: review\n---\n# Rich\n",
    )
    .unwrap();
    std::fs::write(
        &dup_file,
        "---\nname: Dup Skill\ndescription: Dup desc\n---\n# Dup\n",
    )
    .unwrap();
    std::fs::write(
        &bad_file,
        "---\nname: Bad Skill\nbroken: [unclosed\n---\n# Bad\n",
    )
    .unwrap();
    let rich_str = rich_file.to_string_lossy().into_owned();
    let dup_str = dup_file.to_string_lossy().into_owned();
    let bad_str = bad_file.to_string_lossy().into_owned();
    let state = cx
        .foreground_executor()
        .block_test(runtime::spawn(async move {
            let state = test_support::app_state(test_support::mem_pool_single_conn().await);
            for (id, name, desc, path) in [
                ("fm-rich", "Rich Skill", "Rich desc", rich_str),
                ("fm-dup", "Dup Skill", "Dup desc", dup_str),
                ("fm-bad", "Bad Skill", "Bad desc", bad_str),
            ] {
                db::upsert_skill(
                    &state.db,
                    &db::Skill {
                        id: id.into(),
                        uid: format!("uid-{id}"),
                        name: name.into(),
                        file_path: path,
                        description: Some(desc.into()),
                        canonical_path: None,
                        is_central: true,
                        source: Some("manual".into()),
                        content: None,
                        scanned_at: "2026-12-30T00:00:00Z".into(),
                        fs_created_at: None,
                        fs_updated_at: None,
                    },
                )
                .await
                .unwrap();
            }
            let tag = skillport_core::operations::central_metadata::create_skill_tag(
                &state,
                "ops".into(),
                None,
                None,
            )
            .await
            .unwrap();
            skillport_core::operations::central_metadata::assign_skill_tags(
                &state,
                vec!["fm-rich".into()],
                vec![tag.id],
            )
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
    settle(cx, |cx| h.central.read(cx).library().is_some());
    cx.update(|_, cx| {
        DetailServices::install(
            core,
            h.platforms.clone(),
            h.central.clone(),
            h.target.clone(),
            cx,
        )
    });

    let read_a11y = |cx: &mut VisualTestContext| {
        redraw(cx);
        let raw = cx
            .update(|w, _| w.debug_a11y_tree_json())
            .unwrap_or_else(|| {
                cx.simulate_accessibility_activation();
                redraw(cx);
                cx.update(|w, _| w.debug_a11y_tree_json())
                    .expect("accessibility tree active")
            });
        support::ui::accessible_tree(&raw)
    };
    let find_expanded = |tree: &serde_json::Value, needle: &str| {
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|node| node["aria"]["label"].as_str() == Some(needle))
            .and_then(|node| node["aria"]["expanded"].as_bool())
    };
    let has_label_containing = |tree: &serde_json::Value, needle: &str| {
        tree["nodes"].as_object().unwrap().values().any(|node| {
            node["aria"]["label"]
                .as_str()
                .is_some_and(|s| s.contains(needle))
                || node["aria"]["value"]
                    .as_str()
                    .is_some_and(|s| s.contains(needle))
        })
    };

    // 1. Rich skill: collapsed by default, dedups name/description/description_zh & shown tag "ops",
    //    exposes expanded=false + item count, keeps remaining tag "extra" and allowed-tools as Badge pills.
    cx.simulate_resize(size(px(1920.), px(1080.)));
    redraw(cx);
    cx.update(|w, cx| open_drawer(SkillKey::central("fm-rich"), w, cx));
    shown(cx, "skill-frontmatter");
    assert!(cx.debug_bounds("frontmatter-body").is_none());
    let tree_collapsed = read_a11y(cx);
    assert_eq!(
        find_expanded(&tree_collapsed, "Expand frontmatter"),
        Some(false)
    );
    assert!(
        has_label_containing(&tree_collapsed, "3 item(s)"),
        "expected remaining item count label for tags/allowed-tools/category"
    );
    let inspector_rect = bounds(cx, "detail-inspector");
    cx.simulate_event(ScrollEvent {
        position: inspector_rect.center(),
        delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-600.))),
        ..Default::default()
    });
    redraw(cx);
    redraw(cx);
    let toggle = bounds(cx, "frontmatter-toggle").center();
    click(cx, toggle.x, toggle.y);
    shown(cx, "frontmatter-body");
    let tree_expanded = read_a11y(cx);
    assert_eq!(
        find_expanded(&tree_expanded, "Collapse frontmatter"),
        Some(true)
    );
    assert!(cx.debug_bounds("frontmatter-field-name").is_none());
    assert!(cx.debug_bounds("frontmatter-field-description").is_none());
    assert!(cx
        .debug_bounds("frontmatter-field-description_zh")
        .is_none());
    assert!(cx.debug_bounds("frontmatter-badge-ops").is_none());
    assert!(cx.debug_bounds("frontmatter-badge-extra").is_some());
    assert!(cx.debug_bounds("frontmatter-badge-Read").is_some());
    assert!(cx.debug_bounds("frontmatter-badge-Grep").is_some());
    assert!(cx.debug_bounds("frontmatter-field-category").is_some());
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());

    // 2. Duplicate-only skill: Frontmatter card is hidden completely.
    cx.update(|w, cx| open_drawer(SkillKey::central("fm-dup"), w, cx));
    shown(cx, "skill-markdown");
    assert!(cx.debug_bounds("skill-frontmatter").is_none());
    press(cx, "escape");

    // 3. Malformed YAML: card stays visible and expands to raw fallback block.
    cx.update(|w, cx| open_drawer(SkillKey::central("fm-bad"), w, cx));
    shown(cx, "skill-frontmatter");
    assert!(cx.debug_bounds("frontmatter-body").is_none());
    let inspector_rect = bounds(cx, "detail-inspector");
    cx.simulate_event(ScrollEvent {
        position: inspector_rect.center(),
        delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-600.))),
        ..Default::default()
    });
    redraw(cx);
    redraw(cx);
    let toggle = bounds(cx, "frontmatter-toggle").center();
    click(cx, toggle.x, toggle.y);
    shown(cx, "frontmatter-body");
    press(cx, "escape");
}
