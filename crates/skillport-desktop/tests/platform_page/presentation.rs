//! Pages without a stored view follow the Central Skills page.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{TestAppContext, VisualTestContext};
use skillport_core::services::obsidian::ObsidianVault as Vault;
use skillport_desktop::models::core_future::CoreFuture;
use skillport_desktop::models::obsidian::{Reply, Request, Skills, Source};
use skillport_desktop::models::settings::{ListPage, SKILL_LIST_PRESENTATION_KEY};
use skillport_desktop::shell::route::Route;
use skillport_desktop::ui::skill_card::Presentation;

use super::fixture::{eventually_eq, DEADLINE};
use super::support::shell::{mount_shell_with, Harness, ShellOptions};
use super::support::ui::redraw;
use super::tap;

struct Vaults;

impl Source for Vaults {
    fn run(&self, request: Request) -> CoreFuture<Reply> {
        Box::pin(async move {
            Ok(match request {
                Request::Vaults => Reply::Vaults(vec![Vault {
                    id: "notes".into(),
                    name: "notes".into(),
                    skill_count: 0,
                    path: "/notes".into(),
                }]),
                Request::Skills(_) => Reply::Skills(Skills {
                    rows: Vec::new(),
                    summaries: HashMap::new(),
                }),
                _ => panic!("this test only lists the vault"),
            })
        })
    }
}

/// The views the page's header shows as selected: always exactly one.
fn shown(cx: &mut VisualTestContext) -> Vec<String> {
    redraw(cx);
    let tree = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("accessibility tree is active");
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .map(|node| &node["aria"])
        .filter(|aria| {
            aria["role"].as_str() == Some("Tab") && aria["selected"].as_bool() == Some(true)
        })
        .filter_map(|aria| aria["label"].as_str())
        .filter(|label| ["List", "Grid"].contains(label))
        .map(ToOwned::to_owned)
        .collect()
}

fn open(h: &Harness, cx: &mut VisualTestContext, route: &Route) {
    h.view
        .update(cx, |view, cx| view.navigate(route.clone(), cx));
    if *route == Route::Obsidian {
        super::wait(cx, "vault-search");
    }
    redraw(cx);
    redraw(cx);
}

#[gpui::test]
fn open_pages_follow_central_without_storing_a_view_of_their_own(cx: &mut TestAppContext) {
    super::fixture::app_dir();
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            stored_settings: HashMap::from([(
                SKILL_LIST_PRESENTATION_KEY.to_owned(),
                r#"{"platform":"table"}"#.to_owned(),
            )]),
            obsidian: Some(Arc::new(Vaults)),
            patience: DEADLINE,
            ..Default::default()
        },
    );
    cx.simulate_accessibility_activation();
    let pages = [
        (Route::Platform("claude-code".into()), "List"),
        (Route::Project("alpha".into()), "List"),
        (Route::Marketplace, "Grid"),
        (Route::SkillsCli, "List"),
        (Route::Collections, "List"),
        (Route::Obsidian, "List"),
    ];
    for (route, default) in &pages {
        open(&h, cx, route);
        eventually_eq!(
            cx,
            shown(cx),
            [*default],
            "{route:?}: Central has no choice yet"
        );
    }
    let central = |cx: &mut VisualTestContext, view| {
        h.settings.update(cx, |settings, cx| {
            settings.set_presentation(ListPage::Central, view, cx)
        });
        redraw(cx);
    };
    // Each page is on screen while Central changes twice.
    for (route, _) in &pages {
        open(&h, cx, route);
        for (view, label) in [
            (Presentation::Grid, "Grid"),
            (Presentation::List, "List"),
            (Presentation::Grid, "Grid"),
        ] {
            central(cx, view);
            eventually_eq!(cx, shown(cx), [label], "{route:?}");
        }
    }
    // The pages stay alive behind the Central page's own switch.
    for (click, label) in [
        ("central-presentation-0", "List"),
        ("central-presentation-1", "Grid"),
    ] {
        open(&h, cx, &Route::Central);
        tap(cx, click);
        for (route, _) in &pages {
            open(&h, cx, route);
            eventually_eq!(cx, shown(cx), [label], "{route:?} after {click}");
        }
    }
    let writes = h.store.take();
    assert!(!writes.is_empty());
    for (key, value) in &writes {
        assert_eq!(key, SKILL_LIST_PRESENTATION_KEY);
        assert!(
            [r#"{"central":"grid"}"#, r#"{"central":"list"}"#].contains(&value.as_str()),
            "following must not store a page choice: {value}"
        );
    }

    // A switch on one page stores that page alone and stops it following.
    open(&h, cx, &Route::Project("alpha".into()));
    tap(cx, "project-presentation-0");
    eventually_eq!(cx, shown(cx), ["List"]);
    assert_eq!(
        h.store.take(),
        [(
            SKILL_LIST_PRESENTATION_KEY.to_owned(),
            r#"{"central":"grid","project":"list"}"#.to_owned()
        )]
    );
    central(cx, Presentation::List);
    central(cx, Presentation::Grid);
    eventually_eq!(cx, shown(cx), ["List"]);
    open(&h, cx, &Route::SkillsCli);
    eventually_eq!(cx, shown(cx), ["Grid"], "the other pages still follow");
}
