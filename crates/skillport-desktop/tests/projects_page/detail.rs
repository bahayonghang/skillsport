//! What opens from a card: the full detail of a Central skill, and a
//! read-only look at a skill of the project itself.

use gpui::{point, px, Modifiers, Pixels, Point, TestAppContext, VisualTestContext};
use skillport_core::test_support::{symlink_dir, write_skill_md};
use skillport_desktop::platform::material::Backdrop;
use skillport_desktop::shell::route::Route;
use skillport_desktop::theme::{self, tokens::Mode, Appearance};
use skillport_desktop::ui::skill_card::Presentation::{self, Grid, List};

use crate::fixture::{
    bounds, enter_opens, focused, gone, grouped, in_dialog, named, settle, shown, tab_to, tap,
    tap_enabled, until, wait, Fixture,
};
use crate::support::shell::Harness;
use crate::support::ui::{modal_ids, press, redraw};

/// The card's text below its title, away from every control.
fn body(cx: &mut VisualTestContext, key: &str) -> Point<Pixels> {
    wait(cx, format!("skill-card-{key}"));
    let summary = bounds(cx, format!("skill-card-summary-{key}"));
    point(summary.left() + px(2.), summary.center().y)
}

fn click(cx: &mut VisualTestContext, at: Point<Pixels>, modifiers: Modifiers) {
    redraw(cx);
    cx.simulate_click(at, modifiers);
    redraw(cx);
}

/// `alpha` from Central and `own` of the project, both in `.claude`.
fn both(cx: &mut TestAppContext) -> (Fixture, String) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    write_skill_md(&fx.path(".claude/skills/own"), "own", Some("about own"));
    fx.rescan(cx);
    let own = fx.own_key(cx, ".claude/skills/own");
    (fx, own)
}

fn a_plain_click_opens_one_detail(cx: &mut TestAppContext, view: Presentation) {
    let (fx, own) = both(cx);
    let (h, cx) = fx.open(cx, view);
    let secondary = cx.update(|_, cx| Modifiers::secondary_key(cx));
    for key in ["alpha", own.as_str()] {
        let title = format!("skill-card-name-{key}");
        let at = body(cx, key);
        for modifiers in [Modifiers::shift(), secondary] {
            click(cx, at, modifiers);
            let name = bounds(cx, title.clone()).center();
            click(cx, name, modifiers);
            assert!(modal_ids(cx).is_empty(), "{view:?} {key}: {modifiers:?}");
        }
        for on_title in [false, true] {
            let at = match on_title {
                true => bounds(cx, title.clone()).center(),
                false => at,
            };
            click(cx, at, Modifiers::default());
            assert_eq!(modal_ids(cx), ["skill-detail"], "{view:?} {key}");
            press(cx, "escape");
            assert!(modal_ids(cx).is_empty(), "exactly one: {view:?} {key}");
            press(cx, "enter");
            assert_eq!(modal_ids(cx), ["skill-detail"], "back on the card");
            press(cx, "escape");
        }
    }
    assert_eq!(fx.gate.writes(), 0);
    assert_eq!(
        h.view.read_with(cx, |shell, _| shell.route().clone()),
        Route::Project(fx.id.clone().into())
    );
}

#[gpui::test]
fn a_plain_click_on_a_list_row_opens_one_detail(cx: &mut TestAppContext) {
    a_plain_click_opens_one_detail(cx, List);
}

#[gpui::test]
fn a_plain_click_on_a_grid_card_opens_one_detail(cx: &mut TestAppContext) {
    a_plain_click_opens_one_detail(cx, Grid);
}

#[gpui::test]
fn a_skill_that_is_not_installed_here_opens_its_full_detail(cx: &mut TestAppContext) {
    for view in [List, Grid] {
        let fx = Fixture::new(cx, &["alpha", "beta", "gamma"]);
        fx.install(cx, "alpha", "claude-code", "symlink");
        let (_, cx) = fx.open(cx, view);
        // Neither the first card of its group nor of the page.
        grouped(cx, "gamma", "available");
        let at = body(cx, "gamma");
        click(cx, at, Modifiers::default());
        assert_eq!(modal_ids(cx), ["skill-detail"], "{view:?}");
        for part in [
            "skill-markdown",
            "detail-modal-install",
            "detail-collections",
        ] {
            wait(cx, part);
        }
        assert!(!shown(cx, "project-preview-path"), "{view:?}");
        assert!(in_dialog(cx, "Heading").contains(&"gamma".to_owned()));
        press(cx, "escape");
        assert!(modal_ids(cx).is_empty(), "exactly one: {view:?}");
        enter_opens(cx, "gamma");
        grouped(cx, "gamma", "available");
        assert_eq!(fx.gate.writes(), 0);
    }
}

#[gpui::test]
fn a_central_skill_opens_its_full_detail(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "kiro", "symlink");
    fx.redirect_platforms(cx);
    let (h, cx) = fx.open(cx, Grid);
    tap(cx, "skill-card-name-alpha");
    for part in [
        "skill-markdown",
        "detail-modal-install",
        "detail-collections",
    ] {
        wait(cx, part);
    }
    assert!(!shown(cx, "detail-installed-platform-kiro"));
    tap_enabled(cx, "detail-modal-install", "Install to Platform");
    tap(cx, "install-copy");
    tap_enabled(cx, "central-confirm", "Install 1 skill(s) to");
    // The detail reads back what the installation changed.
    wait(cx, "detail-installed-platform-kiro");
    let copy = fx.outside("platforms/kiro/alpha/SKILL.md");
    assert!(copy.is_file());
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    settle(cx, |cx| {
        let library = h.central.read(cx).library();
        library.is_some_and(|library| {
            let mut rows = library.rows.iter();
            rows.any(|row| !row.skill.linked_agents.is_empty())
        })
    });
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

#[gpui::test]
fn a_skill_of_the_project_is_shown_and_nothing_can_be_changed(cx: &mut TestAppContext) {
    let (fx, own) = both(cx);
    let root = fx.path(".claude/skills/own");
    std::fs::create_dir(root.join("docs")).unwrap();
    std::fs::write(root.join("docs/guide.md"), "# Guide").unwrap();
    std::fs::write(root.join("run.sh"), "echo").unwrap();
    let document = std::fs::read_to_string(root.join("SKILL.md")).unwrap();
    let (h, cx) = fx.open(cx, Grid);
    tap(cx, format!("skill-card-name-{own}"));
    for part in ["skill-markdown", "detail-file"] {
        wait(cx, part);
    }
    assert!(
        !shown(cx, "skill-frontmatter"),
        "frontmatter with only duplicate name/description must be hidden"
    );
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    let separator = std::path::MAIN_SEPARATOR;
    let path = format!(".claude{separator}skills{separator}own");
    let texts = in_dialog(cx, "Label");
    assert!(texts[0].ends_with(&path), "the whole path: {texts:?}");
    let rest = ["part of the project", "Claude Code", "run.sh", "SKILL.md"];
    assert_eq!(texts[1..], rest);
    tap(cx, "detail-directory");
    wait(cx, "detail-nested-file");
    assert!(in_dialog(cx, "Label").contains(&"guide.md".to_owned()));

    // Close and the directory: there is no other command in the dialog.
    assert_eq!(in_dialog(cx, "Button"), ["Close", "Collapse docs"]);
    for part in [
        "detail-modal-install",
        "detail-update",
        "detail-collections",
        "detail-technical",
        "detail-assign-tag",
        "detail-assign-repo",
        "detail-open-folder",
        "remove-installed-platform",
    ] {
        assert!(!shown(cx, part), "{part}");
    }
    let tabs = in_dialog(cx, "Tab");
    assert_eq!(tabs, ["Markdown", "Raw Source"], "no AI explanation");
    let at = bounds(cx, "skill-tabs");
    click(
        cx,
        point(at.left() + px(24.), at.center().y),
        Modifiers::default(),
    );
    press(cx, "right");
    wait(cx, "skill-source");

    // Without room for the column its cards are a tab (3rd tab, no AI explanation)
    // without a double-stacked modal_card_surface wrapper.
    cx.simulate_resize(gpui::size(px(831.), px(640.)));
    gone(cx, "detail-inspector");
    press(cx, "right");
    wait(cx, "detail-inspector");
    assert!(cx.debug_bounds("detail-reader-card").is_none());
    assert!(shown(cx, "project-preview-path") && shown(cx, "project-preview-files"));
    cx.simulate_resize(gpui::size(px(832.), px(640.)));
    redraw(cx);
    assert!(shown(cx, "detail-inspector"));
    press(cx, "escape");
    assert_eq!(fx.gate.writes(), 0);
    assert_eq!(
        std::fs::read_to_string(root.join("SKILL.md")).unwrap(),
        document
    );
    settle(cx, |cx| h.central.read(cx).library().is_some());
    let library = h.central.read_with(cx, |central, _| {
        let library = central.library().unwrap();
        library
            .rows
            .iter()
            .map(|row| row.skill.id.clone())
            .collect::<Vec<_>>()
    });
    assert_eq!(library, ["alpha"], "it did not become a Central skill");
}

#[gpui::test]
fn a_linked_skill_of_the_project_is_read_through_its_link(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &[]);
    let elsewhere = fx.outside("elsewhere/own");
    write_skill_md(&elsewhere, "own", Some("linked files"));
    std::fs::create_dir_all(fx.path(".kiro/skills")).unwrap();
    symlink_dir(&elsewhere, &fx.path(".kiro/skills/own"));
    fx.rescan(cx);
    let (_, cx) = fx.open(cx, List);
    let own = fx.own_key(cx, ".kiro/skills/own");
    tap(cx, format!("skill-card-name-{own}"));
    wait(cx, "skill-markdown");
    wait(cx, "detail-file");
    let rest = ["part of the project, as a link", "Kiro", "SKILL.md"];
    assert_eq!(in_dialog(cx, "Label")[1..], rest);
}

#[gpui::test]
fn a_document_that_cannot_be_read_says_why(cx: &mut TestAppContext) {
    let (fx, own) = both(cx);
    let (_, cx) = fx.open(cx, Grid);
    let file = fx.path(".claude/skills/own/SKILL.md");
    let text = std::fs::read(&file).unwrap();
    std::fs::write(fx.path(".claude/skills/own/notes.txt"), "notes").unwrap();
    std::fs::remove_file(&file).unwrap();
    tap(cx, format!("skill-card-name-{own}"));
    wait(cx, "project-preview-error");
    assert!(!named(cx, "There is no such file or folder").is_empty());
    // The rest is still there.
    assert!(!named(cx, "own").is_empty());
    assert_eq!(named(cx, "notes.txt"), ["notes.txt"]);
    assert!(shown(cx, "project-preview-path"));

    // Another reason after another try, and the text once it can be read.
    std::fs::write(&file, [0xff, 0xfe, 0x00, 0xd8]).unwrap();
    tap(cx, "detail-retry");
    until(cx, "the new reason", |cx| {
        !named(cx, "not UTF-8 text").is_empty()
    });
    std::fs::write(&file, "").unwrap();
    tap(cx, "detail-retry");
    until(cx, "an empty document says so", |cx| {
        !named(cx, "No content available").is_empty()
    });
    press(cx, "escape");
    std::fs::write(&file, text).unwrap();
    press(cx, "enter");
    wait(cx, "skill-markdown");

    // Nothing at the place at all: both the document and the files say so.
    press(cx, "escape");
    trash(&fx.path(".claude/skills/own"));
    press(cx, "enter");
    wait(cx, "project-preview-error");
    assert!(!shown(cx, "detail-file"));
    assert!(shown(cx, "project-preview-files"));
}

/// Take a directory away without waiting for the page.
fn trash(directory: &std::path::Path) {
    std::fs::remove_dir_all(directory).unwrap();
}

#[gpui::test]
fn an_open_look_follows_the_project(cx: &mut TestAppContext) {
    let (fx, own) = both(cx);
    let (h, cx) = fx.open(cx, Grid);
    tap(cx, format!("skill-card-name-{own}"));
    wait(cx, "skill-markdown");
    let read = fx.gate.previews();
    write_skill_md(&fx.path(".claude/skills/own"), "own", Some("a new text"));
    std::fs::write(fx.path(".claude/skills/own/added.txt"), "new").unwrap();
    rescan(&h, &fx, cx);
    until(cx, "the new file is listed", |cx| {
        named(cx, "added.txt") == ["added.txt"]
    });
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    assert!(fx.gate.previews() > read);
    assert!(shown(cx, "skill-markdown"));
}

fn rescan(h: &Harness, fx: &Fixture, cx: &mut VisualTestContext) {
    h.projects.update(cx, |model, cx| model.rescan(&fx.id, cx));
}

#[gpui::test]
fn the_look_ends_with_what_it_shows(cx: &mut TestAppContext) {
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum End {
        Location,
        Project,
        Target,
    }
    for end in [End::Location, End::Project, End::Target] {
        let (fx, own) = both(cx);
        let (h, cx) = fx.open(cx, Grid);
        // The answer is on its way while its reason goes away.
        fx.gate.hold_previews();
        tap(cx, format!("skill-card-name-{own}"));
        wait(cx, "skill-loading");
        assert_eq!(modal_ids(cx), ["skill-detail"]);
        match end {
            End::Location => {
                trash(&fx.path(".claude/skills/own"));
                rescan(&h, &fx, cx);
            }
            End::Project => h
                .projects
                .update(cx, |model, cx| model.remove(&fx.id, false, cx)),
            End::Target => h
                .projects
                .update(cx, |model, cx| model.set_local(false, cx)),
        }
        until(cx, "the dialog leaves", |cx| modal_ids(cx).is_empty());
        fx.gate.answer_previews();
        fx.arrive(cx);
        assert!(modal_ids(cx).is_empty(), "{end:?}: a late answer");
        for part in ["skill-loading", "skill-markdown", "project-preview-path"] {
            assert!(!shown(cx, part), "{end:?}: {part}");
        }
        gone(cx, format!("skill-card-{own}"));
        match end {
            // The next card has the keyboard.
            End::Location => {
                press(cx, "enter");
                assert_eq!(modal_ids(cx), ["skill-detail"]);
                wait(cx, "detail-modal-install");
                press(cx, "escape");
            }
            End::Project => {
                tab_to(cx, "Projects");
                assert!(fx.path(".claude/skills/own/SKILL.md").is_file());
            }
            End::Target => {
                press(cx, "tab");
                assert!(focused(cx).is_some());
            }
        }
    }
}

#[gpui::test]
fn the_page_keeps_the_keyboard_when_its_last_card_goes(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &[]);
    write_skill_md(&fx.path(".claude/skills/own"), "own", None);
    fx.rescan(cx);
    let (h, cx) = fx.open(cx, List);
    let own = fx.own_key(cx, ".claude/skills/own");
    tap(cx, format!("skill-card-name-{own}"));
    wait(cx, "skill-markdown");
    trash(&fx.path(".claude/skills/own"));
    rescan(&h, &fx, cx);
    until(cx, "the dialog leaves", |cx| modal_ids(cx).is_empty());
    wait(cx, "project-empty");
    tab_to(cx, "Install");
    press(cx, "enter");
    assert!(!modal_ids(cx).is_empty(), "the page works by keyboard");
}

#[gpui::test]
fn an_answer_for_a_closed_look_is_dropped(cx: &mut TestAppContext) {
    let (fx, own) = both(cx);
    let (_, cx) = fx.open(cx, Grid);
    fx.gate.hold_previews();
    tap(cx, format!("skill-card-name-{own}"));
    wait(cx, "skill-loading");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    tap(cx, "skill-card-name-alpha");
    wait(cx, "detail-modal-install");
    fx.gate.answer_previews();
    fx.arrive(cx);
    assert!(shown(cx, "detail-modal-install"), "still the other skill");
    assert!(!shown(cx, "project-preview-path"));
}

#[gpui::test]
fn project_detail_retains_the_page_with_either_material(cx: &mut TestAppContext) {
    let (fx, own) = both(cx);
    let (_, cx) = fx.open(cx, Grid);
    for backdrop in [Backdrop::Mica, Backdrop::Opaque] {
        for mode in [Mode::Light, Mode::Dark] {
            let appearance = Appearance { backdrop, mode };
            cx.update(|_, cx| theme::set_appearance(appearance, cx));
            for key in ["alpha", own.as_str()] {
                tap(cx, format!("skill-card-name-{key}"));
                wait(cx, "skill-markdown");
                for part in ["project-search", "sidebar-primary"] {
                    assert!(shown(cx, part), "{appearance:?} {key}: {part}");
                }
                let (fills, tokens) = (fills(cx), appearance.tokens());
                let has = |tint| fills.contains(&gpui::Hsla::from(tint));
                assert!(has(tokens.scrim()), "{appearance:?}");
                assert!(has(tokens.dialog_surface()), "{appearance:?}");
                press(cx, "escape");
                assert!(shown(cx, "project-search") && shown(cx, "sidebar-primary"));
            }
        }
    }
}

fn fills(cx: &mut VisualTestContext) -> Vec<gpui::Hsla> {
    redraw(cx);
    cx.update(|window, _| {
        let quads = window.painted_quads();
        let solid = quads.iter().filter_map(|quad| quad.background.as_solid());
        solid.collect()
    })
}

#[gpui::test]
fn project_preview_keeps_order_sizes_to_1320x860_and_collapses_frontmatter_with_tags_badges(
    cx: &mut TestAppContext,
) {
    let fx = Fixture::new(cx, &[]);
    let dir = fx.path(".claude/skills/meta");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("SKILL.md"),
        "---\nname: meta\ndescription: about meta\ntags:\n  - ops\n  - audit\nallowed-tools:\n  - Read\n  - Grep\ncategory: review\n---\n# Meta\n",
    )
    .unwrap();
    fx.rescan(cx);
    let own = fx.own_key(cx, ".claude/skills/meta");
    let (_, cx) = fx.open(cx, Grid);
    cx.simulate_resize(gpui::size(px(1920.), px(1080.)));
    redraw(cx);
    tap(cx, format!("skill-card-name-{own}"));
    for part in [
        "skill-markdown",
        "skill-frontmatter",
        "project-preview-files",
    ] {
        wait(cx, part);
    }

    let modal = bounds(cx, "modal-surface");
    assert!(
        (modal.size.width - px(1320.)).abs() <= px(1.)
            && (modal.size.height - px(860.)).abs() <= px(1.),
        "project preview modal must clamp to 1320x860 at 1920x1080: {modal:?}"
    );
    let place_y = bounds(cx, "project-preview-path").origin.y;
    let plat_y = bounds(cx, "project-preview-platforms").origin.y;
    let files_y = bounds(cx, "project-preview-files").origin.y;
    let fm_y = bounds(cx, "skill-frontmatter").origin.y;
    assert!(
        place_y < plat_y && plat_y < files_y && files_y < fm_y,
        "unexpected project preview order: place={place_y:?}, plat={plat_y:?}, files={files_y:?}, fm={fm_y:?}"
    );

    // Collapsed by default, exposes expanded=false -> true, keeps tags and renders arrays as badges.
    let read_expanded = |cx: &mut VisualTestContext, label: &str| {
        redraw(cx);
        let raw = cx
            .update(|w, _| w.debug_a11y_tree_json())
            .unwrap_or_else(|| {
                cx.simulate_accessibility_activation();
                redraw(cx);
                cx.update(|w, _| w.debug_a11y_tree_json())
                    .expect("accessibility tree active")
            });
        let tree = crate::support::ui::accessible_tree(&raw);
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|node| node["aria"]["label"].as_str() == Some(label))
            .and_then(|node| node["aria"]["expanded"].as_bool())
    };
    assert!(!shown(cx, "frontmatter-body"));
    assert_eq!(read_expanded(cx, "Expand frontmatter"), Some(false));
    tap(cx, "frontmatter-toggle");
    wait(cx, "frontmatter-body");
    assert_eq!(read_expanded(cx, "Collapse frontmatter"), Some(true));
    let fm_texts = in_dialog(cx, "Label");
    assert!(
        fm_texts.iter().any(|t| t == "ops") || cx.debug_bounds("frontmatter-badge-ops").is_some()
    );
    assert!(cx.debug_bounds("frontmatter-badge-Read").is_some());
    assert!(cx.debug_bounds("frontmatter-badge-Grep").is_some());
    assert!(cx.debug_bounds("frontmatter-field-name").is_none());
    assert!(cx.debug_bounds("frontmatter-field-description").is_none());
}
