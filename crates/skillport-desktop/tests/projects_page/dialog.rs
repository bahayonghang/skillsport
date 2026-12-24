//! The dialog that lists every install location of a skill.

use gpui::TestAppContext;
use skillport_desktop::ui::skill_card::Presentation::Grid;

use crate::fixture::{grouped, is_link, named, shown, tab_to, tap, until, wait, Fixture};
use crate::support::ui::{modal_ids, press, redraw};

/// Enough platforms for more locations than a card shows.
const EXTRA: [&str; 5] = ["trae", "junie", "qwen", "factory-droid", "windsurf"];

#[gpui::test]
fn more_platforms_than_fit_are_all_managed_in_the_dialog(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    for agent in EXTRA {
        fx.enable(cx, agent, true);
    }
    fx.install(cx, "alpha", "claude-code", "symlink");
    fx.install(cx, "alpha", "windsurf", "copy");
    assert!(fx.layout(cx).targets.len() >= 7);
    let targets: Vec<String> = ["universal-agents", "claude-code", "grok", "kiro"]
        .into_iter()
        .chain(EXTRA)
        .map(ToOwned::to_owned)
        .collect();
    let (_, cx) = fx.open(cx, Grid);

    // +N is a button of its own; the card stays where it is.
    let more = "skill-card-platforms-more-alpha";
    wait(cx, more);
    let hidden: Vec<_> = targets
        .iter()
        .filter(|id| !shown(cx, format!("skill-card-platform-alpha-{id}")))
        .cloned()
        .collect();
    assert_eq!(hidden.len(), targets.len() - 6);
    tap(cx, more);
    assert_eq!(modal_ids(cx), ["project-locations"]);
    for id in &targets {
        wait(cx, format!("project-location-{id}"));
    }

    // Install into a platform the card has no room for.
    let extra = &hidden[0];
    let directory = |id: &str| {
        let layout_name = match id {
            "factory-droid" => ".factory",
            "windsurf" => ".windsurf",
            "junie" => ".junie",
            "qwen" => ".qwen",
            "trae" => ".trae",
            other => panic!("{other} fits on the card"),
        };
        fx.path(layout_name).join("skills/alpha")
    };
    let link = hidden.iter().find(|id| *id != "windsurf").unwrap();
    assert!(!extra.is_empty());
    tap(cx, format!("project-location-{link}"));
    until(cx, "it is linked there", |_| is_link(&directory(link)));
    assert_eq!(modal_ids(cx), ["project-locations"], "the dialog stays");
    // The same switch, by keyboard: it kept the focus over the write.
    until(cx, "read back", |cx| named(cx, "working").is_empty());
    redraw(cx);
    press(cx, "space");
    until(cx, "and removed", |_| !is_link(&directory(link)));

    // The copy asks here as well; cancel comes back to the dialog.
    until(cx, "read back", |cx| named(cx, "working").is_empty());
    tap(cx, "project-location-windsurf");
    assert_eq!(modal_ids(cx), ["project-locations", "project-removal"]);
    press(cx, "escape");
    assert_eq!(modal_ids(cx), ["project-locations"]);
    assert!(directory("windsurf").join("SKILL.md").is_file());
    tap(cx, "project-location-windsurf");
    tap(cx, "project-confirm");
    until(cx, "the copy is gone", |_| !directory("windsurf").exists());

    // Without any location left the dialog can still install.
    until(cx, "read back", |cx| named(cx, "working").is_empty());
    tap(cx, "project-location-claude-code");
    until(cx, "nothing is installed", |cx| fx.recorded(cx).is_empty());
    grouped(cx, "alpha", "available");
    assert_eq!(modal_ids(cx), ["project-locations"]);
    until(cx, "read back", |cx| named(cx, "working").is_empty());
    tap(cx, "project-location-kiro");
    until(cx, "installed again", |cx| {
        fx.recorded(cx) == [".kiro/skills/alpha"]
    });
    press(cx, "escape");
    grouped(cx, "alpha", "installed");
}

#[gpui::test]
fn the_dialog_opens_and_works_from_the_keyboard(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    let (_, cx) = fx.open(cx, Grid);
    tap(cx, "skill-card-name-alpha");
    assert_eq!(modal_ids(cx), ["skill-detail"], "the card opens its detail");
    press(cx, "escape");
    tab_to(cx, "Install alpha to platforms");
    press(cx, "enter");
    assert_eq!(modal_ids(cx), ["project-locations"]);
    // Close button, then one switch per location.
    press(cx, "tab tab space");
    until(cx, "the first location has it", |_| {
        is_link(&fx.path(".agents/skills/alpha"))
    });
    until(cx, "read back", |cx| named(cx, "working").is_empty());
    press(cx, "tab space");
    until(cx, "the second one is removed", |_| {
        !is_link(&fx.path(".claude/skills/alpha"))
    });
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    until(cx, "read back", |cx| named(cx, "working").is_empty());
    press(cx, "enter");
    assert_eq!(modal_ids(cx), ["project-locations"], "back on its button");
}

#[gpui::test]
fn the_dialog_explains_an_occupied_location(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    std::fs::create_dir_all(fx.path(".kiro/skills/alpha")).unwrap();
    let (_, cx) = fx.open(cx, Grid);
    tap(cx, "skill-card-action-alpha-0");
    wait(cx, "project-location-kiro");
    let reasons = named(cx, "a folder with this name is already here");
    assert!(
        reasons.iter().any(|name| name.contains("Kiro")),
        "{reasons:?}"
    );
    tap(cx, "project-location-kiro");
    assert_eq!(fx.gate.writes(), 0);
}
