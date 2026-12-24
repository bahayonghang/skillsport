//! The platform switches of a Grid card, against real directories.

use gpui::TestAppContext;
use skillport_core::test_support::{symlink_dir, write_skill_md};
use skillport_desktop::shell::route::Route;
use skillport_desktop::ui::skill_card::Presentation::Grid;

use crate::fixture::{
    bounds, enter_opens, gone, grouped, is_link, named, nodes, ready, settle, shown, tab_to, tap,
    tap_now, until, wait, Fixture,
};
use crate::support::ui::{modal_ids, press, redraw, toast_messages};

#[gpui::test]
fn a_switch_links_a_skill_and_removes_the_link_again(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    let (h, cx) = fx.open(cx, Grid);
    wait(cx, "skill-card-platform-alpha-claude-code");
    assert_eq!(named(cx, "1 skill · 1 location").len(), 1);

    tap(cx, "skill-card-platform-alpha-kiro");
    until(cx, "kiro is recorded", |cx| {
        fx.recorded(cx) == [".claude/skills/alpha", ".kiro/skills/alpha"]
    });
    ready(cx);
    assert!(is_link(&fx.path(".kiro/skills/alpha")));
    assert!(fx.path(".kiro/skills/alpha/SKILL.md").is_file());
    until(cx, "the header counts both", |cx| {
        !named(cx, "1 skill · 2 locations").is_empty()
    });
    assert!(modal_ids(cx).is_empty(), "no detail and no question");
    assert_eq!(
        h.view.read_with(cx, |shell, _| shell.route().clone()),
        Route::Project(fx.id.clone().into())
    );
    assert_eq!(fx.gate.writes(), 1, "one click, one write");

    tap(cx, "skill-card-platform-alpha-claude-code");
    until(cx, "claude is gone", |cx| {
        fx.recorded(cx) == [".kiro/skills/alpha"]
    });
    ready(cx);
    assert!(!is_link(&fx.path(".claude/skills/alpha")));
    assert!(is_link(&fx.path(".kiro/skills/alpha")), "the other stays");
    assert!(fx.central("alpha").join("SKILL.md").is_file());
    assert!(modal_ids(cx).is_empty(), "a link is removed without asking");

    let linked = |cx: &gpui::App| {
        let library = h.central.read(cx).library();
        library.is_some_and(|library| {
            let row = library.rows.iter().find(|row| row.skill.id == "alpha");
            row.is_some_and(|row| !row.skill.linked_projects.is_empty())
        })
    };
    settle(cx, linked);
    wait(cx, "skill-card-platform-alpha-kiro");
    tap(cx, "skill-card-platform-alpha-kiro");
    grouped(cx, "alpha", "available");
    settle(cx, |cx| !linked(cx));
}

#[gpui::test]
fn the_keyboard_stays_where_the_change_was_made(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta", "gamma"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    fx.install(cx, "beta", "claude-code", "symlink");
    let (_, cx) = fx.open(cx, Grid);
    let settled = |cx: &mut gpui::VisualTestContext| {
        until(cx, "read back", |cx| {
            named(cx, "working").is_empty() && named(cx, "wait for").is_empty()
        });
    };
    // The card can only change groups once Central is there.
    grouped(cx, "gamma", "available");
    tap(cx, "skill-card-platform-alpha-kiro");
    until(cx, "kiro has it", |cx| fx.recorded(cx).len() == 3);
    settled(cx);
    press(cx, "space");
    until(cx, "the same switch removes it", |cx| {
        fx.recorded(cx).len() == 2
    });
    settled(cx);
    // Its last location takes the card out of the installed ones, and the
    // keyboard goes along. Folded away, the next card has it.
    tap(cx, "skill-card-platform-alpha-claude-code");
    grouped(cx, "alpha", "available");
    settled(cx);
    enter_opens(cx, "alpha");
    tap(cx, "skill-card-platform-alpha-claude-code");
    grouped(cx, "alpha", "installed");
    settled(cx);
    tap(cx, "skill-group-available");
    tap(cx, "skill-card-platform-alpha-claude-code");
    gone(cx, "skill-card-alpha");
    settled(cx);
    press(cx, "enter");
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    wait(cx, "skill-markdown");
    let found = nodes(cx);
    let title = |node: &&serde_json::Value| node["role"] == "Heading" && node["label"] == "beta";
    assert_eq!(found.iter().filter(title).count(), 1);
    press(cx, "escape");
    tab_to(cx, "Install beta to platforms");
    press(cx, "enter");
    assert_eq!(modal_ids(cx), ["project-locations"]);
    assert_eq!(named(cx, "Install locations of “beta”").len(), 1);
}

#[gpui::test]
fn a_shared_directory_has_one_switch_that_names_every_member(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    let (_, cx) = fx.open(cx, Grid);
    wait(cx, "skill-card-platform-alpha-universal-agents");
    for member in ["codex", "opencode", "antigravity"] {
        assert!(!shown(cx, format!("skill-card-platform-alpha-{member}")));
    }
    let names = named(cx, "Codex CLI");
    let switch: Vec<_> = names
        .iter()
        .filter(|n| n.contains("not installed"))
        .collect();
    assert_eq!(switch.len(), 1, "{names:?}");
    for member in ["Cursor", "OpenCode", "Antigravity", "Warp", "Amp"] {
        assert!(switch[0].contains(member), "{member} in {switch:?}");
    }
    tap(cx, "skill-card-platform-alpha-universal-agents");
    until(cx, "the shared directory has it", |cx| {
        fx.recorded(cx) == [".agents/skills/alpha", ".claude/skills/alpha"]
    });
    assert!(is_link(&fx.path(".agents/skills/alpha")));
    assert!(!fx.path(".codex").exists());
}

#[gpui::test]
fn an_occupied_location_has_no_working_switch_and_says_why(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    // A skill of the project, a folder without a skill, a foreign link.
    write_skill_md(&fx.path(".kiro/skills/alpha"), "alpha", Some("own"));
    std::fs::create_dir_all(fx.path(".grok/skills/alpha")).unwrap();
    std::fs::write(fx.path(".grok/skills/alpha/notes.txt"), "keep").unwrap();
    let elsewhere = fx.outside("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::fs::create_dir_all(fx.path(".agents/skills")).unwrap();
    symlink_dir(&elsewhere, &fx.path(".agents/skills/alpha"));
    fx.rescan(cx);
    let before = fx.recorded(cx);
    let (_, cx) = fx.open(cx, Grid);

    wait(cx, "skill-card-platform-alpha-kiro");
    for (platform, reason) in [
        ("Kiro", "the project has its own skill with this name"),
        ("Grok", "a folder with this name is already here"),
        ("Codex CLI", "a link with this name is already here"),
    ] {
        let found = nodes(cx);
        let node = found.iter().find(|node| {
            let label = node["label"].as_str().unwrap_or_default();
            label.contains(platform) && label.contains(reason)
        });
        assert!(node.is_some(), "{platform}: {reason}");
    }
    for id in ["kiro", "grok", "universal-agents"] {
        tap(cx, format!("skill-card-platform-alpha-{id}"));
    }
    redraw(cx);
    assert_eq!(fx.gate.writes(), 0);
    assert!(modal_ids(cx).is_empty());
    assert_eq!(fx.recorded(cx), before);
    assert_eq!(
        std::fs::read_to_string(fx.path(".grok/skills/alpha/notes.txt")).unwrap(),
        "keep"
    );
    assert!(is_link(&fx.path(".agents/skills/alpha")));
}

#[gpui::test]
fn a_click_on_an_outdated_switch_replaces_nothing(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    let (_, cx) = fx.open(cx, Grid);
    wait(cx, "skill-card-platform-alpha-grok");
    // The page has already read this place as free.
    write_skill_md(&fx.path(".grok/skills/alpha"), "alpha", Some("mine"));
    let mine = std::fs::read_to_string(fx.path(".grok/skills/alpha/SKILL.md")).unwrap();
    let elsewhere = fx.outside("elsewhere");
    write_skill_md(&elsewhere, "alpha", Some("other"));

    for (count, platform) in [(1, "grok"), (2, "kiro")] {
        if platform == "kiro" {
            // The page has read this one as free twice by now.
            fx.arrive(cx);
            std::fs::create_dir_all(fx.path(".kiro/skills")).unwrap();
            symlink_dir(&elsewhere, &fx.path(".kiro/skills/alpha"));
        }
        tap(cx, format!("skill-card-platform-alpha-{platform}"));
        until(cx, "the user is told", |cx| {
            let messages = toast_messages(cx);
            let refused = messages
                .iter()
                .filter(|m| m.contains("Nothing was replaced"));
            refused.count() == count
        });
        until(cx, "the switch says why", |cx| {
            named(cx, "with this name is already here").len() == count
        });
    }
    assert_eq!(fx.recorded(cx), [".claude/skills/alpha"]);
    assert_eq!(
        std::fs::read_to_string(fx.path(".grok/skills/alpha/SKILL.md")).unwrap(),
        mine
    );
    assert!(!is_link(&fx.path(".grok/skills/alpha")));
    assert_eq!(
        std::fs::read_link(fx.path(".kiro/skills/alpha")).unwrap(),
        elsewhere
    );
}

#[gpui::test]
fn a_copy_is_only_deleted_after_the_question(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    fx.install(cx, "alpha", "kiro", "copy");
    let both = [".claude/skills/alpha", ".kiro/skills/alpha"];
    let (_, cx) = fx.open(cx, Grid);

    tap(cx, "skill-card-platform-alpha-kiro");
    assert_eq!(modal_ids(cx), ["project-removal"]);
    assert_eq!(named(cx, "Remove “alpha” from Kiro?").len(), 1);
    for part in ["This copy and any changes in it are deleted", "skills"] {
        assert!(!named(cx, part).is_empty(), "{part}");
    }
    tap(cx, "project-cancel");
    assert!(modal_ids(cx).is_empty());
    assert_eq!(fx.gate.writes(), 0);
    assert_eq!(fx.recorded(cx), both);
    assert!(fx.path(".kiro/skills/alpha/SKILL.md").is_file());

    tap(cx, "skill-card-platform-alpha-kiro");
    tap(cx, "project-confirm");
    until(cx, "the copy is gone", |cx| {
        fx.recorded(cx) == [".claude/skills/alpha"]
    });
    ready(cx);
    assert!(!fx.path(".kiro/skills/alpha").exists());
    assert!(is_link(&fx.path(".claude/skills/alpha")));
    assert!(modal_ids(cx).is_empty());
}

#[gpui::test]
fn a_hidden_platform_asks_once_and_then_loses_its_switch(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    fx.install(cx, "alpha", "kiro", "copy");
    fx.enable(cx, "kiro", false);
    let (_, cx) = fx.open(cx, Grid);
    wait(cx, "skill-card-platform-alpha-kiro");
    assert_eq!(named(cx, "hidden or disabled platform").len(), 1);

    // A copy and a hidden platform: two reasons, one question.
    tap(cx, "skill-card-platform-alpha-kiro");
    assert_eq!(modal_ids(cx), ["project-removal"]);
    assert!(!named(cx, "This copy and any changes in it are deleted").is_empty());
    assert!(!named(cx, "cannot be installed here again").is_empty());
    tap(cx, "project-confirm");
    until(cx, "the copy is gone", |cx| {
        fx.recorded(cx) == [".claude/skills/alpha"]
    });
    ready(cx);
    assert!(modal_ids(cx).is_empty(), "not a second question");
    gone(cx, "skill-card-platform-alpha-kiro");
    wait(cx, "skill-card-platform-alpha-grok");
    // The keyboard is still on the card whose switch went away.
    press(cx, "enter");
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    press(cx, "escape");
    tab_to(cx, "Install alpha to platforms");
    press(cx, "enter");
    assert_eq!(modal_ids(cx), ["project-locations"]);
}

#[gpui::test]
fn a_skill_of_the_project_is_only_removed_where_it_is(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    write_skill_md(&fx.path(".claude/skills/own"), "own", Some("real files"));
    let shared = fx.outside("shared/own");
    write_skill_md(&shared, "own", Some("linked files"));
    std::fs::create_dir_all(fx.path(".kiro/skills")).unwrap();
    symlink_dir(&shared, &fx.path(".kiro/skills/own"));
    fx.rescan(cx);
    let (_, cx) = fx.open(cx, Grid);
    let real = fx.own_key(cx, ".claude/skills/own");
    let link = fx.own_key(cx, ".kiro/skills/own");
    wait(cx, format!("skill-card-{real}"));
    wait(cx, format!("skill-card-{link}"));
    for id in ["claude-code", "kiro", "grok", "universal-agents"] {
        assert!(!shown(cx, format!("skill-card-platform-{real}-{id}")));
        assert!(!shown(cx, format!("skill-card-platform-{link}-{id}")));
    }

    tap(cx, format!("skill-card-action-{link}-0"));
    assert_eq!(modal_ids(cx), ["project-removal"]);
    assert_eq!(named(cx, "Only the link is removed").len(), 1);
    assert!(named(cx, "all its files are deleted").is_empty());
    tap(cx, "project-confirm");
    gone(cx, format!("skill-card-{link}"));
    assert!(!is_link(&fx.path(".kiro/skills/own")));
    assert!(shared.join("SKILL.md").is_file(), "the target stays");

    tap(cx, format!("skill-card-action-{real}-0"));
    assert_eq!(named(cx, "all its files are deleted").len(), 1);
    tap(cx, "project-cancel");
    assert!(fx.path(".claude/skills/own/SKILL.md").is_file());
    assert_eq!(fx.recorded(cx), [".claude/skills/own"]);
}

#[gpui::test]
fn a_write_shows_on_its_switch_and_blocks_the_others(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    fx.install(cx, "beta", "claude-code", "symlink");
    let (_, cx) = fx.open(cx, Grid);
    wait(cx, "skill-card-platform-alpha-kiro");
    fx.gate.hold();
    tap(cx, "skill-card-platform-alpha-kiro");
    until(cx, "the switch is busy", |cx| {
        let busy = named(cx, "working");
        busy.len() == 1 && busy[0].contains("Kiro")
    });
    // Two cards with four switches each; one is the busy one.
    until(cx, "the others wait", |cx| {
        named(cx, "wait for the current change").len() >= 7
    });
    tap_now(cx, "skill-card-platform-alpha-grok");
    tap_now(cx, "skill-card-platform-beta-claude-code");
    assert_eq!(fx.gate.writes(), 1);
    fx.gate.fail_next("The disk is full.");
    fx.gate.release();
    until(cx, "the reason is shown", |cx| {
        toast_messages(cx)
            .iter()
            .any(|m| m.contains("The disk is full."))
    });
    until(cx, "the switches are back", |cx| {
        named(cx, "working").is_empty() && named(cx, "wait for the current change").is_empty()
    });
    assert_eq!(
        fx.recorded(cx),
        [".claude/skills/alpha", ".claude/skills/beta"]
    );
    tap(cx, "skill-card-platform-alpha-kiro");
    until(cx, "it works again", |cx| fx.recorded(cx).len() == 3);

    // A scan blocks writes as well.
    until(cx, "read back", |cx| named(cx, "working").is_empty());
    fx.gate.hold();
    tap(cx, "project-rescan");
    until(cx, "the switches wait", |cx| {
        !named(cx, "wait for the scan").is_empty()
    });
    tap_now(cx, "skill-card-platform-alpha-grok");
    assert_eq!(fx.gate.writes(), 2);
    fx.gate.release();
    until(cx, "the scan ends", |cx| {
        named(cx, "wait for the scan").is_empty()
    });
}

/// The cards are rebuilt off the UI thread, so a quick second click can reach
/// a control that was drawn before the first one locked the project.
#[gpui::test]
fn a_click_that_comes_too_late_is_answered(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    fx.install(cx, "beta", "claude-code", "symlink");
    write_skill_md(&fx.path(".grok/skills/house"), "house", None);
    fx.rescan(cx);
    let house = format!("skill-card-action-{}-0", fx.own_key(cx, "house"));
    let (_, cx) = fx.open(cx, Grid);
    for (count, name, second) in [
        (1, "beta", "skill-card-platform-beta-kiro"),
        (2, "beta", "skill-card-platform-beta-claude-code"),
        (3, "house", house.as_str()),
    ] {
        ready(cx);
        wait(cx, second);
        let first = bounds(cx, "skill-card-platform-alpha-kiro").center();
        let second = bounds(cx, second).center();
        fx.gate.hold();
        cx.update(|window, cx| {
            for position in [first, second] {
                let (modifiers, button) = Default::default();
                let down = gpui::MouseDownEvent {
                    position,
                    modifiers,
                    button,
                    click_count: 1,
                    first_mouse: false,
                };
                let up = gpui::MouseUpEvent {
                    position,
                    modifiers,
                    button,
                    click_count: 1,
                };
                window.dispatch_event(gpui::PlatformInput::MouseDown(down), cx);
                window.dispatch_event(gpui::PlatformInput::MouseUp(up), cx);
            }
        });
        redraw(cx);
        assert_eq!(fx.gate.writes(), count, "one write at a time");
        assert!(modal_ids(cx).is_empty());
        let told = toast_messages(cx);
        let last = told.last().map(|message| message.as_ref());
        let expected = "wait for the current change to finish";
        assert!(last.is_some_and(|m| m.contains(name) && m.contains(expected)));
        assert_eq!(told.len(), count);
        fx.gate.release();
    }
    ready(cx);
    assert_eq!(
        fx.recorded(cx),
        [
            ".claude/skills/alpha",
            ".claude/skills/beta",
            ".grok/skills/house",
            ".kiro/skills/alpha"
        ]
    );
}

#[gpui::test]
fn another_target_leaves_the_project_and_ignores_a_late_write(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    fx.install(cx, "alpha", "kiro", "copy");
    let (h, cx) = fx.open(cx, Grid);
    tap(cx, "skill-card-platform-alpha-kiro");
    assert_eq!(modal_ids(cx), ["project-removal"]);
    let project = fx.id.clone();
    h.projects
        .update(cx, |model, cx| model.set_local(false, cx));
    until(cx, "the question goes with the project", |cx| {
        modal_ids(cx).is_empty()
    });
    gone(cx, "skill-card-alpha");
    h.projects.update(cx, |model, cx| model.set_local(true, cx));
    wait(cx, "skill-card-platform-alpha-grok");

    fx.gate.hold();
    tap(cx, "skill-card-platform-alpha-grok");
    until(cx, "the write runs", |_| fx.gate.writes() == 1);
    h.projects
        .update(cx, |model, cx| model.set_local(false, cx));
    fx.gate.release();
    until(cx, "the old write lands on disk", |_| {
        is_link(&fx.path(".grok/skills/alpha"))
    });
    until(cx, "the write has answered", |_| fx.gate.answered() == 1);
    fx.arrive(cx);
    assert!(!shown(cx, "skill-card-alpha"));
    h.projects.read_with(cx, |model, _| {
        assert!(model.projects().is_empty());
        assert!(!model.busy());
    });
    assert!(toast_messages(cx).is_empty());
    h.projects.update(cx, |model, cx| model.set_local(true, cx));
    wait(cx, "skill-card-alpha");
    assert!(named(cx, "working").is_empty(), "{project}");
}

#[gpui::test]
fn a_platform_hidden_elsewhere_changes_the_switches(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    let (h, cx) = fx.open(cx, Grid);
    wait(cx, "skill-card-platform-alpha-kiro");
    fx.enable(cx, "kiro", false);
    h.platforms.update(cx, |platforms, cx| platforms.reload(cx));
    gone(cx, "skill-card-platform-alpha-kiro");
    assert!(shown(cx, "skill-card-platform-alpha-grok"));
}
