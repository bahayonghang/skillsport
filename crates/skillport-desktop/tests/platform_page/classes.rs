//! Manageable against read-only skills: the two tabs, the way from a search to
//! the other tab, and the facet panel of each tab.

use std::time::Duration;

use gpui::{px, size, TestAppContext, VisualTestContext};
use skillport_core::db;
use skillport_desktop::models::platforms::PlatformModel;
use skillport_desktop::shell::route::Route;

use super::fixture::{
    cards, eventually, eventually_eq, go, has_label, open, shown, tab_to, tabs, Observed, Page,
};
use super::support::ui::{bounds, press, redraw};
use super::{tap, wait};

fn search(cx: &mut VisualTestContext, text: &str) {
    tap(cx, "platform-search");
    press(cx, "secondary-a backspace");
    cx.simulate_input(text);
    cx.executor().advance_clock(Duration::from_millis(60));
    redraw(cx);
}

/// The Universal count the sidebar shows, from its own model and on screen.
fn sidebar(page: &Page, cx: &mut VisualTestContext) -> usize {
    let count = page.h.platforms.read_with(cx, |model: &PlatformModel, _| {
        skillport_desktop::views::platform_targets::sidebar_targets(
            model.agents(),
            model.visibility(),
            model.counts(),
            false,
        )
        .into_iter()
        .find(|target| target.is_universal())
        .and_then(|target| target.count)
        .unwrap()
    });
    wait(cx, "platform-universal-agents");
    count
}

const CODEX: Observed<'static> = Observed {
    agent: "codex",
    row: "",
    skill: "",
    kind: "plugin",
    read_only: true,
    source: "codex-plugins/cache/org/demo/1.0",
    link: "copy",
};

#[gpui::test]
fn every_observed_row_is_in_one_tab_and_manageable_matches_the_sidebar(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, "universal-agents", |seed| async move {
        // No source kind at all: writable all the same.
        seed.install("codex", "copied", "copy").await;
        seed.install("codex", "linked", "symlink").await;
        for (row, skill, kind) in [
            ("plugin-tool", "tool", "plugin"),
            // The same skill id as a writable row.
            ("plugin-copied", "copied", "plugin"),
            ("locked", "locked", "user"),
        ] {
            seed.observe(Observed {
                row,
                skill,
                kind,
                ..CODEX
            })
            .await;
        }
    });
    let all = [
        "copied",
        "linked",
        "plugin-tool",
        "plugin-copied",
        "locked",
        "elsewhere",
    ];
    eventually_eq!(
        cx,
        tabs(cx),
        ["Manageable 2*", "Read-only 3"],
        "not every read-only row is a plugin, so the tab does not say so"
    );
    eventually_eq!(cx, sidebar(&page, cx), 2);
    eventually_eq!(cx, cards(cx, &all), ["copied", "linked"]);
    tap(cx, "platform-tabs-1");
    eventually_eq!(
        cx,
        cards(cx, &all),
        ["plugin-tool", "plugin-copied", "locked"],
        "each row once, and none is merged into its writable namesake"
    );
    eventually_eq!(cx, tabs(cx), ["Manageable 2", "Read-only 3*"]);

    // The one exception: a second writable folder of a skill is a row of its
    // own, while the sidebar counts installation records.
    page.change(cx, |seed| async move {
        seed.observe(Observed {
            row: "elsewhere",
            skill: "copied",
            kind: "user",
            read_only: false,
            source: "codex-extra",
            ..CODEX
        })
        .await;
    });
    eventually_eq!(cx, tabs(cx), ["Manageable 3", "Read-only 3*"]);
    eventually_eq!(cx, sidebar(&page, cx), 2);
    tap(cx, "platform-tabs-0");
    eventually_eq!(cx, cards(cx, &all), ["copied", "linked", "elsewhere"]);
}

#[gpui::test]
fn tabs_appear_only_with_read_only_skills_and_name_plugins(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, "claude-code", |seed| async move {
        seed.user("mine", "mine").await;
    });
    eventually_eq!(cx, cards(cx, &["mine"]), ["mine"]);
    eventually_eq!(cx, tabs(cx), [""; 0], "nothing to choose between");

    page.change(cx, |seed| async move {
        seed.plugin("extra", "extra", "demo").await;
    });
    eventually_eq!(cx, tabs(cx), ["Manageable 1*", "Read-only plugins 1"]);
    eventually_eq!(cx, cards(cx, &["mine", "extra"]), ["mine"]);
    tap(cx, "platform-tabs-1");
    eventually_eq!(cx, cards(cx, &["mine", "extra"]), ["extra"]);

    // The open tab loses its last skill.
    page.change(cx, |seed| async move {
        db::delete_agent_skill_observation(&seed.db, "extra")
            .await
            .unwrap();
    });
    eventually_eq!(cx, tabs(cx), [""; 0]);
    eventually_eq!(cx, cards(cx, &["mine", "extra"]), ["mine"]);

    // Only read-only skills: Manageable stays first and says why it is empty.
    page.change(cx, |seed| async move {
        seed.plugin("extra", "extra", "demo").await;
        db::delete_agent_skill_observation(&seed.db, "mine")
            .await
            .unwrap();
    });
    eventually_eq!(cx, tabs(cx), ["Manageable 0*", "Read-only plugins 1"]);
    eventually!(cx, shown(cx, "platform-empty-refresh"));
}

#[gpui::test]
fn a_search_leads_to_matches_in_the_other_tab(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, "claude-code", |seed| async move {
        seed.user("mine-review", "review").await;
        seed.user("mine-notes", "notes").await;
        seed.plugin("plugin-review", "review", "demo").await;
        seed.plugin("plugin-deploy", "deploy", "demo").await;
        seed.plugin("plugin-deploy-two", "deploy-two", "ops").await;
    });
    cx.simulate_resize(size(px(1440.), px(900.)));
    let all = [
        "mine-review",
        "mine-notes",
        "plugin-review",
        "plugin-deploy",
        "plugin-deploy-two",
    ];
    eventually_eq!(cx, cards(cx, &all), ["mine-review", "mine-notes"]);
    assert!(!shown(cx, "platform-other-tab"), "no search yet");

    // Matches on both sides: a line above the results.
    search(cx, "review");
    eventually_eq!(cx, cards(cx, &all), ["mine-review"]);
    wait(cx, "platform-other-tab");
    let hint = bounds(cx, "platform-other-tab");
    assert!(hint.bottom() <= bounds(cx, "platform-results").top());
    eventually!(cx, has_label(cx, "1 matching in “Read-only plugins”"));

    // Matches only on the other side: the empty state leads there too.
    search(cx, "deploy");
    eventually_eq!(cx, cards(cx, &all), [""; 0]);
    eventually!(cx, has_label(cx, "2 matching in “Read-only plugins”"));
    eventually!(cx, shown(cx, "platform-other-tab"));
    eventually!(cx, shown(cx, "platform-clear"));
    tap(cx, "platform-empty-other-tab");
    eventually_eq!(cx, cards(cx, &all), ["plugin-deploy", "plugin-deploy-two"]);
    eventually_eq!(cx, tabs(cx), ["Manageable 2", "Read-only plugins 3*"]);
    assert!(!shown(cx, "platform-other-tab"));

    // A package filter goes with the tab, the words stay.
    tap(cx, "platform-facet-package-org/ops");
    eventually_eq!(cx, cards(cx, &all), ["plugin-deploy-two"]);
    tap(cx, "platform-tabs-0");
    tap(cx, "platform-tabs-1");
    eventually_eq!(cx, cards(cx, &all), ["plugin-deploy", "plugin-deploy-two"]);

    // The entry above the results works from the keyboard, and the list can
    // be used at once.
    search(cx, "review");
    eventually_eq!(cx, cards(cx, &all), ["plugin-review"]);
    tab_to(cx, "Show in “Manageable”");
    press(cx, "enter");
    eventually_eq!(cx, cards(cx, &all), ["mine-review"]);
    press(cx, "down space");
    wait(cx, "platform-bulk-dock");

    // Nothing anywhere: only a way to clear.
    search(cx, "absent");
    eventually_eq!(cx, cards(cx, &all), [""; 0]);
    assert!(!shown(cx, "platform-other-tab"));
    assert!(!shown(cx, "platform-empty-other-tab"));
    tap(cx, "platform-clear");
    eventually_eq!(cx, cards(cx, &all), ["mine-review", "mine-notes"]);
    drop(page);
}

#[gpui::test]
fn facets_list_origins_and_a_repository_tree_with_counts_of_the_tab(cx: &mut TestAppContext) {
    let (page, cx) = open(cx, "claude-code", |seed| async move {
        for id in ["alpha", "beta", "gamma", "delta"] {
            seed.central(id).await;
            seed.observe(Observed {
                row: id,
                skill: id,
                link: "symlink",
                ..Default::default()
            })
            .await;
        }
        seed.user("solo", "solo").await;
        seed.repository("skills", "acme/skills", &["alpha", "beta"])
            .await;
        seed.repository("tools", "tools", &["gamma"]).await;
        // A copy keeps its repository, but only Central installs count there.
        seed.central("solo").await;
        db::assign_skills_to_repository(&seed.db, "skills", &["solo".into()], None)
            .await
            .unwrap();
        seed.plugin("p1", "one", "demo").await;
        seed.plugin("p2", "two", "demo").await;
        seed.observe(Observed {
            row: "locked",
            skill: "locked",
            read_only: true,
            source: "managed",
            ..Default::default()
        })
        .await;
    });
    let all = [
        "alpha", "beta", "gamma", "delta", "solo", "p1", "p2", "locked",
    ];
    assert!(!shown(cx, "platform-facets"), "closed below the breakpoint");
    cx.simulate_resize(size(px(1440.), px(900.)));
    redraw(cx);
    let counts = |cx: &mut VisualTestContext, expected: &[(&str, usize)]| {
        for (id, count) in expected {
            let tag = format!("platform-facet-{id}");
            eventually!(cx, shown(cx, &tag), "missing {tag}");
            eventually!(
                cx,
                shown(cx, &format!("{tag}-count-{count}")),
                "{tag} does not show {count}"
            );
        }
    };
    let manageable = [
        ("all", 5),
        ("central", 4),
        ("standalone", 1),
        ("repo-unassigned", 1),
        ("owner-gh:acme", 2),
        ("repo-skills", 2),
        ("repo-tools", 1),
    ];
    counts(cx, &manageable);
    assert!(!shown(cx, "platform-facet-cli"), "a zero row is left out");
    eventually!(cx, shown(cx, "platform-facet-section-github"));
    eventually!(cx, shown(cx, "platform-facet-repo-skills-dot"));
    eventually!(cx, shown(cx, "platform-facet-section-local"));
    assert!(!shown(cx, "platform-facet-section-plugins"));

    // Filters narrow the list; search, sort and grouping leave the counts.
    tap(cx, "platform-facet-repo-skills");
    eventually_eq!(cx, cards(cx, &all), ["alpha", "beta"]);
    search(cx, "beta");
    eventually_eq!(cx, cards(cx, &all), ["beta"]);
    counts(cx, &manageable);
    tap(cx, "platform-group");
    tap(cx, "menu-item-groups");
    counts(cx, &manageable);
    tap(cx, "platform-group");
    tap(cx, "menu-item-none");
    for order in ["menu-item-name", "menu-item-asc", "menu-item-desc"] {
        tap(cx, "platform-sort");
        tap(cx, order);
        counts(cx, &manageable);
    }
    tap(cx, "platform-sort");
    tap(cx, "menu-item-calls");
    search(cx, "");
    // The keyboard reaches the rows as well.
    tap(cx, "platform-facet-all");
    press(cx, "tab enter");
    eventually_eq!(cx, cards(cx, &all), ["alpha", "beta", "gamma", "delta"]);
    press(cx, "tab enter");
    eventually_eq!(cx, cards(cx, &all), ["solo"]);

    // The read-only tab has its own rows.
    tap(cx, "platform-tabs-1");
    eventually_eq!(cx, cards(cx, &all), ["p1", "p2", "locked"]);
    counts(
        cx,
        &[("all", 3), ("package-org/demo", 2), ("read-only-other", 1)],
    );
    assert!(!shown(cx, "platform-facet-section-repos"));
    assert!(!shown(cx, "platform-facet-central"));
    tap(cx, "platform-facet-package-org/demo");
    eventually_eq!(cx, cards(cx, &all), ["p1", "p2"]);
    tap(cx, "platform-facet-read-only-other");
    eventually_eq!(cx, cards(cx, &all), ["locked"]);

    // The chosen repository disappears: the page shows everything again.
    tap(cx, "platform-tabs-0");
    tap(cx, "platform-facet-repo-tools");
    eventually_eq!(cx, cards(cx, &all), ["gamma"]);
    page.change(cx, |seed| async move {
        db::delete_agent_skill_observation(&seed.db, "gamma")
            .await
            .unwrap();
    });
    eventually_eq!(cx, cards(cx, &all), ["alpha", "beta", "delta", "solo"]);
    assert!(!shown(cx, "platform-facet-section-local"));
    eventually!(cx, shown(cx, "platform-facet-all-active"));

    // A closed panel stays closed on the next platform page.
    tap(cx, "platform-facets-toggle");
    assert!(!shown(cx, "platform-facets"));
    go(&page, cx, Route::Central);
    eventually!(
        cx,
        shown(cx, "central-facets"),
        "each page keeps its own toggle"
    );
    go(&page, cx, Route::Platform("claude-code".into()));
    assert!(!shown(cx, "platform-facets"));

    // Folded groups hold across pages, but not for another target.
    tap(cx, "platform-facets-toggle");
    tap(cx, "platform-facet-section-source");
    assert!(!shown(cx, "platform-facet-all"));
    go(&page, cx, Route::Central);
    go(&page, cx, Route::Platform("claude-code".into()));
    eventually!(cx, shown(cx, "platform-facet-section-source"));
    assert!(!shown(cx, "platform-facet-all"));
    // Switching leads to Central, and the seeded database only answers for
    // the local target.
    for target in ["wsl-ubuntu", "local"] {
        page.switch(cx, target);
        go(&page, cx, Route::Platform("claude-code".into()));
    }
    wait(cx, "platform-facet-all");
}
