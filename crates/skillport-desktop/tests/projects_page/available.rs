//! The Central skills a project does not have yet, below the installed ones.

use std::sync::{Arc, Mutex};

use gpui::{TestAppContext, VisualTestContext};
use skillport_core::test_support::write_skill_md;
use skillport_desktop::shell::route::Route;
use skillport_desktop::ui::skill_card::Presentation::{Grid, List};

use crate::fixture::{
    bounds, gone, group_of, grouped, is_link, named, nodes, shown, tap, until, wait, Fixture,
};
use crate::support::shell::ShellOptions;
use crate::support::ui::{modal_ids, press, redraw, toast_messages};

fn headings(cx: &mut VisualTestContext, installed: usize, available: usize) {
    let expected = [
        format!("Installed  {installed}"),
        format!("In Central, not installed here  {available}"),
    ];
    until(cx, &format!("{expected:?}"), |cx| {
        let nodes = nodes(cx);
        expected.iter().all(|name| {
            let mut labels = nodes.iter().filter_map(|node| node["label"].as_str());
            labels.any(|label| label == name)
        })
    });
}

fn search(cx: &mut VisualTestContext, text: &str) {
    tap(cx, "project-search");
    press(cx, "secondary-a");
    cx.simulate_input(text);
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(75));
    redraw(cx);
}

#[gpui::test]
fn the_rest_of_central_is_listed_below_and_can_be_folded(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["Gamma", "alpha", "beta", "delta"]);
    // One platform is enough to be installed; an own namesake is not.
    fx.install(cx, "alpha", "claude-code", "symlink");
    write_skill_md(&fx.path(".claude/skills/delta"), "delta", Some("own"));
    fx.rescan(cx);
    let own = fx.own_key(cx, ".claude/skills/delta");
    let (h, cx) = fx.open(cx, List);
    headings(cx, 2, 3);
    for (card, group) in [
        ("alpha", "installed"),
        (&own, "installed"),
        ("beta", "available"),
        ("delta", "available"),
        ("Gamma", "available"),
    ] {
        grouped(cx, card, group);
    }
    let mut top = |card: &str| bounds(cx, format!("skill-card-{card}")).top();
    assert!(top("beta") < top("delta") && top("delta") < top("Gamma"));

    tap(cx, "skill-group-available");
    gone(cx, "skill-card-beta");
    assert!(shown(cx, "skill-card-alpha"));
    headings(cx, 2, 3);
    // The choice is kept while the app runs, also without the page.
    let go = |cx: &mut VisualTestContext, route: Route| {
        h.view.update(cx, |shell, cx| shell.navigate(route, cx));
        redraw(cx);
    };
    go(cx, Route::Projects);
    wait(cx, format!("projects-open-{}", fx.id));
    go(cx, Route::Project(fx.id.clone().into()));
    wait(cx, "skill-card-alpha");
    headings(cx, 2, 3);
    assert!(!shown(cx, "skill-card-beta"));
    tap(cx, "skill-group-available");
    wait(cx, "skill-card-beta");
    tap(cx, "skill-group-installed");
    gone(cx, "skill-card-alpha");
    assert!(shown(cx, "skill-card-beta"));
}

#[gpui::test]
fn installing_moves_the_card_up_and_the_focus_with_it(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta", "gamma"]);
    fx.install(cx, "gamma", "claude-code", "symlink");
    let (_, cx) = fx.open(cx, Grid);
    headings(cx, 1, 2);
    grouped(cx, "alpha", "available");
    tap(cx, "skill-card-platform-alpha-kiro");
    grouped(cx, "alpha", "installed");
    assert!(is_link(&fx.path(".kiro/skills/alpha")));
    assert_eq!(
        fx.recorded(cx),
        [".claude/skills/gamma", ".kiro/skills/alpha"]
    );
    assert_eq!(fx.gate.writes(), 1);
    headings(cx, 2, 1);
    assert_eq!(named(cx, "2 skills · 2 locations").len(), 1);
    assert!(toast_messages(cx).is_empty(), "it is there to see");
    until(cx, "read back", |cx| named(cx, "working").is_empty());
    press(cx, "enter");
    assert_eq!(modal_ids(cx), ["project-locations"]);
    assert_eq!(named(cx, "Install locations of “alpha”").len(), 1);
    press(cx, "escape");

    // Its last location takes the card back down, again with the keyboard.
    tap(cx, "skill-card-platform-alpha-kiro");
    grouped(cx, "alpha", "available");
    headings(cx, 1, 2);
    until(cx, "read back", |cx| named(cx, "working").is_empty());
    press(cx, "enter");
    assert_eq!(named(cx, "Install locations of “alpha”").len(), 1);
}

#[gpui::test]
fn a_card_that_goes_out_of_sight_leaves_the_focus_and_says_where_it_went(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta", "delta", "gamma"]);
    fx.install(cx, "gamma", "claude-code", "symlink");
    let (_, cx) = fx.open(cx, Grid);
    let told = |cx: &mut VisualTestContext, skill: &str, platform: &str, path: &str| {
        let path = path.replace('/', std::path::MAIN_SEPARATOR_STR);
        until(cx, "the user is told where it went", |cx| {
            toast_messages(cx).iter().any(|message| {
                message.contains(skill) && message.contains(platform) && message.contains(&path)
            })
        });
    };
    // Folded away.
    tap(cx, "skill-group-installed");
    gone(cx, "skill-card-gamma");
    tap(cx, "skill-card-platform-alpha-kiro");
    gone(cx, "skill-card-alpha");
    headings(cx, 2, 2);
    told(cx, "alpha", "Kiro", ".kiro/skills/alpha");
    press(cx, "enter");
    assert_eq!(named(cx, "Install locations of “beta”").len(), 1);
    press(cx, "escape");

    // Filtered away.
    tap(cx, "skill-group-installed");
    tap(cx, "project-facets-toggle");
    tap(cx, "project-cli-claude-code");
    headings(cx, 1, 2);
    tap(cx, "skill-card-platform-beta-grok");
    gone(cx, "skill-card-beta");
    headings(cx, 1, 1);
    told(cx, "beta", "Grok", ".grok/skills/beta");
    press(cx, "enter");
    assert_eq!(named(cx, "Install locations of “delta”").len(), 1);
}

#[gpui::test]
fn a_failed_install_leaves_the_card_and_says_why(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta"]);
    fx.install(cx, "beta", "claude-code", "symlink");
    let (_, cx) = fx.open(cx, Grid);
    grouped(cx, "alpha", "available");
    fx.gate.fail_next("The disk is full.");
    tap(cx, "skill-card-platform-alpha-kiro");
    until(cx, "the reason is shown", |cx| {
        toast_messages(cx)
            .iter()
            .any(|m| m.contains("The disk is full."))
    });
    until(cx, "read back", |cx| named(cx, "working").is_empty());
    assert_eq!(group_of(cx, "alpha"), Some("available"));
    headings(cx, 1, 1);
    assert_eq!(fx.recorded(cx), [".claude/skills/beta"]);
    // The same switch, by keyboard: nothing moved.
    press(cx, "space");
    grouped(cx, "alpha", "installed");
}

#[gpui::test]
fn an_own_namesake_only_blocks_its_own_place(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    write_skill_md(&fx.path(".kiro/skills/alpha"), "alpha", Some("own"));
    let mine = std::fs::read_to_string(fx.path(".kiro/skills/alpha/SKILL.md")).unwrap();
    fx.rescan(cx);
    let own = fx.own_key(cx, ".kiro/skills/alpha");
    let (_, cx) = fx.open(cx, Grid);
    grouped(cx, "alpha", "available");
    let blocked = named(cx, "the project has its own skill with this name");
    assert!(
        blocked.len() == 1 && blocked[0].contains("Kiro"),
        "{blocked:?}"
    );
    tap(cx, "skill-card-platform-alpha-kiro");
    redraw(cx);
    assert_eq!(fx.gate.writes(), 0);

    tap(cx, "skill-card-platform-alpha-grok");
    grouped(cx, "alpha", "installed");
    grouped(cx, &own, "installed");
    assert!(is_link(&fx.path(".grok/skills/alpha")));
    assert_eq!(
        std::fs::read_to_string(fx.path(".kiro/skills/alpha/SKILL.md")).unwrap(),
        mine
    );
    assert!(!is_link(&fx.path(".kiro/skills/alpha")));
}

#[gpui::test]
fn the_filter_leaves_the_rest_of_central_and_the_search_covers_both(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha", "beta", "best"]);
    fx.install(cx, "alpha", "claude-code", "symlink");
    let (_, cx) = fx.open(cx, List);
    headings(cx, 1, 2);
    tap(cx, "project-facets-toggle");
    tap(cx, "project-cli-kiro");
    wait(cx, "project-empty");
    headings(cx, 0, 2);
    assert!(!shown(cx, "skill-card-alpha"));
    assert_eq!(named(cx, "No skills installed for Kiro").len(), 1);
    // A list row installs through its action.
    let row = bounds(cx, "skill-card-beta").center();
    cx.simulate_mouse_move(row, None, gpui::Modifiers::default());
    tap(cx, "skill-card-action-beta-0");
    assert_eq!(modal_ids(cx), ["project-locations"]);
    tap(cx, "project-location-kiro");
    grouped(cx, "beta", "installed");
    press(cx, "escape");
    headings(cx, 1, 1);
    tap(cx, "project-cli-all");
    headings(cx, 2, 1);

    search(cx, "BE");
    headings(cx, 1, 1);
    assert!(!shown(cx, "skill-card-alpha"));
    // No match in one group is said there; the other one goes on.
    search(cx, "about best");
    headings(cx, 0, 1);
    assert!(shown(cx, "project-group-no-match") && !shown(cx, "project-no-match"));
    search(cx, "alpha");
    headings(cx, 1, 0);
    assert!(shown(cx, "project-group-no-match") && !shown(cx, "project-no-match"));
    search(cx, "nothing like it");
    wait(cx, "project-no-match");
    assert!(!shown(cx, "skill-group-installed") && !shown(cx, "skill-group-available"));
    tap(cx, "project-clear-search");
    headings(cx, 2, 1);
}

#[gpui::test]
fn trouble_with_central_stays_in_its_group(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha-skill", "beta"]);
    fx.install(cx, "beta", "claude-code", "symlink");
    let gate = Arc::new(Mutex::new(false));
    let options = ShellOptions {
        central_open: Some(gate.clone()),
        central_error: Some("The library is locked."),
        ..Default::default()
    };
    let (h, cx) = fx.open_with(cx, Grid, options);
    wait(cx, "project-central-loading");
    grouped(cx, "beta", "installed");
    *gate.lock().unwrap() = true;
    wait(cx, "project-central-error");
    assert!(!named(cx, "Failed to load central skills").is_empty());
    // The installed skills work meanwhile.
    tap(cx, "skill-card-platform-beta-kiro");
    until(cx, "installed", |_| is_link(&fx.path(".kiro/skills/beta")));
    wait(cx, "project-central-error");
    *h.central_error.lock().unwrap() = None;
    tap(cx, "project-central-error-action");
    grouped(cx, "alpha-skill", "available");
    assert!(!shown(cx, "project-central-error"));
}

#[gpui::test]
fn an_empty_project_starts_with_what_central_has(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &["alpha"]);
    let (_, cx) = fx.open(cx, Grid);
    grouped(cx, "alpha", "available");
    assert!(!shown(cx, "project-empty") && !shown(cx, "skill-group-installed"));
    // With everything installed there is nothing left to offer.
    tap(cx, "skill-card-platform-alpha-kiro");
    grouped(cx, "alpha", "installed");
    assert!(!shown(cx, "skill-group-available"));
}

#[gpui::test]
fn without_any_skill_the_page_leads_to_central(cx: &mut TestAppContext) {
    let fx = Fixture::new(cx, &[]);
    let (h, cx) = fx.open(cx, Grid);
    wait(cx, "project-empty");
    assert!(!shown(cx, "skill-group-available"));
    assert_eq!(named(cx, "Open Central Skills").len(), 1);
    tap(cx, "project-open-central");
    until(cx, "Central opens", |cx| {
        h.view.read_with(cx, |shell, _| shell.route().clone()) == Route::Central
    });
}
