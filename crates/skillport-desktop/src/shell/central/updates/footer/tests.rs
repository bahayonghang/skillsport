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
}
