//! Rules interactions exercise the real shell and editor against a synthetic file boundary.
mod support;

use gpui::{TestAppContext, VisualTestContext};
use skillport_core::{ipc_error::IpcError, services::rules::*};
use skillport_desktop::{
    models::{core_future::CoreFuture, rules::*},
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
    panic!("missing {tag}, dialogs {:?}", modal_ids(cx));
}
fn tap(cx: &mut VisualTestContext, tag: &'static str) {
    wait(cx, tag);
    let p = cx.debug_bounds(tag).unwrap().center();
    click(cx, p.x, p.y);
}

#[derive(Default)]
struct Fixture(Mutex<Vec<String>>);
impl Source for Fixture {
    fn call(&self, target: String, c: Command) -> CoreFuture<Reply> {
        assert_eq!(target, "local");
        let reply = match c {
            Command::List => Reply::List(RulesSnapshot {
                root_path: "/fixture".into(),
                targets: vec![],
                recovery_operations: vec![RuleRecoveryOperation {
                    operation_id: "id".into(),
                    name: "blocked.md".into(),
                    kind: RuleOperationKind::Delete,
                    phase: "prepared".into(),
                    tool: None,
                    backup_path: Some("/backups".into()),
                }],
                rules: ["a.md", "b.md"]
                    .into_iter()
                    .map(|name| RuleSummary {
                        name: name.into(),
                        title: name.into(),
                        description: String::new(),
                        revision: "1".into(),
                        bytes: 8,
                        compatibility: RuleCompatibility::Supported,
                        targets: vec![],
                    })
                    .collect(),
            }),
            Command::Read(name) => Reply::Read(RuleDetail {
                name: name.clone(),
                title: name,
                description: "Review".into(),
                revision: "1".into(),
                bytes: 8,
                compatibility: RuleCompatibility::Supported,
                targets: vec![
                    RuleTargetStatus {
                        tool: RuleTool::ClaudeCode,
                        path: "/claude/a.md".into(),
                        state: RuleTargetState::NativeEquivalent,
                        fingerprint: Some("fp".into()),
                        error_code: None,
                    },
                    RuleTargetStatus {
                        tool: RuleTool::Omp,
                        path: "/omp/a.md".into(),
                        state: RuleTargetState::Absent,
                        fingerprint: None,
                        error_code: None,
                    },
                ],
                body: "Use verbs".into(),
                source: "---\nalwaysApply: true\n---\nUse verbs".into(),
            }),
            Command::Save {
                name,
                revision,
                body,
            } => {
                self.0
                    .lock()
                    .unwrap()
                    .push(format!("save {name} {revision} {body}"));
                return Box::pin(async {
                    Err(IpcError::new("rules.revision_conflict", "Changed", false))
                });
            }
            Command::Preview => Reply::Preview(RulesImportPreview {
                entries: vec![RuleImportPreviewEntry {
                    name: "new.md".into(),
                    status: RuleImportStatus::New,
                    description: String::new(),
                    error_code: None,
                    source_fingerprints: vec![RuleSourceFingerprint {
                        tool: RuleTool::ClaudeCode,
                        fingerprint: "new".into(),
                    }],
                }],
            }),
            Command::Import(rows) => {
                self.0
                    .lock()
                    .unwrap()
                    .push(format!("import {}", rows[0].name));
                Reply::Imported(RulesImportResult {
                    operation_id: "done".into(),
                    entries: vec![RuleImportResultEntry {
                        name: "new.md".into(),
                        status: RuleImportStatus::Imported,
                        error_code: None,
                    }],
                })
            }
            Command::Toggle {
                tool, fingerprint, ..
            } => {
                self.0.lock().unwrap().push(format!(
                    "{} {}",
                    tool.id(),
                    fingerprint.unwrap_or_default()
                ));
                return Box::pin(async {
                    Err(IpcError::new("rules.target_conflict", "Changed", false))
                });
            }
            Command::Recover(id) => {
                self.0.lock().unwrap().push(format!("recover {id}"));
                return Box::pin(async {
                    Err(IpcError::new("rules.recovery_blocked", "Blocked", false))
                });
            }
            Command::Create { name, body, .. } => {
                self.0.lock().unwrap().push(format!("create {name} {body}"));
                Reply::Created(RuleDetail {
                    name: name.clone(),
                    title: name,
                    description: String::new(),
                    body,
                    source: String::new(),
                    bytes: 8,
                    revision: "1".into(),
                    compatibility: RuleCompatibility::Supported,
                    targets: vec![],
                })
            }
            Command::Delete { name, revision } => {
                self.0
                    .lock()
                    .unwrap()
                    .push(format!("delete {name} {revision}"));
                Reply::Deleted
            }
        };
        Box::pin(async move { Ok(reply) })
    }
}

#[gpui::test]
fn keyboard_save_conflict_retains_dirty_decision_and_body(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Arc::new(Fixture::default());
    let (_shell, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Rules,
            rules: Some(fixture.clone()),
            ..Default::default()
        },
    );
    tap(cx, "rules-editor");
    press(cx, "secondary-a");
    cx.simulate_input("x");
    wait(cx, "rules-dirty");
    press(cx, "ctrl-s");
    wait(cx, "rules-error");
    assert_eq!(fixture.0.lock().unwrap().as_slice(), ["save a.md 1 x"]);
    tap(cx, "rules-row-1");
    tap(cx, "rules-save-switch");
    wait(cx, "rules-confirm-error");
    assert_eq!(fixture.0.lock().unwrap().last().unwrap(), "save a.md 1 x");
    tap(cx, "rules-discard");
    wait(cx, "rules-editor");
    assert!(modal_ids(cx).is_empty());
    assert!(cx.debug_bounds("rules-dirty").is_none());
}

#[gpui::test]
fn edits_can_still_be_undone_after_a_save_attempt(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Arc::new(Fixture::default());
    let (_shell, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Rules,
            rules: Some(fixture.clone()),
            ..Default::default()
        },
    );
    tap(cx, "rules-editor");
    press(cx, "secondary-a");
    cx.simulate_input("x");
    wait(cx, "rules-dirty");
    press(cx, "ctrl-s");
    wait(cx, "rules-error");
    // An editor that turns read-only loses its history, so saving must not
    // make it read-only for a moment.
    press(cx, "secondary-z");
    redraw(cx);
    assert!(cx.debug_bounds("rules-dirty").is_none());
}

#[gpui::test]
fn import_does_not_enable_tools_and_blocked_takeover_and_recovery_remain_open(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    let fixture = Arc::new(Fixture::default());
    let (_shell, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Rules,
            rules: Some(fixture.clone()),
            ..Default::default()
        },
    );
    wait(cx, "rules-editor");
    tap(cx, "rules-import");
    tap(cx, "rules-import-selected");
    wait(cx, "rules-results");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    wait(cx, "rules-editor");
    tap(cx, "rules-claude");
    assert_eq!(fixture.0.lock().unwrap().as_slice(), ["import new.md"]);
    tap(cx, "rules-takeover");
    wait(cx, "rules-confirm-error");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    tap(cx, "rules-refresh");
    wait(cx, "rules-clean");
    tap(cx, "rules-recovery");
    tap(cx, "rules-recover-confirm");
    wait(cx, "rules-confirm-error");
    assert_eq!(
        fixture.0.lock().unwrap().as_slice(),
        ["import new.md", "claude-code fp", "recover id"]
    );
}

#[gpui::test]
fn author_checks_markdown_and_saved_source_before_confirmed_deletion(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Arc::new(Fixture::default());
    let (_shell, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Rules,
            rules: Some(fixture.clone()),
            ..Default::default()
        },
    );
    wait(cx, "rules-editor");
    tap(cx, "rules-new");
    tap(cx, "rules-new-name");
    cx.simulate_input("a.md");
    tap(cx, "rules-new-body");
    cx.simulate_input("Example");
    tap(cx, "rules-create");
    wait(cx, "rules-editor");
    assert_eq!(
        fixture.0.lock().unwrap().as_slice(),
        ["create a.md Example"]
    );
    tap(cx, "rules-search");
    cx.simulate_input("b.md");
    wait(cx, "rules-row-1");
    assert!(cx.debug_bounds("rules-row-0").is_none());
    let before = cx.debug_bounds("rules-search").unwrap().size.width;
    tap(cx, "rules-split");
    press(cx, "right");
    assert!(cx.debug_bounds("rules-search").unwrap().size.width > before);
    tap(cx, "rules-views");
    wait(cx, "rules-preview");
    press(cx, "end");
    wait(cx, "rules-source");
    tap(cx, "rules-delete");
    assert_eq!(fixture.0.lock().unwrap().len(), 1);
    tap(cx, "rules-confirm-delete");
    wait(cx, "rules-editor");
    assert_eq!(fixture.0.lock().unwrap().last().unwrap(), "delete a.md 1");
}

#[gpui::test]
fn hidden_route_target_round_trip_masks_editor_and_restores_local_draft(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let fixture = Arc::new(Fixture::default());
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Rules,
            rules: Some(fixture.clone()),
            ..Default::default()
        },
    );
    tap(cx, "rules-editor");
    press(cx, "secondary-a");
    cx.simulate_input("draft");
    wait(cx, "rules-dirty");
    h.view
        .update(cx, |v, cx| v.navigate(Route::Collections, cx));
    redraw(cx);
    h.target.update(cx, |m, cx| m.switch("wsl-ubuntu", cx));
    support::shell::settle(cx, |cx| {
        h.target.read(cx).state().active().id == "wsl-ubuntu"
    });
    h.view.update(cx, |v, cx| v.navigate(Route::Rules, cx));
    redraw(cx);
    assert!(cx.debug_bounds("rules-editor").is_none());
    assert!(cx.debug_bounds("rules-import").is_none());
    h.target.update(cx, |m, cx| m.switch("local", cx));
    wait(cx, "rules-dirty");
    tap(cx, "rules-editor");
    press(cx, "ctrl-s");
    wait(cx, "rules-error");
    assert_eq!(fixture.0.lock().unwrap().as_slice(), ["save a.md 1 draft"]);
}
