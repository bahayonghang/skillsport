//! Real core reads against an isolated library, exercised through the desktop shell.
mod support;

use std::sync::OnceLock;

use gpui::{
    point, px, size, Hsla, Modifiers, Pixels, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext,
};
use skillport_core::{db, paths, runtime, test_support};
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
    shown(cx, "detail-directory");
    assert!(cx.debug_bounds("detail-nested-file").is_none());
    let folder = cx.debug_bounds("detail-directory").unwrap().center();
    click(cx, folder.x, folder.y);
    shown(cx, "detail-nested-file");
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
    shell.target.update(cx, |_, cx| {
        cx.emit(skillport_desktop::models::target::TargetSwitched(
            "other".into(),
        ));
    });
    redraw(cx);
    assert!(modal_ids(cx).is_empty());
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
        (1920., 1080., 1120., 760.),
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

    // Dark opaque modal cards must paint decorative `surface_hairline(step_back_ground())` (#434343),
    // not plain `border` (#343434).
    let dark_opaque = Appearance {
        backdrop: Backdrop::Opaque,
        mode: Mode::Dark,
    }
    .tokens();
    let want_hairline = Hsla::from(dark_opaque.surface_hairline(dark_opaque.step_back_ground()));
    let modal_hairline_quads = cx.update(|window, _| {
        window
            .painted_quads()
            .iter()
            .filter(|q| q.border_color == want_hairline)
            .count()
    });
    assert!(
        modal_hairline_quads >= 2,
        "reader card and inspector sections must paint surface_hairline(step_back_ground()), found {modal_hairline_quads}"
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
    // Navigate to 4th tab (Metadata) and verify inspector renders there.
    let tabs = bounds(cx, "skill-tabs");
    click(cx, tabs.left() + px(24.), tabs.center().y);
    press(cx, "right right right");
    shown(cx, "detail-inspector");

    // Live resize across threshold to 832x640 -> clamped 800 >= 800 -> two columns!
    cx.simulate_resize(size(px(832.), px(640.)));
    redraw(cx);
    shown(cx, "skill-markdown");
    shown(cx, "detail-inspector");
    let inspector_832 = bounds(cx, "detail-inspector");
    assert!(
        (inspector_832.size.width - token_size::DETAIL_ASIDE).abs() <= px(2.),
        "832x640 (clamped 800) must show 304 px right inspector: {inspector_832:?}"
    );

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
    let fm_before = bounds(cx, "skill-frontmatter").origin.y;

    // Scroll right inspector down -> frontmatter moves up, header stays fixed.
    cx.simulate_event(ScrollEvent {
        position: inspector_rect.center(),
        delta: ScrollDelta::Pixels(point(Pixels::ZERO, px(-200.))),
        ..Default::default()
    });
    redraw(cx);
    redraw(cx);
    let fm_after_right = bounds(cx, "skill-frontmatter").origin.y;
    assert!(
        fm_after_right < fm_before,
        "right inspector must scroll independently: before={fm_before:?}, after={fm_after_right:?}"
    );
    assert_eq!(bounds(cx, "detail-modal-header"), header_before);

    // Scroll left markdown reader -> frontmatter in right inspector does NOT move.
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
    let fm_after_left = bounds(cx, "skill-frontmatter").origin.y;
    assert_eq!(
        fm_after_left, fm_after_right,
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
    let standalone_hairline_quads = cx.update(|window, _| {
        window
            .painted_quads()
            .iter()
            .filter(|q| q.border_color == want_hairline)
            .count()
    });
    assert_eq!(
        standalone_hairline_quads, 0,
        "standalone Route::Skill must keep plain page borders instead of modal step-back hairline"
    );
}

#[gpui::test]
fn skill_detail_modal_loading_state_shows_single_merged_header_and_close_button(
    cx: &mut TestAppContext,
) {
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
    assert!(cx.debug_bounds("dialog-close").is_some());
    let close = bounds(cx, "dialog-close").center();
    click(cx, close.x, close.y);
    assert!(modal_ids(cx).is_empty());
}
