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
fn frame_follows_the_phase_and_the_longest_visible_list() {
    use Frame::{Compact, Workbench};
    let idle = FooterState::default();
    let loaded = FooterState {
        has_review_and_draft: true,
        active_tab_len: 1,
        ..idle
    };
    let check = FooterState {
        check: true,
        ..idle
    };
    let busy = |state: FooterState| FooterState {
        busy: true,
        ..state
    };
    let by_length = |state: FooterState, label: &str| {
        for last in [Compact, Workbench] {
            for (rows, frame) in [(0, Compact), (1, Compact), (3, Compact), (4, Workbench)] {
                assert_eq!(
                    resolve_frame(state, None, rows, last),
                    frame,
                    "{label}: {rows} rows after {last:?}"
                );
            }
        }
    };

    for last in [Compact, Workbench] {
        assert_eq!(resolve_frame(check, None, 0, last), Compact, "check form");
        for state in [busy(check), busy(loaded), busy(idle)] {
            for pending in [Pending::Check, Pending::Write] {
                assert_eq!(
                    resolve_frame(state, Some(pending), 9, last),
                    Compact,
                    "{pending:?} progress"
                );
            }
            // A changed scope clears the review before it loads, so the state of a
            // reload equals the first load and only the last frame tells them apart.
            assert_eq!(
                resolve_frame(state, Some(Pending::Preview), 0, last),
                last,
                "loading or preparing a preview"
            );
        }
        let summary = FooterState {
            terminal_summary: true,
            confirm: true,
            ..loaded
        };
        assert_eq!(
            resolve_frame(summary, None, 9, last),
            Compact,
            "result summary"
        );
        assert_eq!(resolve_frame(idle, None, 0, last), Compact, "failed load");
    }

    // A failed check that kept its inventory is this same state again.
    by_length(loaded, "inventory");
    by_length(
        FooterState {
            confirm: true,
            ..loaded
        },
        "confirmation",
    );
    by_length(
        FooterState {
            has_reset: true,
            ..loaded
        },
        "reset preview",
    );
    for pane in [
        Pane::Apply,
        Pane::Force,
        Pane::Mirror,
        Pane::Cleanup,
        Pane::Clear,
        Pane::Edit(0),
    ] {
        by_length(FooterState { pane, ..loaded }, &format!("{pane:?} pane"));
    }

    assert_eq!(Compact.height(), size::UPDATE_DIALOG_COMPACT_H);
    assert_eq!(Workbench.height(), size::UPDATE_DIALOG_MAX_H);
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
        assert_eq!(Pending::of(&command), Pending::Preview);
    }
    for command in [
        Command::Refresh,
        Command::Retry(Vec::new(), None),
        Command::Repository(Vec::new()),
    ] {
        assert_eq!(Pending::of(&command), Pending::Check);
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
        assert_eq!(Pending::of(&command), Pending::Write);
    }
}

#[test]
fn footer_state_derivation_follows_runtime_precedence_and_primary_budget() {
    let loaded = FooterState {
        has_review_and_draft: true,
        active_tab_len: 2,
        ..Default::default()
    };
    assert_eq!(
        resolve_footer_kind(FooterState {
            busy: true,
            has_active_update_job: true,
            has_reset: true,
            check: true,
            confirm: true,
            ..loaded
        }),
        FooterKind::Progress
    );
    assert_eq!(
        resolve_footer_kind(FooterState {
            busy: true,
            has_reset: true,
            check: true,
            confirm: true,
            ..loaded
        }),
        FooterKind::Hidden
    );
    // A running check replaces the actions of the phase it started from; a write
    // job keeps its own footer.
    for (has_active_update_job, kind) in
        [(false, FooterKind::Checking), (true, FooterKind::Progress)]
    {
        assert_eq!(
            resolve_footer_kind(FooterState {
                busy: true,
                has_active_check: true,
                has_active_update_job,
                check: true,
                ..loaded
            }),
            kind
        );
    }
    assert_eq!(
        resolve_footer_kind(FooterState {
            has_reset: true,
            check: true,
            confirm: true,
            ..loaded
        }),
        FooterKind::Reset
    );
    assert_eq!(
        resolve_footer_kind(FooterState {
            check: true,
            confirm: true,
            ..loaded
        }),
        FooterKind::Check
    );
    assert_eq!(
        resolve_footer_kind(FooterState {
            terminal_summary: true,
            confirm: true,
            ..loaded
        }),
        FooterKind::Hidden
    );
    assert_eq!(
        resolve_footer_kind(FooterState {
            confirm: true,
            active_tab_len: 0,
            ..loaded
        }),
        FooterKind::Hidden
    );
    assert_eq!(
        resolve_footer_kind(FooterState {
            confirm: true,
            ..loaded
        }),
        FooterKind::Confirm
    );
    assert_eq!(
        resolve_footer_kind(FooterState {
            pane: Pane::Edit(0),
            ..loaded
        }),
        FooterKind::Edit
    );
    assert_eq!(
        resolve_footer_kind(FooterState {
            pane: Pane::Apply,
            ..loaded
        }),
        FooterKind::Approval
    );
    assert_eq!(resolve_footer_kind(loaded), FooterKind::Inventory);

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
