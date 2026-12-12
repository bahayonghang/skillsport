use super::state::*;
use skillport_core::services::rules::*;

fn detail(name: &str, revision: &str) -> RuleDetail {
    RuleDetail {
        name: name.into(),
        title: if name == "a.md" { "Writing" } else { "Safety" }.into(),
        description: String::new(),
        bytes: 8,
        revision: revision.into(),
        compatibility: RuleCompatibility::Supported,
        targets: vec![],
        body: "Use verbs".into(),
        source: "---\nalwaysApply: true\n---\nUse verbs".into(),
    }
}

fn library() -> RulesSnapshot {
    RulesSnapshot {
        root_path: "/fixture".into(),
        targets: vec![],
        recovery_operations: vec![],
        rules: ["a.md", "b.md"]
            .into_iter()
            .map(|name| RuleSummary {
                name: name.into(),
                title: if name == "a.md" { "Writing" } else { "Safety" }.into(),
                description: String::new(),
                bytes: 8,
                revision: "one".into(),
                compatibility: RuleCompatibility::Supported,
                targets: vec![],
            })
            .collect(),
    }
}

#[test]
fn local_search_preserves_selection_and_only_the_latest_read_applies() {
    let mut s = State::default();
    assert!(s.set_target(Some("ssh")).is_none());
    let load = s.set_target(Some("local")).unwrap();
    let a = s.finish(load, Ok(Reply::List(library()))).unwrap();
    let b = s.select("b.md").unwrap();
    s.finish(b, Ok(Reply::Read(detail("b.md", "two"))));
    s.finish(a, Ok(Reply::Read(detail("a.md", "one"))));
    assert_eq!(s.matches("writ"), [0]);
    assert_eq!(s.matches("B.MD"), [1]);
    assert_eq!(s.detail.as_ref().unwrap().name, "b.md");
    s.set_target(None);
    assert!(s.detail.is_none());
    assert!(s.select("a.md").is_none());
}

fn loaded() -> State {
    let mut s = State::default();
    let load = s.set_target(Some("local")).unwrap();
    let a = s.finish(load, Ok(Reply::List(library()))).unwrap();
    s.finish(a, Ok(Reply::Read(detail("a.md", "one"))));
    s
}

#[test]
fn local_round_trip_keeps_an_unsaved_revision_and_blocks_a_failed_switch() {
    let mut s = loaded();
    s.edit("draft".into());
    assert!(s.select("b.md").is_none());
    let old = s.save(Some("b.md".into())).unwrap();
    s.set_target(None);
    let reload = s.set_target(Some("local")).unwrap();
    let read = s.finish(reload, Ok(Reply::List(library()))).unwrap();
    s.finish(read, Ok(Reply::Read(detail("a.md", "external"))));
    s.finish(old, Ok(Reply::Saved(detail("a.md", "old-write"))));
    assert!(s.disk_changed());
    let save = s.save(Some("b.md".into())).unwrap();
    assert!(
        matches!(&save.command,Command::Save{name,revision,body} if name=="a.md" && revision=="one" && body=="draft")
    );
    assert!(s
        .finish(save, Err("rules.revision_conflict".into()))
        .is_none());
    assert_eq!(s.body(), Some("draft"));
    assert_eq!(s.detail.unwrap().name, "a.md");
    assert_eq!(s.error.as_deref(), Some("rules.revision_conflict"));
}

#[test]
fn saved_detail_updates_list_but_new_edits_prevent_switching() {
    let mut s = loaded();
    s.edit("first".into());
    let save = s.save(Some("b.md".into())).unwrap();
    s.edit("next".into());
    let mut saved = detail("a.md", "two");
    saved.body = "first".into();
    saved.title = "First".into();
    s.finish(save, Ok(Reply::Saved(saved)));
    assert_eq!(s.matches("First"), [0]);
    assert_eq!(s.body(), Some("next"));
    assert!(!s.disk_changed());
    let retry = s.save(Some("b.md".into())).unwrap();
    assert!(matches!(&retry.command,Command::Save{revision,..} if revision=="two"));
    let read = s
        .finish(retry, Ok(Reply::Saved(detail("a.md", "three"))))
        .unwrap();
    assert!(matches!(read.command,Command::Read(name) if name=="b.md"));
}

#[test]
fn takeover_requires_current_fingerprint_and_never_offers_conflicts() {
    let mut s = loaded();
    let tool = RuleTool::ClaudeCode;
    let mut d = detail("a.md", "one");
    d.targets.push(RuleTargetStatus {
        tool,
        path: "/c".into(),
        state: RuleTargetState::NativeEquivalent,
        fingerprint: Some("reviewed".into()),
        error_code: None,
    });
    d.targets.push(RuleTargetStatus {
        tool: RuleTool::Omp,
        path: "/o".into(),
        state: RuleTargetState::Conflict,
        fingerprint: None,
        error_code: None,
    });
    let read = s.select("a.md").unwrap();
    s.finish(read, Ok(Reply::Read(d)));
    assert!(s.toggle(tool, None).is_none());
    assert!(s.toggle(tool, Some("stale")).is_none());
    assert!(s.toggle(RuleTool::Omp, None).is_none());
    let takeover = s.toggle(tool, Some("reviewed")).unwrap();
    assert!(
        matches!(&takeover.command,Command::Toggle{fingerprint:Some(value),enabled:true,..} if value=="reviewed")
    );
    s.finish(takeover, Err("rules.target_conflict".into()));
    assert!(!s.pending.busy());
    assert!(s.reload_required);
}

#[test]
fn import_filters_conflicts_forwards_all_fingerprints_and_does_not_replay_after_refresh_failure() {
    let mut s = loaded();
    let preview = s.preview().unwrap();
    let entries = [
        RuleImportStatus::New,
        RuleImportStatus::Same,
        RuleImportStatus::Conflict,
    ]
    .into_iter()
    .enumerate()
    .map(|(i, status)| RuleImportPreviewEntry {
        name: format!("{i}.md"),
        status,
        description: String::new(),
        error_code: None,
        source_fingerprints: RuleTool::ALL
            .into_iter()
            .map(|tool| RuleSourceFingerprint {
                tool,
                fingerprint: tool.id().into(),
            })
            .collect(),
    })
    .collect();
    s.finish(preview, Ok(Reply::Preview(RulesImportPreview { entries })));
    assert_eq!(s.chosen.iter().copied().collect::<Vec<_>>(), [0]);
    s.chosen.extend([1, 2]);
    let import = s.import().unwrap();
    let Command::Import(rows) = &import.command else {
        panic!()
    };
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].source_fingerprints[1].fingerprint, "omp");
    let refresh = s
        .finish(
            import,
            Ok(Reply::Imported(RulesImportResult {
                entries: vec![],
                operation_id: "id".into(),
            })),
        )
        .unwrap();
    s.finish(refresh, Err("rules.io".into()));
    assert!(s.reload_required);
    assert!(s.import().is_none());
    assert!(s.import_result.is_some());
}

#[test]
fn create_then_confirm_delete_by_revision_and_preserve_blocked_recovery() {
    let mut s = loaded();
    let create = s
        .create("new.md".into(), "purpose".into(), "text".into())
        .unwrap();
    let refresh = s
        .finish(create, Ok(Reply::Created(detail("new.md", "new"))))
        .unwrap();
    let mut list = library();
    list.rules[0].name = "new.md".into();
    let a = s.finish(refresh, Ok(Reply::List(list))).unwrap();
    s.finish(a, Ok(Reply::Read(detail("new.md", "new"))));
    let delete = s.delete().unwrap();
    assert!(
        matches!(&delete.command, Command::Delete{name,revision} if name=="new.md"&&revision=="new")
    );
    let refresh = s.finish(delete, Ok(Reply::Deleted)).unwrap();
    let mut list = library();
    list.recovery_operations.push(RuleRecoveryOperation {
        name: "a.md".into(),
        operation_id: "safe".into(),
        phase: String::new(),
        tool: None,
        kind: RuleOperationKind::Delete,
        backup_path: Some("/backup".into()),
    });
    s.finish(refresh, Ok(Reply::List(list)));
    assert!(s.recover("not-listed").is_none());
    let recover = s.recover("safe").unwrap();
    s.finish(recover, Err("rules.recovery_blocked".into()));
    assert_eq!(
        s.snapshot.unwrap().recovery_operations[0]
            .backup_path
            .as_deref(),
        Some("/backup")
    );
}

#[test]
fn undo_to_baseline_does_not_hide_a_subsequent_disk_change() {
    let mut s = loaded();
    s.edit("test".into());
    s.edit("Use verbs".into());
    let reload = s.load().unwrap();
    let read = s.finish(reload, Ok(Reply::List(library()))).unwrap();
    let mut file = detail("a.md", "new");
    file.body = "new content".into();
    s.finish(read, Ok(Reply::Read(file)));
    assert_eq!(s.body(), Some("new content"));
}

#[test]
fn a_failed_detail_refresh_after_a_commit_still_requires_reload() {
    let mut s = loaded();
    let delete = s.delete().unwrap();
    let refresh = s.finish(delete, Ok(Reply::Deleted)).unwrap();
    let read = s.finish(refresh, Ok(Reply::List(library()))).unwrap();
    s.finish(read, Err("rules.io".into()));
    assert!(s.reload_required);
    assert!(s.preview().is_none());
    let retry = s.load().unwrap();
    let read = s.finish(retry, Ok(Reply::List(library()))).unwrap();
    s.finish(read, Ok(Reply::Read(detail("a.md", "r3"))));
    assert!(!s.reload_required);
}
