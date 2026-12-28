use super::*;
use skillport_core::services::central_updates::inventory::SkillRefreshMode;

#[test]
fn clear_inventory_is_only_visible_for_regular_inventory() {
    let regular_opener = Opener::default();
    let regular_scope =
        regular_opener.request(SkillRefreshScopeKind::All, SkillRefreshMode::Regular);
    let regular_review = Review::empty();
    assert!(can_clear_inventory(
        &regular_opener,
        &regular_scope,
        &regular_review
    ));

    let platform_opener = Opener {
        agents: vec!["claude-code".into()],
        ..Default::default()
    };
    let platform_scope =
        platform_opener.request(SkillRefreshScopeKind::Platform, SkillRefreshMode::Sync);
    assert!(!can_clear_inventory(
        &platform_opener,
        &platform_scope,
        &regular_review
    ));
    assert!(!can_clear_inventory(
        &regular_opener,
        &platform_scope,
        &regular_review
    ));

    let mut repo_review = Review::empty();
    repo_review.repository = true;
    assert!(!can_clear_inventory(
        &regular_opener,
        &regular_scope,
        &repo_review
    ));
}

#[test]
fn approval_primary_kind_preserves_destructive_vs_primary_contract() {
    let mut review = Review::empty();
    review.data.updatable.push(
        serde_json::from_value(serde_json::json!({
            "state": {
                "skill_id": "alpha",
                "source_type": "manual",
                "status": "update_available"
            }
        }))
        .unwrap(),
    );
    review.data.remote_missing.push(
        serde_json::from_value(serde_json::json!({
            "state": {
                "skill_id": "gone",
                "source_type": "manual",
                "status": "remote_missing"
            }
        }))
        .unwrap(),
    );
    review.previews.insert(
        "gone".into(),
        serde_json::from_value(serde_json::json!({
            "skill_id": "gone",
            "skill_name": "Gone",
            "central_path": "/tmp/gone",
            "auto_removed_agent_ids": [],
            "copy_installations": []
        }))
        .unwrap(),
    );
    let mut draft = Draft::new(&review, None, true);

    // Non-destructive updates only -> Primary
    assert_eq!(
        approval_primary_kind(Pane::Apply, &review, &draft),
        PrimaryKind::Primary
    );
    // Destructive approval panes always stay Destructive
    for pane in [Pane::Clear, Pane::Cleanup, Pane::Force, Pane::Mirror] {
        assert_eq!(
            approval_primary_kind(pane, &review, &draft),
            PrimaryKind::Destructive
        );
    }
    // Selecting a missing skill for deletion upgrades Apply to Destructive
    draft.delete.insert("gone".into());
    assert_eq!(
        approval_primary_kind(Pane::Apply, &review, &draft),
        PrimaryKind::Destructive
    );
    // Read-only source details / Edit has no primary decision
    assert_eq!(
        approval_primary_kind(Pane::Edit(0), &review, &draft),
        PrimaryKind::None
    );
}

#[test]
fn frame_follows_the_phase_and_the_opening_list() {
    use size::{UPDATE_DIALOG_COMPACT_H as COMPACT, UPDATE_DIALOG_MAX_H as WORKBENCH};
    let idle = Runtime::default();
    let loaded = Runtime {
        review_rows: Some(9),
        ..idle
    };
    let check = Runtime {
        check: true,
        ..idle
    };
    for last in [COMPACT, WORKBENCH] {
        assert_eq!(check.phase().height(last), COMPACT, "check form");
        assert_eq!(idle.phase().height(last), COMPACT, "failed load");
        for state in [check, loaded, idle] {
            for (pending, expected) in [
                (Pending::Check, WORKBENCH),
                (Pending::Write, WORKBENCH),
                (Pending::Preview, last),
            ] {
                let phase = Runtime {
                    pending: Some(pending),
                    ..state
                }
                .phase();
                assert_eq!(phase.height(last), expected, "{pending:?} progress");
            }
        }
        let summary = Runtime {
            terminal_summary: true,
            confirm: true,
            ..loaded
        };
        assert_eq!(summary.phase().height(last), COMPACT, "result summary");

        for (rows, expected) in [(0, COMPACT), (1, COMPACT), (3, COMPACT), (4, WORKBENCH)] {
            let review = Runtime {
                review_rows: Some(rows),
                ..idle
            };
            for state in [
                review,
                Runtime {
                    confirm: true,
                    ..review
                },
                Runtime {
                    reset_rows: Some(rows),
                    ..loaded
                },
            ] {
                let phase = state.phase();
                assert_eq!(phase.height(last), expected, "{phase:?} after {last:?}");
            }
        }
    }
}

#[test]
fn pending_commands_split_into_previews_checks_and_writes() {
    let decisions = || {
        Box::new(
            Draft::new(&Review::empty(), None, true)
                .decisions(&Review::empty(), false)
                .unwrap(),
        )
    };
    for command in [
        Command::Load,
        Command::Confirm(Vec::new()),
        Command::PreviewReset,
        Command::PreviewMirror,
    ] {
        assert_eq!(Pending::from(command.reply()), Pending::Preview);
    }
    for command in [
        Command::Refresh,
        Command::Retry(Vec::new(), None),
        Command::Repository(Vec::new()),
    ] {
        assert_eq!(Pending::from(command.reply()), Pending::Check);
    }
    for command in [
        Command::Apply(decisions()),
        Command::Sync(decisions()),
        Command::Clear,
        Command::Reset {
            skills: Vec::new(),
            agents: Vec::new(),
        },
    ] {
        assert_eq!(Pending::from(command.reply()), Pending::Write);
    }
}

#[test]
fn footer_state_derivation_follows_runtime_precedence_and_primary_budget() {
    let loaded = Runtime {
        review_rows: Some(2),
        ..Default::default()
    };
    let confirm = Runtime {
        confirm: true,
        ..loaded
    };
    let check = Runtime {
        check: true,
        ..confirm
    };
    let reset = Runtime {
        reset_rows: Some(1),
        ..check
    };
    let busy = Runtime {
        pending: Some(Pending::Write),
        ..reset
    };
    let list = FooterState {
        active_tab_len: 2,
        ..Default::default()
    };
    let footer = |state: Runtime| resolve_footer_kind(state.phase(), list);

    assert_eq!(footer(busy), FooterKind::Hidden);
    assert_eq!(footer(reset), FooterKind::Reset);
    assert_eq!(footer(check), FooterKind::Check);
    assert_eq!(
        footer(Runtime {
            terminal_summary: true,
            ..confirm
        }),
        FooterKind::Hidden
    );
    assert_eq!(footer(Runtime::default()), FooterKind::Hidden);
    assert_eq!(
        resolve_footer_kind(confirm.phase(), FooterState::default()),
        FooterKind::Hidden
    );
    assert_eq!(footer(confirm), FooterKind::Confirm);
    assert_eq!(footer(loaded), FooterKind::Inventory);

    for (has_active_update_job, has_active_check, kind) in [
        (true, false, FooterKind::Progress),
        (true, true, FooterKind::Progress),
        (false, true, FooterKind::Checking),
    ] {
        let state = FooterState {
            has_active_update_job,
            has_active_check,
            ..list
        };
        assert_eq!(resolve_footer_kind(busy.phase(), state), kind);
    }
    for (pane, kind) in [
        (Pane::Edit(0), FooterKind::Edit),
        (Pane::Apply, FooterKind::Approval),
        (Pane::Force, FooterKind::Approval),
        (Pane::Mirror, FooterKind::Approval),
        (Pane::Cleanup, FooterKind::Approval),
        (Pane::Clear, FooterKind::Approval),
    ] {
        assert_eq!(
            resolve_footer_kind(loaded.phase(), FooterState { pane, ..list }),
            kind
        );
    }

    for kind in [
        FooterKind::Hidden,
        FooterKind::Progress,
        FooterKind::Checking,
        FooterKind::Reset,
        FooterKind::Check,
        FooterKind::Confirm,
        FooterKind::Edit,
        FooterKind::Approval,
        FooterKind::Inventory,
    ] {
        assert!(kind.max_primary_actions() <= 1);
    }
    assert_eq!(FooterKind::Edit.max_primary_actions(), 0);
    assert_eq!(FooterKind::Progress.max_primary_actions(), 0);
    assert_eq!(FooterKind::Checking.max_primary_actions(), 0);
}
