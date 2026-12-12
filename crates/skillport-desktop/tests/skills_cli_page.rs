//! GPUI interactions use a synthetic service for all external boundaries.
mod support;
use gpui::{TestAppContext, VisualTestContext};
use skillport_core::{ipc_error::IpcError, services::skills_cli::*};
use skillport_desktop::{
    models::{core_future::CoreFuture, skills_cli::*},
    shell::route::Route,
};
use std::sync::{Arc, Mutex};
use support::shell::{mount_shell_with, ShellOptions};
use support::ui::{click, modal_ids, press, redraw};

fn wait(cx: &mut VisualTestContext, tag: &'static str) {
    for _ in 0..250 {
        redraw(cx);
        if cx.debug_bounds(tag).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("missing {tag}, modals {:?}", modal_ids(cx));
}
fn tap(cx: &mut VisualTestContext, tag: &'static str) {
    wait(cx, tag);
    let p = cx.debug_bounds(tag).unwrap().center();
    click(cx, p.x, p.y);
}

#[derive(Default)]
struct Fixture(Mutex<Vec<String>>);
impl Source for Fixture {
    fn call(&self, _job: String, request: Request) -> CoreFuture<Reply> {
        let mut calls = self.0.lock().unwrap();
        let reply = match request {
            Request::Load => {
                calls.push("list".into());
                let snapshot=serde_json::from_value(serde_json::json!({"canonicalRoot":"root","lockPath":"lock","skills":[{
                    "name":"alpha","installKind":"canonical","agents":[],"source":"org/repo","sourceTypeBucket":"github","canonicalPath":"/root/alpha",
                    "placements":[{"agentId":"cursor","displayName":"Cursor","state":"missing","targetPath":"test"}]
                },{
                    "name":"stale","installKind":"missing","agents":[],"source":"org/repo","sourceTypeBucket":"github",
                    "placements":[{"agentId":"cursor","displayName":"Cursor","state":"unavailable","targetPath":"test","reasonCode":"canonical_missing"}]
                },{
                    "name":"offline","installKind":"canonical","agents":[],"source":"org/repo","sourceTypeBucket":"github",
                    "placements":[{"agentId":"cursor","displayName":"Cursor","state":"unavailable","targetPath":"test","reasonCode":"platform_disabled"}]
                }]})).unwrap();
                let targets = vec![SkillsCliInstallTarget {
                    id: "cursor".into(),
                    display_name: "Cursor".into(),
                    cli_agent: "cursor".into(),
                    icon_name: None,
                    is_enabled: true,
                    default_selected: true,
                }];
                Reply::Loaded(
                    Arc::new(Inventory {
                        snapshot,
                        targets,
                        doctor: Ok(SkillsCliDoctorReport {
                            node_version: "26".into(),
                            npm_spec: "skills".into(),
                        }),
                        recent: Some(vec!["org/repo".into()]),
                    }),
                    Err(IpcError::new("internal.unexpected", "Unavailable", true)),
                )
            }
            Request::Preview(source) => {
                calls.push(format!("preview:{source}"));
                Reply::Preview(SkillsCliSourcePreview {
                    source,
                    skills: vec!["alpha".into(), "next".into()],
                })
            }
            Request::Install(input) => {
                calls.push(format!(
                    "install:{}:{}:{}",
                    input.source,
                    input.skills.join(","),
                    input.agents.join(",")
                ));
                Reply::Installed(
                    SkillsCliAddResult {
                        installed_skills: 1,
                        targeted_platforms: 1,
                    },
                    None,
                )
            }
            Request::Document(skill_name) => {
                calls.push(format!("doc:{skill_name}"));
                Reply::Document(SkillsCliSkillDoc {
                    skill_name,
                    content: "# Demo".into(),
                    byte_size: 6,
                })
            }
            Request::Placement(action, items, skipped) => {
                calls.push(format!(
                    "place:{action:?}:{}:{}",
                    items[0].skill_name, items[0].skillport_agent_id
                ));
                Reply::Placed(
                    action,
                    SkillsCliPlacementMutationOutcome {
                        succeeded: vec![SkillsCliPlacementMutationItem {
                            skill_name: "alpha".into(),
                            agent_id: "cursor".into(),
                        }],
                        ..Default::default()
                    },
                    skipped,
                )
            }
            Request::Plan(names) => {
                calls.push(format!("plan:{}", names.join(",")));
                Reply::Plans(
                    names
                        .into_iter()
                        .map(|skill_name| SkillsCliRemovePlan {
                            skill_name,
                            confirmable: true,
                            owned_canonical: true,
                            managed_placements: vec![],
                            retained_direct_copies: vec![],
                            conflicts: vec![],
                        })
                        .collect(),
                )
            }
            Request::Remove(name, force) => {
                calls.push(format!("remove:{name}:{force}"));
                Reply::Changed(vec![name])
            }
            Request::Export {
                selected,
                inventory,
                ..
            } => {
                let export = skillport_desktop::views::skills_cli::export(
                    &inventory.snapshot.skills,
                    &inventory.targets,
                    selected.as_ref(),
                );
                calls.push(format!("export:{}", export["scope"].as_str().unwrap()));
                Reply::Exported(selected.is_some())
            }
            _ => panic!("unexpected request"),
        };
        Box::pin(async move { Ok(reply) })
    }
}

#[gpui::test]
fn cleanup_previews_only_stale_rows_by_default(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Arc::new(Fixture::default());
    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::SkillsCli,
            skills_cli: Some(fixture.clone()),
            ..Default::default()
        },
    );
    wait(cx, "skills-cli-ready");
    tap(cx, "cli-cleanup");
    tap(cx, "cli-cleanup-review");
    wait(cx, "cli-remove-confirm");
    press(cx, "escape");
    assert_eq!(fixture.0.lock().unwrap().as_slice(), ["list", "plan:stale"]);
}

#[gpui::test]
fn inventory_is_local_and_selectable(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Arc::new(Fixture::default());
    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::SkillsCli,
            skills_cli: Some(fixture.clone()),
            ..Default::default()
        },
    );
    wait(cx, "skill-card-alpha");
    tap(cx, "skill-card-select-alpha");
    wait(cx, "skills-cli-batch");
    tap(cx, "skills-cli-refresh");
    wait(cx, "skills-cli-ready");
    assert_eq!(fixture.0.lock().unwrap().as_slice(), ["list", "list"]);
    tap(cx, "cli-export-selected");
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    redraw(cx);
    assert_eq!(fixture.0.lock().unwrap().len(), 2);
    tap(cx, "cli-export-selected");
    cx.simulate_new_path_selection(|_| Some("fixture.json".into()));
    wait(cx, "skills-cli-ready");
    assert!(fixture
        .0
        .lock()
        .unwrap()
        .contains(&"export:selected".into()));
    tap(cx, "cli-batch-open");
    tap(cx, "cli-batch-link-0");
    wait(cx, "skills-cli-ready");
    press(cx, "escape");
    tap(cx, "cli-install-open");
    tap(cx, "cli-recent-0");
    tap(cx, "cli-step-next");
    tap(cx, "cli-install-commit");
    wait(cx, "skills-cli-ready");
    assert!(fixture
        .0
        .lock()
        .unwrap()
        .contains(&"install:org/repo:next:cursor".into()));
    tap(cx, "skill-card-alpha");
    press(cx, "enter");
    wait(cx, "cli-document");
    tap(cx, "cli-placement-0");
    wait(cx, "cli-detail-ready");
    tap(cx, "cli-detail-remove");
    wait(cx, "cli-remove-confirm");
    assert!(!fixture
        .0
        .lock()
        .unwrap()
        .iter()
        .any(|s| s.starts_with("remove:")));
    tap(cx, "cli-remove-confirm");
    wait(cx, "skills-cli-ready");
    let calls = fixture.0.lock().unwrap();
    for expected in [
        "doc:alpha",
        "place:Link:alpha:cursor",
        "plan:alpha",
        "remove:alpha:false",
    ] {
        assert!(
            calls.iter().any(|call| call == expected),
            "{expected} {calls:?}"
        );
    }
}
