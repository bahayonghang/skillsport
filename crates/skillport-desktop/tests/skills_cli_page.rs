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
use support::ui::{bounds, click, modal_ids, press, redraw};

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
struct Fixture(Mutex<Vec<String>>, Option<SkillsCliUpdateInventory>);
impl Source for Fixture {
    fn call(&self, _job: String, request: Request) -> CoreFuture<Reply> {
        let mut calls = self.0.lock().unwrap();
        let reply = match request {
            Request::Load => {
                calls.push("list".into());
                let mut snapshot:SkillsCliGlobalSnapshot=serde_json::from_value(serde_json::json!({"canonicalRoot":"root","lockPath":"lock","skills":[{
                    "name":"alpha","installKind":"canonical","agents":[],"source":"org/repo","sourceTypeBucket":"github","canonicalPath":"/root/alpha",
                    "placements":[{"agentId":"cursor","displayName":"Cursor","state":"missing","targetPath":"test"}]
                },{
                    "name":"stale","installKind":"missing","agents":[],"source":"org/repo","sourceTypeBucket":"github",
                    "placements":[{"agentId":"cursor","displayName":"Cursor","state":"unavailable","targetPath":"test","reasonCode":"canonical_missing"}]
                },{
                    "name":"offline","installKind":"canonical","agents":[],"source":"org/repo","sourceTypeBucket":"github",
                    "placements":[{"agentId":"cursor","displayName":"Cursor","state":"unavailable","targetPath":"test","reasonCode":"platform_disabled"}]
                }]})).unwrap();
                if let Some(cache) = &self.1 {
                    for row in cache.skills.iter().skip(1) {
                        let mut skill = snapshot.skills[0].clone();
                        skill.name = row.skill_name.clone();
                        snapshot.skills.push(skill);
                    }
                }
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
                    self.1
                        .clone()
                        .ok_or_else(|| IpcError::new("internal.unexpected", "Unavailable", true)),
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
                            // More copies than fit side by side in the panel.
                            retained_direct_copies: (0..8)
                                .filter(|_| skill_name == "stale")
                                .map(|n| SkillsCliRemovePlacementSummary {
                                    agent_id: format!("agent-{n}"),
                                    display_name: format!("Platform {n}"),
                                })
                                .collect(),
                            skill_name,
                            confirmable: true,
                            owned_canonical: true,
                            managed_placements: vec![],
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
            Request::Check => {
                calls.push("check".into());
                Reply::Updated(updates("update_available"))
            }
            Request::Apply(repo, selections) => {
                assert_eq!(selections.len(), 1);
                let pin = &selections[0];
                calls.push(format!(
                    "apply:{repo}:{}:{}:{}",
                    pin.skill_name, pin.expected_pending_revision, pin.expected_pending_digest
                ));
                Reply::Changed(vec![pin.skill_name.clone()])
            }
            Request::Verify(names) => {
                calls.push(format!("verify:{}", names.join(",")));
                Reply::Updated(updates("baseline_required"))
            }
            Request::Recover(operation) => {
                calls.push(format!("recover:{operation}"));
                Reply::Changed(vec![])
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
    let surface = bounds(cx, "modal-surface");
    let (first, last) = (bounds(cx, "cli-kept-0-0"), bounds(cx, "cli-kept-0-7"));
    assert!(
        last.top() == first.top() && last.right() < surface.right(),
        "kept copies share one line inside {surface:?}: {first:?} to {last:?}"
    );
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
    wait(cx, "cli-document");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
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

fn updates(status: &str) -> SkillsCliUpdateInventory {
    SkillsCliUpdateInventory {
        skills:vec![serde_json::from_value(serde_json::json!({
            "skillName":"alpha","repositoryKey":"org/repo","skillPath":"alpha",
            "status":status,"pendingRevisionSha":"rev2","pendingUpstreamDigest":"digest",
            "installedRevisionSha":"rev1","observedRevisionSha":"rev2",
            "isStale":false,"blockers":[],"changeSummary":["SKILL.md"],"argvPreview":["refresh","alpha"]
        })).unwrap()],
        repositories:vec![],
        pending_recovery:None,
        last_success_at:None,
        capability:updates::update_capability_plan(),
    }
}

#[gpui::test]
fn review_pins_after_a_failed_cache_read(cx: &mut TestAppContext) {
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
    tap(cx, "cli-updates");
    wait(cx, "cli-update-error");
    tap(cx, "cli-update-check");
    wait(cx, "cli-update-preview");
    assert_eq!(*fixture.0.lock().unwrap(), ["list", "check"]);
    tap(cx, "cli-update-apply");
    wait(cx, "skills-cli-ready");
    assert_eq!(
        *fixture.0.lock().unwrap(),
        ["list", "check", "apply:org/repo:alpha:rev2:digest", "list"]
    );
}

#[gpui::test]
fn baseline_needs_explicit_overwrite_even_after_verify(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Arc::new(Fixture(
        Mutex::default(),
        Some(updates("baseline_required")),
    ));
    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::SkillsCli,
            skills_cli: Some(fixture.clone()),
            ..Default::default()
        },
    );
    wait(cx, "skills-cli-ready");
    tap(cx, "skill-card-select-alpha");
    tap(cx, "cli-batch-update");
    tap(cx, "cli-update-apply");
    tap(cx, "cli-verify");
    wait(cx, "cli-overwrite-warning");
    wait(cx, "skills-cli-ready");
    assert_eq!(*fixture.0.lock().unwrap(), ["list", "verify:alpha"]);
    tap(cx, "cli-reinstall");
    wait(cx, "skills-cli-ready");
    assert_eq!(
        *fixture.0.lock().unwrap(),
        [
            "list",
            "verify:alpha",
            "apply:org/repo:alpha:rev2:digest",
            "list"
        ]
    );
    assert!(modal_ids(cx).is_empty());
}

#[derive(Default)]
struct SlowCheck {
    inner: Fixture,
    job: Mutex<Option<(String, tokio::sync::oneshot::Sender<()>)>>,
}

impl Source for SlowCheck {
    fn call(&self, job: String, request: Request) -> CoreFuture<Reply> {
        match request {
            Request::Check => {
                let (send, recv) = tokio::sync::oneshot::channel();
                *self.job.lock().unwrap() = Some((job, send));
                Box::pin(async move {
                    recv.await.unwrap();
                    Err(IpcError::new("skills_cli.cancelled", "Cancelled", false))
                })
            }
            Request::Cancel => {
                let (id, send) = self.job.lock().unwrap().take().unwrap();
                assert_eq!(job, id);
                send.send(()).unwrap();
                Box::pin(async { Ok(Reply::Cancelled) })
            }
            other => self.inner.call(job, other),
        }
    }
}

#[gpui::test]
fn checking_locks_the_drawer_until_cancellation(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Arc::new(SlowCheck::default());
    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::SkillsCli,
            skills_cli: Some(fixture.clone()),
            ..Default::default()
        },
    );
    wait(cx, "skills-cli-ready");
    tap(cx, "cli-updates");
    tap(cx, "cli-update-check");
    press(cx, "escape");
    tap(cx, "cli-update-cancel");
    wait(cx, "skills-cli-ready");
    assert_eq!(*fixture.inner.0.lock().unwrap(), ["list", "list"]);
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

#[gpui::test]
fn pending_recovery_blocks_apply_from_detail(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let mut inventory = updates("update_available");
    inventory.pending_recovery = Some(updates::SkillsCliPendingRecovery {
        operation_id: "pending-id".into(),
        phase: "failed".into(),
        last_error_code: None,
    });
    let fixture = Arc::new(Fixture(Mutex::default(), Some(inventory)));
    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::SkillsCli,
            skills_cli: Some(fixture.clone()),
            ..Default::default()
        },
    );
    wait(cx, "skills-cli-ready");
    tap(cx, "skill-card-alpha");
    wait(cx, "cli-document");
    tap(cx, "cli-detail-update");
    tap(cx, "cli-update-apply");
    tap(cx, "cli-recover");
    wait(cx, "skills-cli-ready");
    assert_eq!(
        *fixture.0.lock().unwrap(),
        ["list", "doc:alpha", "recover:pending-id", "list"]
    );
}

#[gpui::test]
fn long_review_keeps_the_confirm_action_reachable(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let mut inventory = updates("update_available");
    for n in 0..150 {
        let mut row = inventory.skills[0].clone();
        row.skill_name = format!("current-{n}");
        row.status = SkillsCliUpdateStatus::Current;
        row.pending_revision_sha = None;
        inventory.skills.push(row);
    }
    let fixture = Arc::new(Fixture(Mutex::default(), Some(inventory)));
    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::SkillsCli,
            skills_cli: Some(fixture.clone()),
            ..Default::default()
        },
    );
    wait(cx, "skills-cli-ready");
    tap(cx, "cli-updates");
    tap(cx, "cli-update-apply");
    wait(cx, "skills-cli-ready");
    assert_eq!(
        *fixture.0.lock().unwrap(),
        ["list", "apply:org/repo:alpha:rev2:digest", "list"]
    );
}

#[gpui::test]
fn census_keeps_zero_platforms_and_ownership_information(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::SkillsCli,
            skills_cli: Some(Arc::new(Fixture::default())),
            ..Default::default()
        },
    );
    wait(cx, "skills-cli-ready");
    tap(cx, "cli-census");
    wait(cx, "cli-lock-path");
    wait(cx, "cli-source-stats");
    wait(cx, "cli-platform-stats");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

#[gpui::test]
fn repository_group_toggles_and_reviews_only_its_members(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Arc::new(Fixture(Mutex::default(), Some(updates("update_available"))));
    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::SkillsCli,
            skills_cli: Some(fixture.clone()),
            ..Default::default()
        },
    );
    wait(cx, "skills-cli-ready");
    tap(cx, "cli-group");
    press(cx, "down enter");
    tap(cx, "skill-group-select-0");
    wait(cx, "skill-card-bar-alpha");
    wait(cx, "skill-card-bar-stale");
    tap(cx, "skill-group-select-0");
    assert!(cx.debug_bounds("skills-cli-batch").is_none());
    tap(cx, "skill-group-update-0");
    wait(cx, "cli-update-preview");
    tap(cx, "cli-update-apply");
    wait(cx, "skills-cli-ready");
    assert_eq!(
        *fixture.0.lock().unwrap(),
        ["list", "apply:org/repo:alpha:rev2:digest", "list"]
    );
}
