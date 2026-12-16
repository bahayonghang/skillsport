//! Real core reads against an isolated library, exercised through the desktop shell.
mod support;

use gpui::{TestAppContext, VisualTestContext};
use skillport_core::{db, paths, runtime};
use skillport_desktop::{
    core_state::CoreState,
    models::detail::{DetailServices, SkillKey},
    shell::route::Route,
    views::detail::open_drawer,
};
use support::shell::{mount_shell_with, ShellOptions};
use support::ui::{click, modal_ids, press, redraw};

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
    let dir = tempfile::tempdir().unwrap();
    paths::set_app_data_dir_override(dir.path()).unwrap();
    let core = CoreState::new(paths::app_database_path());
    let path = dir.path().join("viewer").join("SKILL.md");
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
