//! Installing and removing many skills at once: the unit is one skill in one
//! location, nothing is replaced, and only what failed is tried again.

use gpui::{TestAppContext, VisualTestContext};
use skillport_core::test_support::write_skill_md;
use skillport_desktop::i18n::Language;
use skillport_desktop::theme::typography::FontScale;
use skillport_desktop::ui::skill_card::Presentation::List;

use crate::fixture::{
    bounds, focused, gone, group_of, grouped, in_dialog, is_link, named, ready, shown, tab_to, tap,
    tap_now, until, wait, Fixture,
};
use crate::support::ui::{click, modal_ids, press, redraw, toast_messages};

const INSTALL: &str = "project-install";
const REMOVAL: &str = "project-batch-removal";

fn select(cx: &mut VisualTestContext, cards: &[&str]) {
    for card in cards {
        tap(cx, format!("skill-card-select-{card}"));
        wait(cx, "project-bulk-dock");
    }
}

/// Which of `cards` are selected and drawn.
fn selected(cx: &mut VisualTestContext, cards: &[&str]) -> Vec<String> {
    let cards = cards.iter().map(ToString::to_string);
    cards
        .filter(|card| shown(cx, format!("skill-card-bar-{card}")))
        .collect()
}

/// Open the install dialog of the dock, with only these platforms checked.
fn install_into(cx: &mut VisualTestContext, off: &[&str]) {
    tap(cx, "project-bulk-install");
    assert_eq!(modal_ids(cx), [INSTALL]);
    for platform in off {
        tap(cx, format!("project-target-{platform}"));
    }
}

fn read(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[gpui::test]
fn installing_many_skips_what_is_there(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta", "gamma", "delta"]);
    fx.install(cx, "alpha", "claude-code", "copy");
    std::fs::write(fx.path(".claude/skills/alpha/mine.md"), "changed").unwrap();
    write_skill_md(&fx.path(".kiro/skills/beta"), "beta", Some("own"));
    std::fs::create_dir_all(fx.path(".grok/skills")).unwrap();
    std::fs::write(fx.path(".grok/skills/gamma"), "a file").unwrap();
    fx.rescan(cx);
    let own = fx.own_key(cx, "beta");
    let document = read(&fx.path(".kiro/skills/beta/SKILL.md"));
    let (_, cx) = fx.open(cx, List);
    wait(cx, "skill-card-delta");
    select(cx, &["alpha", &own, "beta", "gamma"]);
    until(cx, "three are in Central", |cx| {
        named(cx, "Install to platforms (3)").len() == 1
    });

    // Closing the dialog changes nothing.
    install_into(cx, &[]);
    assert!(
        !shown(cx, "project-install-search"),
        "the skills are chosen"
    );
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    assert_eq!(fx.gate.writes(), 0);
    let chosen = ["alpha", &own, "beta", "gamma"];
    assert_eq!(selected(cx, &chosen), chosen);

    install_into(cx, &["universal-agents"]);
    // One skill has something in each of the three.
    assert_eq!(named(cx, "1 of 3 will be skipped").len(), 3);
    tap(cx, "project-install-confirm");
    until(cx, "done", |cx| modal_ids(cx).is_empty());
    fx.arrive(cx);
    assert_eq!(toast_messages(cx), ["Installed 6, skipped 3"]);
    assert_eq!(fx.gate.writes(), 9, "each skill in each location once");
    for new in [
        ".kiro/skills/alpha",
        ".grok/skills/alpha",
        ".claude/skills/beta",
        ".grok/skills/beta",
        ".claude/skills/gamma",
        ".kiro/skills/gamma",
    ] {
        assert!(is_link(&fx.path(new)), "links by default: {new}");
    }
    assert!(!is_link(&fx.path(".claude/skills/alpha")));
    assert_eq!(read(&fx.path(".claude/skills/alpha/mine.md")), "changed");
    assert_eq!(read(&fx.path(".kiro/skills/beta/SKILL.md")), document);
    assert_eq!(read(&fx.path(".grok/skills/gamma")), "a file");
    assert_eq!(fx.recorded(cx).len(), 8);
    assert!(!fx.recorded(cx).iter().any(|path| path.contains("delta")));

    // Nothing stays selected, and the keyboard still works.
    gone(cx, "project-bulk-dock");
    press(cx, "tab");
    assert!(focused(cx).is_some());
}

#[gpui::test]
fn a_single_skill_of_the_dock_replaces_nothing_either(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "kiro", "symlink");
    let (_, cx) = fx.open(cx, List);
    select(cx, &["alpha"]);
    install_into(cx, &["universal-agents"]);
    tap(cx, "project-copy");
    tap(cx, "project-install-confirm");
    until(cx, "done", |cx| modal_ids(cx).is_empty());
    fx.arrive(cx);
    assert_eq!(toast_messages(cx), ["Installed 2, skipped 1"]);
    assert!(is_link(&fx.path(".kiro/skills/alpha")), "still the link");
    for copy in [".claude/skills/alpha", ".grok/skills/alpha"] {
        assert!(fx.path(copy).join("SKILL.md").is_file() && !is_link(&fx.path(copy)));
    }

    // “Install from Central” keeps replacing after it said so.
    tap(cx, "project-install");
    wait(cx, "project-install-search");
    tap(cx, "project-pick-alpha");
    for other in ["claude-code", "grok", "universal-agents"] {
        tap(cx, format!("project-target-{other}"));
    }
    until(cx, "it says so", |cx| {
        !named(cx, "Replaces existing symlink").is_empty()
    });
    tap(cx, "project-copy");
    tap(cx, "project-install-confirm");
    until(cx, "done", |cx| modal_ids(cx).is_empty());
    assert!(!is_link(&fx.path(".kiro/skills/alpha")), "a copy now");
}

#[gpui::test]
fn removing_many_asks_with_all_counts_and_ignores_the_filter(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    fx.install(cx, "alpha", "kiro", "copy");
    // One location, however many platforms use it.
    fx.enable(cx, "cursor", true);
    fx.install(cx, "alpha", "cursor", "symlink");
    fx.install(cx, "beta", "claude-code", "symlink");
    write_skill_md(&fx.path(".claude/skills/house"), "house", Some("own"));
    fx.rescan(cx);
    let house = fx.own_key(cx, "house");
    let before = fx.recorded(cx);
    assert_eq!(before.len(), 5);
    let (_, cx) = fx.open(cx, List);
    tap(cx, "project-facets-toggle");
    tap(cx, "project-cli-claude-code");
    wait(cx, "skill-card-alpha");
    select(cx, &["alpha", &house]);

    tap(cx, "project-bulk-remove");
    assert_eq!(modal_ids(cx), [REMOVAL]);
    assert_eq!(named(cx, "Remove 2 skills from this project?").len(), 1);
    let said = in_dialog(cx, "Label");
    assert!(
        said[0].starts_with("4 install locations are removed"),
        "{said:?}"
    );
    assert!(said[1].starts_with("2 of them hold real files"), "{said:?}");
    tap(cx, "project-cancel");
    assert!(modal_ids(cx).is_empty());
    assert_eq!(fx.gate.writes(), 0);
    assert_eq!(fx.recorded(cx), before);
    assert_eq!(selected(cx, &["alpha", &house]), ["alpha", &house]);

    tap(cx, "project-bulk-remove");
    tap(cx, "project-confirm");
    until(cx, "done", |cx| modal_ids(cx).is_empty());
    fx.arrive(cx);
    assert_eq!(toast_messages(cx), ["Removed 4, skipped 0"]);
    assert_eq!(fx.recorded(cx), [".claude/skills/beta"]);
    assert!(!fx.path(".kiro/skills/alpha").exists());
    assert!(!fx.path(".claude/skills/house").exists());
    assert!(!is_link(&fx.path(".agents/skills/alpha")));
    assert!(fx.central("alpha").join("SKILL.md").is_file());
    gone(cx, "project-bulk-dock");

    // Only links: no files are lost, and it still asks.
    select(cx, &["beta"]);
    tap(cx, "project-bulk-remove");
    assert_eq!(modal_ids(cx), [REMOVAL]);
    assert_eq!(named(cx, "They are all links").len(), 1);
    assert!(named(cx, "real files").is_empty());
    assert_eq!(fx.gate.writes(), 4);
}

#[gpui::test]
fn a_retry_runs_exactly_what_failed(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta", "gamma"]);
    let (_, cx) = fx.open(cx, List);
    wait(cx, "skill-card-gamma");
    select(cx, &["alpha", "beta", "gamma"]);
    let broken = [("alpha", ".kiro/skills"), ("beta", ".claude/skills")];
    fx.gate.break_only(&broken);
    install_into(cx, &["universal-agents", "grok"]);
    fx.gate.hold();
    tap(cx, "project-install-confirm");
    until(cx, "the batch runs", |_| fx.gate.writes() == 1);
    // Nothing closes it while it writes.
    press(cx, "escape");
    let outside = bounds(cx, "project-results");
    click(cx, outside.left() + gpui::px(4.), outside.center().y);
    assert_eq!(modal_ids(cx), [INSTALL]);
    fx.gate.release();
    wait(cx, "project-retry");
    ready(cx);
    assert_eq!(fx.gate.log().len(), 6);
    assert_eq!(modal_ids(cx), [INSTALL], "it says what failed");
    assert_eq!(named(cx, "4 succeeded, 0 skipped, 2 failed").len(), 1);
    let separator = std::path::MAIN_SEPARATOR;
    for (skill, directory) in [("alpha", ".kiro"), ("beta", ".claude")] {
        let path = format!("{directory}{separator}skills{separator}{skill}");
        let lines = named(cx, &path);
        assert_eq!(lines.len(), 1, "{path}");
        assert!(lines[0].contains("The disk is full."), "{lines:?}");
    }
    assert!(!is_link(&fx.path(".kiro/skills/alpha")));
    assert!(is_link(&fx.path(".claude/skills/alpha")));

    // Only one of them works now.
    fx.gate.break_only(&broken[1..]);
    tap(cx, "project-retry");
    until(cx, "one is left", |cx| {
        named(cx, "1 succeeded, 0 skipped, 1 failed").len() == 1
    });
    ready(cx);
    let tried = ["install alpha .kiro/skills", "install beta .claude/skills"];
    assert_eq!(fx.gate.log(), tried);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    assert_eq!(selected(cx, &["alpha", "beta", "gamma"]), ["beta"]);

    // The same skills again would only find the one that is missing.
    fx.gate.break_only(&[]);
    install_into(cx, &["universal-agents", "grok"]);
    tap(cx, "project-install-confirm");
    until(cx, "done", |cx| modal_ids(cx).is_empty());
    fx.arrive(cx);
    let last = toast_messages(cx).last().cloned().unwrap();
    assert_eq!(last, "Installed 1, skipped 1");
    assert_eq!(fx.recorded(cx).len(), 6);
    gone(cx, "project-bulk-dock");
}

#[gpui::test]
fn a_failed_removal_out_of_sight_comes_back(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta"]);
    fx.install(cx, "alpha", "kiro", "symlink");
    fx.install(cx, "alpha", "claude-code", "copy");
    fx.install(cx, "beta", "kiro", "symlink");
    // A file where the record has a directory: the removal really fails.
    let copy = fx.path(".claude/skills/alpha");
    std::fs::remove_dir_all(&copy).unwrap();
    std::fs::write(&copy, "in the way").unwrap();
    let (_, cx) = fx.open(cx, List);
    tap(cx, "project-facets-toggle");
    tap(cx, "project-cli-kiro");
    wait(cx, "skill-card-alpha");
    select(cx, &["alpha", "beta"]);
    tap(cx, "project-bulk-remove");
    tap(cx, "project-confirm");
    wait(cx, "project-retry");
    ready(cx);
    assert_eq!(fx.recorded(cx), [".claude/skills/alpha"]);
    assert_eq!(read(&copy), "in the way");
    assert_eq!(named(cx, "2 succeeded, 0 skipped, 1 failed").len(), 1);
    // The filter showed Kiro, where alpha is no more.
    assert_eq!(group_of(cx, "alpha"), Some("installed"));
    assert_eq!(selected(cx, &["alpha", "beta"]), ["alpha"]);
    let reason = named(cx, &format!("alpha{}", " · "));
    assert!(
        reason.iter().any(|line| line.contains("alpha")),
        "{reason:?}"
    );

    std::fs::remove_file(&copy).unwrap();
    std::fs::create_dir(&copy).unwrap();
    tap(cx, "project-retry");
    until(cx, "done", |cx| modal_ids(cx).is_empty());
    fx.arrive(cx);
    assert!(fx.recorded(cx).is_empty() && !copy.exists());
    grouped(cx, "alpha", "available");
    gone(cx, "project-bulk-dock");
}

#[gpui::test]
fn a_failed_install_unfolds_the_group_it_went_to(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta", "gamma"]);
    fx.install(cx, "alpha", "grok", "symlink");
    let (_, cx) = fx.open(cx, List);
    tap(cx, "project-facets-toggle");
    tap(cx, "project-cli-grok");
    wait(cx, "skill-card-beta");
    tap(cx, "skill-group-installed");
    gone(cx, "skill-card-alpha");
    select(cx, &["beta", "gamma"]);
    fx.gate.break_only(&[("beta", ".kiro/skills")]);
    install_into(cx, &["universal-agents", "grok"]);
    tap(cx, "project-install-confirm");
    wait(cx, "project-retry");
    ready(cx);
    // Installed for Claude Code: another group, folded, and not in the filter.
    grouped(cx, "beta", "installed");
    assert_eq!(selected(cx, &["alpha", "beta", "gamma"]), ["beta"]);
    tap(cx, "project-batch-close");
    assert!(modal_ids(cx).is_empty());
    assert_eq!(selected(cx, &["alpha", "beta", "gamma"]), ["beta"]);
    until(cx, "ready for another try", |cx| {
        named(cx, "Install to platforms (1)").len() == 1
    });
}

#[gpui::test]
fn another_target_ends_the_batch(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta"]);
    let (h, cx) = fx.open(cx, List);
    wait(cx, "skill-card-beta");
    select(cx, &["alpha", "beta"]);
    install_into(cx, &["universal-agents"]);
    fx.gate.hold();
    tap(cx, "project-install-confirm");
    until(cx, "the first write runs", |_| fx.gate.writes() == 1);
    h.projects
        .update(cx, |model, cx| model.set_local(false, cx));
    until(cx, "the dialog goes", |cx| modal_ids(cx).is_empty());
    fx.gate.release();
    until(cx, "the write has answered", |_| fx.gate.answered() == 1);
    fx.arrive(cx);
    assert_eq!(fx.gate.writes(), 1, "the other five never start");
    assert!(toast_messages(cx).is_empty());
    assert!(!shown(cx, "project-bulk-dock"));

    h.projects.update(cx, |model, cx| model.set_local(true, cx));
    wait(cx, "skill-card-alpha");
    ready(cx);
    assert_eq!(fx.recorded(cx).len(), 1, "what was under way");
    assert!(!shown(cx, "project-bulk-dock"), "nothing is selected");
    redraw(cx);
}

#[gpui::test]
fn the_batch_works_from_the_keyboard(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "kiro", "symlink");
    let (_, cx) = fx.open(cx, List);
    select(cx, &["alpha"]);
    ready(cx);
    tab_to(cx, "Remove from project (1)");
    press(cx, "enter");
    assert_eq!(modal_ids(cx), [REMOVAL]);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    let back = focused(cx).unwrap_or_default();
    assert_eq!(back, "Remove from project (1)", "the focus returns");
    press(cx, "enter");
    tab_to(cx, "Remove");
    press(cx, "enter");
    until(cx, "done", |cx| modal_ids(cx).is_empty());
    fx.arrive(cx);
    assert!(fx.recorded(cx).is_empty());
    tap_now(cx, "skill-card-alpha");
}

#[gpui::test]
fn a_running_removal_cannot_be_cancelled_and_what_is_gone_is_skipped(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    fx.install(cx, "alpha", "kiro", "copy");
    let (_, cx) = fx.open(cx, List);
    select(cx, &["alpha"]);
    tap(cx, "project-bulk-remove");
    std::fs::remove_dir_all(fx.path(".kiro/skills/alpha")).unwrap();
    fx.rescan(cx);
    fx.gate.hold();
    tap(cx, "project-confirm");
    until(cx, "the batch runs", |_| fx.gate.writes() == 1);
    tap_now(cx, "project-cancel");
    press(cx, "escape");
    assert_eq!(modal_ids(cx), [REMOVAL]);
    fx.gate.release();
    // The core does not know the location any more; then neither does the page.
    wait(cx, "project-retry");
    ready(cx);
    assert_eq!(named(cx, "1 succeeded, 0 skipped, 1 failed").len(), 1);
    assert_eq!(fx.gate.writes(), 2);
    tap(cx, "project-retry");
    until(cx, "done", |cx| modal_ids(cx).is_empty());
    assert_eq!(toast_messages(cx), ["Removed 0, skipped 1"]);
    assert_eq!(fx.gate.writes(), 2);
    assert!(fx.recorded(cx).is_empty());
}

#[gpui::test]
fn the_dialogs_fit_a_small_window_with_large_text(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta"]);
    fx.install(cx, "alpha", "claude-code", "copy");
    fx.install(cx, "alpha", "kiro", "copy");
    fx.install(cx, "beta", "claude-code", "symlink");
    let (h, cx) = fx.open(cx, List);
    select(cx, &["alpha", "beta"]);
    fx.gate.break_only(&[
        ("alpha", ".claude"),
        ("alpha", ".kiro"),
        ("beta", ".claude"),
    ]);
    let reach = |cx: &mut VisualTestContext, tag: &'static str| {
        let window = cx.update(|window, _| window.viewport_size());
        for _ in 0..20 {
            redraw(cx);
            let at = bounds(cx, tag);
            assert!(at.left() >= gpui::px(0.) && at.right() <= window.width);
            if at.top() >= gpui::px(0.) && at.bottom() <= window.height {
                return;
            }
            let position = bounds(cx, "modal-surface").center();
            cx.simulate_event(gpui::ScrollEvent {
                position,
                delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(-40.))),
                ..Default::default()
            });
        }
        panic!("{tag} cannot be reached");
    };
    for language in [Language::En, Language::Zh] {
        h.settings.update(cx, |settings, cx| {
            settings.set_language(language, cx);
            settings.set_font_scale(FontScale::MAX, cx);
        });
        cx.simulate_resize(gpui::size(gpui::px(760.), gpui::px(480.)));
        redraw(cx);
        tap_now(cx, "project-bulk-install");
        for tag in ["project-link", "project-copy", "project-install-confirm"] {
            reach(cx, tag);
        }
        press(cx, "escape");
        tap_now(cx, "project-bulk-remove");
        for tag in ["project-cancel", "project-confirm"] {
            reach(cx, tag);
        }
        tap_now(cx, "project-confirm");
        wait(cx, "project-retry");
        fx.arrive(cx);
        for tag in ["project-batch-close", "project-retry"] {
            reach(cx, tag);
        }
        tap_now(cx, "project-batch-close");
        assert!(modal_ids(cx).is_empty(), "{language:?}");
    }
    assert_eq!(fx.recorded(cx).len(), 3);
}
