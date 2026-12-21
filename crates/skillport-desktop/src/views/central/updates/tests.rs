use super::*;
use SkillRefreshMode::Regular;
use SkillRefreshScopeKind::{All, Platform, Skills};
#[test]
fn selecting_shared_duplicate_paths_cannot_expand_to_other_agents_or_plugin_copies() {
    let mut data = inventory();
    data.platform_duplicates[0]
        .writable_paths
        .push("read-only".into());
    data.platform_duplicates[1]
        .writable_paths
        .push("one".into());
    data.deleted_platform_copies[1]
        .writable_paths
        .push("two".into());
    let r = Review::new(data);
    let mut d = Draft::new(&r, None, true);
    d.toggle_cleanup(&r, Tab::Duplicates, 0, "one");
    d.toggle_cleanup(&r, Tab::Duplicates, 0, "read-only");
    d.toggle_cleanup(&r, Tab::Leftovers, 0, "two");
    let plan = d.decisions(&r, false).unwrap();
    assert_eq!(plan.remove_platform_duplicates.len(), 1);
    assert_eq!(plan.remove_platform_duplicates[0].paths, ["one"]);
    assert_eq!(plan.remove_deleted_platform_copies.len(), 1);
    assert_eq!(plan.remove_deleted_platform_copies[0].agent_id, "alpha");
    d.select_cleanup(&r, Tab::Duplicates, true);
    assert_eq!(
        d.decisions(&r, false)
            .unwrap()
            .remove_platform_duplicates
            .len(),
        2
    );
    d.select_cleanup(&r, Tab::Leftovers, false);
    assert!(d
        .decisions(&r, false)
        .unwrap()
        .remove_deleted_platform_copies
        .is_empty());
    assert_eq!(
        d.decisions(&r, true)
            .unwrap()
            .remove_deleted_platform_copies
            .len(),
        2
    );
}
#[test]
fn force_only_overwrites_selected_rows_and_mirrors_explicit_repositories() {
    let mut review = Review::empty();
    review.data.updatable.push(serde_json::from_value(serde_json::json!({"state":{"skill_id":"a","source_type":"manual","status":"update_available"}})).unwrap());
    let mut draft = Draft::new(&review, None, true);
    draft.updates.insert("stale".into());
    let force = draft.force(&review).unwrap();
    assert_eq!(force.skill_ids, ["a"]);
    assert!(force.refresh_copy_installations);
    draft.updates.remove("a");
    assert!(draft.force(&review).is_none());
    let opener = Opener {
        repositories: vec!["one".into()],
        ..Default::default()
    };
    let mut scope = opener.request(Repositories, Sync);
    let mirror = mirror_request(&scope).unwrap();
    assert_eq!(mirror.repository_ids, ["one"]);
    assert!(
        mirror.delete_missing
            && mirror.import_added
            && mirror.overwrite_tracked
            && mirror.remove_copy_installations_for_deleted
    );
    scope.kind = All;
    assert!(mirror_request(&scope).is_none());
    scope.kind = Repositories;
    scope.repository_ids = Some(vec![]);
    assert!(mirror_request(&scope).is_none());
}
#[test]
fn repository_sync_queues_available_updates_before_pending_and_remembered_skips() {
    let json = serde_json::json!({
     "states":[{"skill_id":"old","source_type":"github","status":"update_available"},{"skill_id":"skip","source_type":"github","status":"unsupported"}],
     "remoteAdded":[], "skippedRemoteAdded":[{"repositoryId":"r",
         "repo":{"owner":"demo","repo":"skills","branch":"main","normalizedUrl":"example.invalid"},
         "preview":{"sourcePath":"a/b","skillId":"kit","skillName":"Kit","rootDirectory":"a","skillDirectoryName":"b","downloadUrl":"example.invalid"}}],
     "remoteMissing":[], "repositories":[], "failedRepositories":[{"repositoryId":"r","error":"untrusted details"}]
    });
    let mut r = Review::from_sync(serde_json::from_value(json).unwrap());
    assert_eq!(r.take_update_queue(), ["old"]);
    assert_eq!(r.preferred(), Tab::Skipped);
    assert_eq!(r.skipped[0].source_path, "a/b");
    let mut plan = Draft::new(&r, None, true);
    plan.skipped[0] = Choice::Import;
    let result = plan.decisions(&r, false).unwrap();
    assert_eq!(result.import_additions.len(), 1);
    assert!(result.updates.is_empty());
    assert!(r.data.failed_repositories[0].error.is_empty());
}
#[test]
fn unsupported_is_read_only_and_failed_retries_preserve_their_mode_and_scope() {
    let mut data = inventory();
    data.platform_duplicates.clear();
    data.deleted_platform_copies.clear();
    data.unsupported.push(UnsupportedSkill {
        skill_id: "local".into(),
        reason_code: UnsupportedSkillReasonCode::UnknownSource,
    });
    let mut review = Review::new(data);
    assert_eq!(review.preferred(), Tab::Unsupported);
    let draft = Draft::new(&review, None, true);
    assert_eq!(decision_count(&draft.decisions(&review, false).unwrap()), 0);
    for (id, retry) in [
        ("a", FailedRepositoryRetry::Retryable),
        ("b", FailedRepositoryRetry::DecisionRequired),
        ("c", FailedRepositoryRetry::Unknown),
    ] {
        review.data.failed_repositories.push(FailedRepository {
            repository_id: id.into(),
            retry,
            error: "".into(),
            error_code: None,
            diagnostics: None,
            diagnostic_category: None,
        });
    }
    assert_eq!(review.preferred(), Tab::Failed);
    assert_eq!(review.retry(None), Some((vec!["a".into()], None)));
    assert_eq!(review.retry(Some(1)), Some((vec!["b".into()], Some(Sync))));
    assert_eq!(review.retry(Some(2)), None);
    let mut state = missing("a").state;
    state.status = skillport_core::db::SkillUpdateStatus::UpdateAvailable;
    review.data.updatable.push(UpdatableSkill {
        state,
        repository_id: None,
        diagnostics: None,
    });
    assert_eq!(review.preferred(), Tab::Updates);
    let draft = Draft::new(&review, None, true);
    assert_eq!(draft.decisions(&review, false).unwrap().updates, ["a"]);
}
fn addition(path: &str) -> RemoteAddedSkill {
    RemoteAddedSkill {
        repository_id: "repo".into(),
        source_path: path.into(),
        skill_id: path.into(),
        skill_name: path.into(),
        conflict_existing_skill_id: Some("existing".into()),
    }
}
fn missing(id: &str) -> RemoteMissingSkill {
    serde_json::from_value(serde_json::json!({"state":{"skill_id":id, "source_type":"github","status":"remote_missing"}})).unwrap()
}
fn preview(id: &str) -> skillport_core::services::central_skills::DeleteCentralSkillPreview {
    serde_json::from_value(serde_json::json!({"skill_id":id,"skill_name":id,"central_path":"temporary","copy_installations":[],"auto_removed_agent_ids":[]})).unwrap()
}
#[test]
fn sync_defaults_keep_missing_remember_skips_and_only_delete_previewed_conflicts() {
    let mut review = Review::new(inventory());
    review.repository = true;
    review.data.remote_added.push(addition("pending"));
    review.skipped.push(addition("previous"));
    review.data.remote_missing = vec![missing("gone"), missing("unavailable")];
    review
        .previews
        .insert("existing".into(), preview("existing"));
    review.previews.insert("gone".into(), preview("gone"));
    assert_eq!(review.preferred(), Tab::Added);
    let mut draft = Draft::new(&review, None, true);
    let start = draft.decisions(&review, false).unwrap();
    assert_eq!(start.keep_missing, ["gone", "unavailable"]);
    assert_eq!(start.skip_additions.len(), 2);
    assert!(start.unskip_additions.is_empty());
    draft.added[0] = Choice::DeleteConflict;
    draft.skipped[0] = Choice::DeleteConflict;
    draft.select_missing(&review, true);
    let deleting = draft.decisions(&review, false).unwrap();
    assert_eq!(deleting.keep_missing, ["unavailable"]);
    assert_eq!(deleting.delete_missing.len(), 2);
    assert!(
        deleting.skip_additions.is_empty()
            && deleting.unskip_additions.is_empty()
            && deleting.import_additions.is_empty()
    );
    draft.select_missing(&review, false);
    draft.added[0] = Choice::Rename("bad--id".into());
    assert!(draft.decisions(&review, false).is_err());
    draft.added[0] = Choice::Rename(" another-id ".into());
    draft.skipped[0] = Choice::Reshow;
    let applying = draft.decisions(&review, false).unwrap();
    assert_eq!(
        applying.import_additions[0].selections[0]
            .renamed_skill_id
            .as_deref(),
        Some("another-id")
    );
    assert_eq!(applying.unskip_additions[0].source_path, "previous");
    assert!(applying.delete_missing.is_empty());
}
fn inventory() -> SkillUpdateInventory {
    serde_json::from_value(serde_json::json!({
      "updatable":[], "remoteAdded":[], "remoteMissing":[], "orphans":[],
      "failedRepositories":[], "generatedAt":"",
      "platformDuplicates":[
        {"agentId":"alpha","skillId":"a","skillName":"A","writablePaths":["one"],"pluginPaths":["read-only"]},
        {"agentId":"beta","skillId":"b","skillName":"B","writablePaths":["outside"],"pluginPaths":[]}
      ],
      "deletedPlatformCopies":[
        {"agentId":"alpha","skillId":"b","skillName":"B","writablePaths":["two","two","three"]},
        {"agentId":"beta","skillId":"b","skillName":"B","writablePaths":["outside"]}
      ]
    })).unwrap()
}
#[test]
fn platform_cleanup_limits_writes_to_authorized_paths_and_never_uninstalls_locally_for_remote() {
    let data = inventory();
    let mut review = Review::new(data);
    let mut draft = Draft::new(&review, None, true);
    let all = draft.decisions(&review, false).unwrap();
    assert!(
        all.remove_platform_duplicates.is_empty() && all.remove_deleted_platform_copies.is_empty()
    );
    draft = Draft::new(&review, Some(&["alpha".to_owned()]), true);
    let selected = draft.decisions(&review, false).unwrap();
    assert_eq!(selected.allowed_agent_ids.unwrap(), ["alpha"]);
    assert_eq!(selected.remove_platform_duplicates.len(), 1);
    assert_eq!(selected.remove_platform_duplicates[0].paths, ["one"]);
    assert_eq!(
        selected.remove_deleted_platform_copies[0].paths,
        ["two", "three"]
    );
    let only = draft.decisions(&review, true).unwrap();
    assert!(only.remove_platform_duplicates.is_empty());
    assert_eq!(only.remove_deleted_platform_copies.len(), 1);
    let remote = Draft::new(&review, Some(&["alpha".to_owned()]), false);
    assert!(remote
        .decisions(&review, false)
        .unwrap()
        .remove_platform_duplicates
        .is_empty());
    review.data.deleted_platform_copies[0].agent_id = "beta".into();
    assert!(draft
        .decisions(&review, false)
        .unwrap()
        .remove_deleted_platform_copies
        .is_empty());
}

#[test]
fn checks_prefer_selected_then_filtered_skills_and_sync_only_a_single_unmixed_repo() {
    let mut scope = Opener {
        skills: vec!["z".into(), "a".into()],
        repositories: vec!["r".into()],
        syncable: vec!["r".into(), "s".into()],
        ..Default::default()
    };
    let regular = scope.check(Regular);
    assert_eq!(regular.kind, Skills);
    assert_eq!(regular.skill_ids.unwrap(), ["z", "a"]);
    assert_eq!(regular.cache_policy, Some(SkillRefreshCachePolicy::Bypass));
    assert_eq!(scope.check(Sync).repository_ids.unwrap(), ["r"]);
    scope.skills = vec!["a".into()];
    scope.repositories.clear();
    assert_eq!(scope.check(Sync).kind, All);
    assert_eq!(scope.check(Regular).skill_ids.unwrap(), ["a"]);
    scope.syncable.clear();
    assert_eq!(scope.check(Sync).mode, Some(Regular));
    assert_eq!(scope.request(Repositories, Regular).kind, All);
    scope.agents = vec!["alpha".into()];
    assert_eq!(scope.preferred(), Platform);
    assert_eq!(
        scope.request(Platform, Regular).agent_ids.unwrap(),
        ["alpha"]
    );
}

#[test]
fn resolved_check_scope_unifies_priority_repo_types_modes_and_disable_guards() {
    let repos = vec![
        CheckRepo {
            id: "gh-1".into(),
            name: "acme/skills".into(),
            syncable: true,
        },
        CheckRepo {
            id: "gh-2".into(),
            name: "beta/tools".into(),
            syncable: true,
        },
        CheckRepo {
            id: "local-1".into(),
            name: "Local Pack".into(),
            syncable: false,
        },
    ];
    let matched = vec!["s1".into(), "s2".into(), "s3".into()];
    let selected = vec!["s2".into()];

    let base = CheckScopeInput {
        default_mode: Regular,
        selected_skills: &[],
        matched_skills: &matched,
        has_non_repo_filter: false,
        selected_repo: None,
        repositories: &repos,
        mutating: false,
        projecting: false,
        target_switching: false,
    };

    // 1. Default Regular + unfiltered ("all" / None): Check all (3).
    let all_regular = resolve_check_scope(&base);
    assert_eq!(all_regular.scope.kind, Skills);
    assert_eq!(all_regular.scope.mode, Some(Regular));
    assert_eq!(all_regular.scope.skill_ids.as_deref(), Some(&matched[..]));
    assert_eq!(all_regular.label, CheckScopeLabel::AllSkills(3));
    assert_eq!(all_regular.label.unit(), CheckScopeUnit::Skills);
    assert!(!all_regular.check_disabled);
    assert!(!all_regular.center_disabled);

    let all_explicit = resolve_check_scope(&CheckScopeInput {
        selected_repo: Some("all"),
        ..base
    });
    assert_eq!(all_explicit.label, CheckScopeLabel::AllSkills(3));

    // 2. Selection wins over single repo and non-repo filters in Regular mode.
    let selected_regular = resolve_check_scope(&CheckScopeInput {
        selected_skills: &selected,
        has_non_repo_filter: true,
        selected_repo: Some("gh-1"),
        ..base
    });
    assert_eq!(selected_regular.scope.kind, Skills);
    assert_eq!(
        selected_regular.scope.skill_ids.as_deref(),
        Some(&selected[..])
    );
    assert_eq!(selected_regular.label, CheckScopeLabel::SelectedSkills(1));
    assert!(!selected_regular.check_disabled);

    // 3. Single unmixed GitHub repo: Regular counts skills, Sync scopes to 1 repo.
    let gh_regular = resolve_check_scope(&CheckScopeInput {
        selected_repo: Some("gh-1"),
        ..base
    });
    assert_eq!(gh_regular.scope.kind, Skills);
    assert_eq!(gh_regular.scope.mode, Some(Regular));
    assert_eq!(
        gh_regular.label,
        CheckScopeLabel::RepositorySkills {
            repo: "acme/skills".into(),
            count: 3,
        }
    );
    let gh_sync = resolve_check_scope(&CheckScopeInput {
        default_mode: Sync,
        selected_repo: Some("gh-1"),
        ..base
    });
    assert_eq!(gh_sync.scope.kind, Repositories);
    assert_eq!(gh_sync.scope.mode, Some(Sync));
    assert_eq!(
        gh_sync.scope.repository_ids.as_deref(),
        Some(&["gh-1".to_string()][..])
    );
    assert_eq!(
        gh_sync.label,
        CheckScopeLabel::RepositorySync {
            repo: "acme/skills".into(),
            count: 1,
        }
    );
    assert_eq!(gh_sync.label.unit(), CheckScopeUnit::Repositories);

    // 4. Single unmixed non-GitHub (Local) repo: Regular shows repo skill count,
    //    Sync checks all syncable GitHub repos (never fabricating a repo sync for Local).
    let local_regular = resolve_check_scope(&CheckScopeInput {
        selected_repo: Some("local-1"),
        ..base
    });
    assert_eq!(
        local_regular.label,
        CheckScopeLabel::RepositorySkills {
            repo: "Local Pack".into(),
            count: 3,
        }
    );
    assert!(local_regular.opener.repositories.is_empty());

    let local_sync = resolve_check_scope(&CheckScopeInput {
        default_mode: Sync,
        selected_repo: Some("local-1"),
        ..base
    });
    assert_eq!(local_sync.scope.kind, All);
    assert_eq!(local_sync.scope.mode, Some(Sync));
    assert_eq!(local_sync.label, CheckScopeLabel::AllRepositories(2));
    assert_eq!(local_sync.label.unit(), CheckScopeUnit::Repositories);

    // 5. Mixed filter (single GitHub repo + query/tag/installed): Regular shows current results,
    //    Sync checks all syncable repos.
    let mixed_regular = resolve_check_scope(&CheckScopeInput {
        has_non_repo_filter: true,
        selected_repo: Some("gh-1"),
        ..base
    });
    assert_eq!(mixed_regular.label, CheckScopeLabel::CurrentResults(3));
    assert!(mixed_regular.opener.repositories.is_empty());

    let mixed_sync = resolve_check_scope(&CheckScopeInput {
        default_mode: Sync,
        has_non_repo_filter: true,
        selected_repo: Some("gh-1"),
        ..base
    });
    assert_eq!(mixed_sync.scope.kind, All);
    assert_eq!(mixed_sync.label, CheckScopeLabel::AllRepositories(2));

    // 6. Unassigned repo filter counts as filtered current results, not a repository.
    let unassigned = resolve_check_scope(&CheckScopeInput {
        selected_repo: Some("unassigned"),
        ..base
    });
    assert_eq!(unassigned.label, CheckScopeLabel::CurrentResults(3));

    // 7. Sync mode with zero syncable repos falls back to Regular mode and skill count.
    let local_only = vec![CheckRepo {
        id: "local-1".into(),
        name: "Local Pack".into(),
        syncable: false,
    }];
    let sync_fallback = resolve_check_scope(&CheckScopeInput {
        default_mode: Sync,
        selected_repo: Some("local-1"),
        repositories: &local_only,
        ..base
    });
    assert_eq!(sync_fallback.scope.mode, Some(Regular));
    assert_eq!(sync_fallback.scope.kind, Skills);
    assert_eq!(
        sync_fallback.label,
        CheckScopeLabel::RepositorySkills {
            repo: "Local Pack".into(),
            count: 3,
        }
    );

    // 8. Disable guards: empty results disables Check (not Update Center),
    //    empty filtered Sync scopes show CurrentResults(0) / repo skill count 0 instead of
    //    misleading repository totals, a 0-skill syncable GitHub repo stays enabled in Sync mode,
    //    selection keeps Check enabled even when filtered results are empty,
    //    and mutating/projecting/target_switching disable both.
    let empty_matches = resolve_check_scope(&CheckScopeInput {
        matched_skills: &[],
        ..base
    });
    assert!(empty_matches.check_disabled);
    assert!(!empty_matches.center_disabled);
    assert_eq!(empty_matches.label, CheckScopeLabel::AllSkills(0));

    let empty_filtered_sync = resolve_check_scope(&CheckScopeInput {
        default_mode: Sync,
        has_non_repo_filter: true,
        matched_skills: &[],
        ..base
    });
    assert!(empty_filtered_sync.check_disabled);
    assert!(!empty_filtered_sync.center_disabled);
    assert_eq!(empty_filtered_sync.scope.mode, Some(Regular));
    assert_eq!(
        empty_filtered_sync.label,
        CheckScopeLabel::CurrentResults(0)
    );

    let empty_unassigned_sync = resolve_check_scope(&CheckScopeInput {
        default_mode: Sync,
        selected_repo: Some("unassigned"),
        matched_skills: &[],
        ..base
    });
    assert!(empty_unassigned_sync.check_disabled);
    assert_eq!(
        empty_unassigned_sync.label,
        CheckScopeLabel::CurrentResults(0)
    );

    let empty_local_sync = resolve_check_scope(&CheckScopeInput {
        default_mode: Sync,
        selected_repo: Some("local-1"),
        matched_skills: &[],
        ..base
    });
    assert!(empty_local_sync.check_disabled);
    assert_eq!(
        empty_local_sync.label,
        CheckScopeLabel::RepositorySkills {
            repo: "Local Pack".into(),
            count: 0,
        }
    );

    let zero_skill_gh_sync = resolve_check_scope(&CheckScopeInput {
        default_mode: Sync,
        selected_repo: Some("gh-1"),
        matched_skills: &[],
        ..base
    });
    assert!(!zero_skill_gh_sync.check_disabled);
    assert_eq!(zero_skill_gh_sync.scope.kind, Repositories);
    assert_eq!(zero_skill_gh_sync.scope.mode, Some(Sync));
    assert_eq!(
        zero_skill_gh_sync.label,
        CheckScopeLabel::RepositorySync {
            repo: "acme/skills".into(),
            count: 1,
        }
    );

    let zero_skill_gh_regular = resolve_check_scope(&CheckScopeInput {
        default_mode: Regular,
        selected_repo: Some("gh-1"),
        matched_skills: &[],
        ..base
    });
    assert!(zero_skill_gh_regular.check_disabled);
    assert_eq!(
        zero_skill_gh_regular.label,
        CheckScopeLabel::RepositorySkills {
            repo: "acme/skills".into(),
            count: 0,
        }
    );

    let zero_skill_unfiltered_sync = resolve_check_scope(&CheckScopeInput {
        default_mode: Sync,
        matched_skills: &[],
        ..base
    });
    assert!(!zero_skill_unfiltered_sync.check_disabled);
    assert_eq!(
        zero_skill_unfiltered_sync.label,
        CheckScopeLabel::AllRepositories(2)
    );

    let selected_over_empty = resolve_check_scope(&CheckScopeInput {
        selected_skills: &selected,
        matched_skills: &[],
        ..base
    });
    assert!(!selected_over_empty.check_disabled);

    for guarded in [
        CheckScopeInput {
            mutating: true,
            ..base
        },
        CheckScopeInput {
            projecting: true,
            ..base
        },
        CheckScopeInput {
            target_switching: true,
            ..base
        },
    ] {
        let resolved = resolve_check_scope(&guarded);
        assert!(resolved.check_disabled);
        assert!(resolved.center_disabled);
    }

    // 9. Bilingual formatting matches full and short copy without em dashes.
    let samples = [
        CheckScopeLabel::AllSkills(49),
        CheckScopeLabel::SelectedSkills(3),
        CheckScopeLabel::CurrentResults(12),
        CheckScopeLabel::RepositorySkills {
            repo: "acme/skills".into(),
            count: 5,
        },
        CheckScopeLabel::RepositorySync {
            repo: "acme/skills".into(),
            count: 1,
        },
        CheckScopeLabel::AllRepositories(2),
        CheckScopeLabel::AllRepositories(1),
    ];
    for lang in [crate::i18n::Language::En, crate::i18n::Language::Zh] {
        crate::i18n::set_language(lang);
        for label in &samples {
            let full = label.full_text();
            let short = label.short_text();
            assert!(!full.is_empty() && !full.contains('\u{2014}'), "{full}");
            assert!(!short.is_empty() && !short.contains('\u{2014}'), "{short}");
        }
    }
    crate::i18n::set_language(crate::i18n::Language::En);
    assert_eq!(CheckScopeLabel::AllSkills(49).full_text(), "Check all (49)");
    assert_eq!(CheckScopeLabel::AllSkills(49).short_text(), "Check (49)");
    assert_eq!(
        CheckScopeLabel::RepositorySync {
            repo: "acme/skills".into(),
            count: 1,
        }
        .short_text(),
        "Check (1 repo)"
    );
    assert_eq!(
        CheckScopeLabel::AllRepositories(2).short_text(),
        "Check (2 repos)"
    );
}
