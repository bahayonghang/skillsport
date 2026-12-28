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
    assert_eq!(r.opening_tab(None), Tab::Skipped);
    assert_eq!(r.skipped[0].source_path, "a/b");
    let mut plan = Draft::new(&r, None, true);
    plan.skipped[0] = Choice::Import;
    let result = plan.decisions(&r, false).unwrap();
    assert_eq!(result.import_additions.len(), 1);
    assert!(result.updates.is_empty());
    assert!(r.data.failed_repositories[0].error.is_empty());
}
#[test]
fn opening_tab_respects_priority_and_retains_only_visible_nonempty_buckets() {
    let mut review = Review::empty();
    assert_eq!(review.opening_tab(None), Tab::Updates);
    review.skipped = ["a", "b", "c"].map(addition).into();
    assert_eq!(review.first_nonempty(), None, "skips are hidden");
    review.data.remote_added = vec![addition("a")];
    review.data.remote_missing = vec![missing("m"), missing("n")];
    assert_eq!(review.opening_tab(Some(Tab::Skipped)), Tab::Added);
    assert_eq!(review.opening_tab(Some(Tab::Failed)), Tab::Added);
    assert_eq!(review.opening_tab(Some(Tab::Missing)), Tab::Missing);
    review.repository = true;
    assert_eq!(review.opening_tab(Some(Tab::Skipped)), Tab::Skipped);
    review.data.updatable = ["a", "b", "c", "d"]
        .map(|id| UpdatableSkill {
            state: missing(id).state,
            repository_id: None,
            diagnostics: None,
        })
        .into();
    assert_eq!(review.opening_tab(Some(Tab::Updates)), Tab::Added);
    review.repository = false;
    assert_eq!(review.opening_tab(None), Tab::Updates);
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
    assert_eq!(review.opening_tab(None), Tab::Unsupported);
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
    assert_eq!(review.opening_tab(None), Tab::Failed);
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
    assert_eq!(review.opening_tab(None), Tab::Updates);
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
    assert_eq!(review.opening_tab(None), Tab::Added);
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

    // 10. Reset target-wide scope note is localized in both EN and ZH without em dashes.
    for lang in [crate::i18n::Language::En, crate::i18n::Language::Zh] {
        crate::i18n::set_language(lang);
        let note = crate::i18n::t(c::updateCenter::resetUnknownSourceScopeNote);
        assert!(!note.is_empty() && !note.contains('\u{2014}'), "{note}");
    }
    crate::i18n::set_language(crate::i18n::Language::En);
}

fn repository(id: &str, name: &str) -> skillport_core::db::SkillRepository {
    serde_json::from_value(serde_json::json!({
        "id": id, "name": name, "source_type": "github",
        "pinned": false, "is_unknown": false, "created_at": "", "updated_at": ""
    }))
    .unwrap()
}

#[test]
fn repository_label_preserves_unknown_dangling_empty_and_named_fallbacks() {
    use crate::i18n::Language;
    let repositories = [
        repository("repo-named", "acme/skills"),
        repository("repo-empty", ""),
        repository("repo-spaces", "   "),
    ];
    let lookup = |id: &str| repositories.iter().find(|r| r.id == id);
    assert_eq!(
        resolve_repository_label_in(Language::En, None, lookup),
        "Unknown repository"
    );
    assert_eq!(
        resolve_repository_label_in(Language::Zh, None, lookup),
        "未知仓库"
    );
    assert_eq!(
        resolve_repository_label_in(Language::En, Some(""), lookup),
        "Unknown repository"
    );
    assert_eq!(
        resolve_repository_label_in(Language::En, Some("dangling-repo-42"), lookup),
        "dangling-repo-42"
    );
    assert_eq!(
        resolve_repository_label_in(Language::En, Some("repo-empty"), lookup),
        "repo-empty"
    );
    assert_eq!(
        resolve_repository_label_in(Language::En, Some("repo-spaces"), lookup),
        "repo-spaces"
    );
    assert_eq!(
        resolve_repository_label_in(Language::En, Some("repo-named"), lookup),
        "acme/skills"
    );
}

#[test]
fn short_hash_pair_truncates_to_seven_chars_handles_missing_sides_and_keeps_full_tooltip() {
    assert_eq!(format_hash_pair(None, None), None);
    assert_eq!(format_hash_pair(Some(""), Some("   ")), None);

    let (display, tip) =
        format_hash_pair(Some("abcdef1234567890"), Some("9876543210fedcba")).unwrap();
    assert_eq!(display.as_ref(), "abcdef1 \u{2192} 9876543");
    assert_eq!(tip.as_ref(), "abcdef1234567890 \u{2192} 9876543210fedcba");
    assert!(!display.contains('\u{2014}'));

    let (local_only, tip) = format_hash_pair(Some("123456789"), None).unwrap();
    assert_eq!(local_only.as_ref(), "1234567 \u{2192} -");
    assert_eq!(tip.as_ref(), "123456789 \u{2192} -");

    let (remote_only, tip) = format_hash_pair(None, Some("fedcba987")).unwrap();
    assert_eq!(remote_only.as_ref(), "- \u{2192} fedcba9");
    assert_eq!(tip.as_ref(), "- \u{2192} fedcba987");

    let (short_unicode, _) = format_hash_pair(Some("abc"), Some("αβγδεζηθ")).unwrap();
    assert_eq!(short_unicode.as_ref(), "abc \u{2192} αβγδεζη");
}

#[test]
fn short_hash_skips_the_algorithm_prefix_and_the_tooltip_keeps_both_full_values() {
    for (local, remote, short) in [
        (
            "sha256-manifest:0123456789abcdef",
            "sha256-manifest:fedcba9876543210",
            "0123456 \u{2192} fedcba9",
        ),
        (
            "sha256-v1:aaaa111122223333",
            "sha256-v1:bbbb111122223333",
            "aaaa111 \u{2192} bbbb111",
        ),
        (
            "fnv1a64:00000000000000a1",
            "fnv1a64:c0ffee00000000b2",
            "0000000 \u{2192} c0ffee0",
        ),
        // Only the part after the last colon is the digest.
        (
            "sha256:v2:1234567890",
            "abcdef1234567890",
            "1234567 \u{2192} abcdef1",
        ),
    ] {
        let (display, tooltip) = format_hash_pair(Some(local), Some(remote)).unwrap();
        assert_eq!(display.as_ref(), short);
        assert_eq!(tooltip.as_ref(), format!("{local} \u{2192} {remote}"));
    }

    let (display, tooltip) = format_hash_pair(None, Some("sha256-v1:9876543210")).unwrap();
    assert_eq!(display.as_ref(), "- \u{2192} 9876543");
    assert_eq!(tooltip.as_ref(), "- \u{2192} sha256-v1:9876543210");
    let (display, tooltip) = format_hash_pair(Some("sha256-manifest:9876543210"), None).unwrap();
    assert_eq!(display.as_ref(), "9876543 \u{2192} -");
    assert_eq!(tooltip.as_ref(), "sha256-manifest:9876543210 \u{2192} -");
}

#[test]
fn url_is_inline_only_for_unresolved_repositories_and_otherwise_joins_the_repository_segment() {
    use crate::i18n::Language;
    use skillport_core::db::LOCAL_UNKNOWN_REPOSITORY_ID;

    // The seeded unknown repository has a real id and name; only its flag tells it apart.
    let mut unknown = repository(LOCAL_UNKNOWN_REPOSITORY_ID, "本地 / 未知来源");
    unknown.source_type = "local".into();
    unknown.is_unknown = true;
    let repositories = [
        repository("known", "acme/skills"),
        repository("unnamed", "  "),
        unknown,
    ];
    let lookup = |id: &str| repositories.iter().find(|r| r.id == id);
    let url = "https://example.test/acme/skills.git";

    for (id, repo_label, inline) in [
        (Some("known"), "acme/skills", false),
        (Some(LOCAL_UNKNOWN_REPOSITORY_ID), "本地 / 未知来源", true),
        (None, "Unknown repository", true),
        (Some("   "), "Unknown repository", true),
        (Some("dangling"), "dangling", true),
        (Some("unnamed"), "unnamed", true),
    ] {
        let mut review = Review::new(inventory());
        review.data.updatable.push(
            serde_json::from_value(serde_json::json!({
                "repositoryId": id,
                "state": {
                    "skill_id": "skill", "source_type": "github", "source_path": "skills/a",
                    "source_url": url, "last_remote_hash": "sha256-v1:aaaaaaaa",
                    "latest_remote_hash": "sha256-v1:bbbbbbbb", "status": "update_available"
                }
            }))
            .unwrap(),
        );
        let chips = chips_for_row_in(Language::En, &review, Tab::Updates, 0, lookup);
        let kinds: Vec<_> = chips.iter().map(|c| c.kind).collect();
        assert_eq!(chips[0].value.as_ref(), repo_label, "{id:?}");
        if inline {
            assert_eq!(
                kinds,
                [
                    MetaChipKind::Repository,
                    MetaChipKind::Path,
                    MetaChipKind::Url,
                    MetaChipKind::Hash
                ],
                "{id:?}"
            );
            assert_eq!(chips[0].tooltip.as_ref(), repo_label, "{id:?}");
            assert_eq!(
                chips[0].accessible_name.as_ref(),
                format!("Repository: {repo_label}")
            );
            assert_eq!(chips[2].tooltip.as_ref(), url);
            assert_eq!(chips[2].accessible_name.as_ref(), format!("URL: {url}"));
        } else {
            assert_eq!(
                kinds,
                [
                    MetaChipKind::Repository,
                    MetaChipKind::Path,
                    MetaChipKind::Hash
                ],
                "{id:?}"
            );
            assert_eq!(chips[0].tooltip.as_ref(), format!("{repo_label}\n{url}"));
            assert_eq!(
                chips[0].accessible_name.as_ref(),
                format!("Repository: {repo_label}, URL: {url}")
            );
        }
    }
}

#[test]
fn meta_chips_derive_per_bucket_root_path_and_missing_fields_accurately() {
    use crate::i18n::{catalog, keys::central::updateCenter as u, Language};

    let repositories = [
        repository("repo-1", "acme/skills"),
        repository("repo-empty", ""),
    ];
    let lookup = |id: &str| repositories.iter().find(|r| r.id == id);

    // Bilingual i18n keys exist and contain no U+2014 em dashes.
    for (lang, root_expected, details_expected) in [
        (Language::En, "Repository root", "Source details"),
        (Language::Zh, "仓库根目录", "来源详情"),
    ] {
        let root = catalog().t(lang, u::sourcePathRoot);
        let details = catalog().t(lang, u::sourceDetails);
        assert_eq!(root.as_ref(), root_expected);
        assert_eq!(details.as_ref(), details_expected);
        assert!(!root.contains('\u{2014}') && !details.contains('\u{2014}'));
    }

    // Shrink priority strictly degrades URL first, then Path, then Repository; Hash never shrinks.
    assert!(MetaChipKind::Url.flex_shrink() > MetaChipKind::Path.flex_shrink());
    assert!(MetaChipKind::Path.flex_shrink() > MetaChipKind::Repository.flex_shrink());
    assert!(MetaChipKind::Repository.flex_shrink() > 0.0);
    assert_eq!(MetaChipKind::Hash.flex_shrink(), 0.0);

    let mut review = Review::new(inventory());
    // Updates row 0: all four fields present, root path ".", diagnostics hashes win over state hashes.
    review.data.updatable.push(
        serde_json::from_value(serde_json::json!({
            "repositoryId": "repo-1",
            "state": {
                "skill_id": "root-skill",
                "source_type": "github",
                "source_path": ".",
                "source_url": "https://github.com/acme/skills",
                "last_remote_hash": "0000000111",
                "latest_remote_hash": "2222222333",
                "status": "update_available"
            },
            "diagnostics": {
                "sourceUrl": "https://github.com/acme/fallback",
                "sourcePath": "ignored/when/state/set",
                "localHash": "abcdef123456",
                "remoteHash": "9876543210fe",
                "cachePolicy": "bypass",
                "cacheHit": false
            }
        }))
        .unwrap(),
    );
    // Updates row 1: empty source_path -> Repository root, no diagnostics, uses state hashes.
    review.data.updatable.push(
        serde_json::from_value(serde_json::json!({
            "repositoryId": "dangling-id",
            "state": {
                "skill_id": "empty-path-skill",
                "source_type": "github",
                "source_path": "",
                "last_remote_hash": "1111111aaaa",
                "latest_remote_hash": "2222222bbbb",
                "status": "update_available"
            }
        }))
        .unwrap(),
    );
    // Updates row 2: missing path, missing URL, missing hashes, missing repo id.
    review.data.updatable.push(
        serde_json::from_value(serde_json::json!({
            "state": {
                "skill_id": "minimal-skill",
                "source_type": "manual",
                "status": "update_available"
            }
        }))
        .unwrap(),
    );
    // Updates row 3: regular subpath with diagnostic URL fallback.
    review.data.updatable.push(
        serde_json::from_value(serde_json::json!({
            "repositoryId": "repo-empty",
            "state": {
                "skill_id": "subpath-skill",
                "source_type": "github",
                "source_path": "skills/a",
                "status": "update_available"
            },
            "diagnostics": {
                "sourceUrl": "https://github.com/acme/diag-only",
                "cachePolicy": "use_fresh",
                "cacheHit": true
            }
        }))
        .unwrap(),
    );

    // Row 0: a known repository keeps its URL out of the line: Repository -> Path -> Hash.
    let chips0_en = chips_for_row_in(Language::En, &review, Tab::Updates, 0, lookup);
    assert_eq!(
        chips0_en.iter().map(|c| c.kind).collect::<Vec<_>>(),
        vec![
            MetaChipKind::Repository,
            MetaChipKind::Path,
            MetaChipKind::Hash,
        ]
    );
    assert_eq!(chips0_en[0].value.as_ref(), "acme/skills");
    assert!(!chips0_en[0].mono);
    assert_eq!(chips0_en[1].value.as_ref(), "Repository root");
    assert!(!chips0_en[1].mono, "localized root fallback uses UI sans");
    assert_eq!(
        chips0_en[0].tooltip.as_ref(),
        "acme/skills\nhttps://github.com/acme/skills"
    );
    assert_eq!(chips0_en[2].value.as_ref(), "abcdef1 \u{2192} 9876543");
    assert_eq!(
        chips0_en[2].tooltip.as_ref(),
        "abcdef123456 \u{2192} 9876543210fe"
    );
    assert_eq!(
        chips0_en[2].accessible_name.as_ref(),
        "Hash: abcdef123456 \u{2192} 9876543210fe"
    );
    assert!(chips0_en[2].mono);

    let chips0_zh = chips_for_row_in(Language::Zh, &review, Tab::Updates, 0, lookup);
    assert_eq!(
        chips0_zh[0].accessible_name.as_ref(),
        "仓库：acme/skills，URL：https://github.com/acme/skills"
    );
    assert_eq!(chips0_zh[1].accessible_name.as_ref(), "路径：仓库根目录");
    assert_eq!(chips0_zh[1].value.as_ref(), "仓库根目录");

    // Row 1: empty string path maps to Repository root, dangling repo id stays raw, URL omitted.
    let chips1 = chips_for_row_in(Language::En, &review, Tab::Updates, 1, lookup);
    assert_eq!(
        chips1.iter().map(|c| c.kind).collect::<Vec<_>>(),
        vec![
            MetaChipKind::Repository,
            MetaChipKind::Path,
            MetaChipKind::Hash
        ]
    );
    assert_eq!(chips1[0].value.as_ref(), "dangling-id");
    assert_eq!(chips1[1].value.as_ref(), "Repository root");
    assert!(!chips1[1].mono);
    assert_eq!(chips1[2].value.as_ref(), "1111111 \u{2192} 2222222");

    // Row 2: missing path/URL/hash produce zero empty chips; only Repository ("Unknown repository").
    let chips2 = chips_for_row_in(Language::En, &review, Tab::Updates, 2, lookup);
    assert_eq!(chips2.len(), 1);
    assert_eq!(chips2[0].kind, MetaChipKind::Repository);
    assert_eq!(chips2[0].value.as_ref(), "Unknown repository");
    assert!(!chips2[0].mono);

    // Row 3: concrete path uses monospace, empty repo name falls back to raw id, diagnostic URL used.
    let chips3 = chips_for_row_in(Language::En, &review, Tab::Updates, 3, lookup);
    assert_eq!(
        chips3.iter().map(|c| c.kind).collect::<Vec<_>>(),
        vec![
            MetaChipKind::Repository,
            MetaChipKind::Path,
            MetaChipKind::Url
        ]
    );
    assert_eq!(chips3[0].value.as_ref(), "repo-empty");
    assert_eq!(chips3[1].value.as_ref(), "skills/a");
    assert!(chips3[1].mono);
    assert_eq!(
        chips3[2].value.as_ref(),
        "https://github.com/acme/diag-only"
    );

    // Removed (Missing): available preview yields chips; unavailable preview yields none.
    review.data.remote_missing.push(
        serde_json::from_value(serde_json::json!({
            "repositoryId": "repo-1",
            "state": {
                "skill_id": "gone-with-preview",
                "source_type": "github",
                "source_path": "skills/gone",
                "source_url": "https://github.com/acme/skills",
                "last_remote_hash": "aaaaaaa111",
                "latest_remote_hash": "bbbbbbb222",
                "status": "remote_missing"
            }
        }))
        .unwrap(),
    );
    review.data.remote_missing.push(
        serde_json::from_value(serde_json::json!({
            "repositoryId": "repo-1",
            "state": {
                "skill_id": "gone-no-preview",
                "source_type": "github",
                "source_path": "skills/gone-2",
                "source_url": "https://github.com/acme/skills",
                "status": "remote_missing"
            }
        }))
        .unwrap(),
    );
    review
        .previews
        .insert("gone-with-preview".into(), preview("gone-with-preview"));

    let missing_avail = chips_for_row_in(Language::En, &review, Tab::Missing, 0, lookup);
    assert_eq!(
        missing_avail.iter().map(|c| c.kind).collect::<Vec<_>>(),
        vec![
            MetaChipKind::Repository,
            MetaChipKind::Path,
            MetaChipKind::Hash,
        ]
    );
    let missing_unavail = chips_for_row_in(Language::En, &review, Tab::Missing, 1, lookup);
    assert!(
        missing_unavail.is_empty(),
        "Removed row without delete preview must omit chips so unavailable notice stays visible"
    );

    // Added and Skipped show Repository and Path only, mapping "." and "" to Repository root.
    review.data.remote_added.push(RemoteAddedSkill {
        repository_id: "repo-1".into(),
        source_path: ".".into(),
        skill_id: "add-root".into(),
        skill_name: "Add Root".into(),
        conflict_existing_skill_id: None,
    });
    review.skipped.push(RemoteAddedSkill {
        repository_id: "dangling".into(),
        source_path: "".into(),
        skill_id: "skip-empty".into(),
        skill_name: "Skip Empty".into(),
        conflict_existing_skill_id: None,
    });
    let added_chips = chips_for_row_in(Language::En, &review, Tab::Added, 0, lookup);
    assert_eq!(
        added_chips.iter().map(|c| c.kind).collect::<Vec<_>>(),
        vec![MetaChipKind::Repository, MetaChipKind::Path]
    );
    assert_eq!(added_chips[0].value.as_ref(), "acme/skills");
    assert_eq!(added_chips[1].value.as_ref(), "Repository root");

    let skipped_chips = chips_for_row_in(Language::Zh, &review, Tab::Skipped, 0, lookup);
    assert_eq!(
        skipped_chips.iter().map(|c| c.kind).collect::<Vec<_>>(),
        vec![MetaChipKind::Repository, MetaChipKind::Path]
    );
    assert_eq!(skipped_chips[0].value.as_ref(), "dangling");
    assert_eq!(skipped_chips[1].value.as_ref(), "仓库根目录");

    // Failed, Orphans, Unsupported, Duplicates, Leftovers keep existing secondary text (no chips).
    review.data.failed_repositories.push(FailedRepository {
        repository_id: "bad".into(),
        error: String::new(),
        error_code: None,
        diagnostic_category: None,
        retry: FailedRepositoryRetry::Retryable,
        diagnostics: None,
    });
    review.data.orphans.push(OrphanSkillEntry {
        skill_id: "orph".into(),
        broken_path: "/broken".into(),
    });
    review.data.unsupported.push(UnsupportedSkill {
        skill_id: "unsup".into(),
        reason_code: UnsupportedSkillReasonCode::UnknownSource,
    });
    for tab in [
        Tab::Failed,
        Tab::Duplicates,
        Tab::Leftovers,
        Tab::Orphans,
        Tab::Unsupported,
    ] {
        assert!(
            chips_for_row_in(Language::En, &review, tab, 0, lookup).is_empty(),
            "{tab:?} must keep existing secondary text instead of meta chips"
        );
    }
}

#[test]
fn choices_survive_the_reload_after_a_write() {
    let update = |id: &str| -> UpdatableSkill {
        serde_json::from_value(serde_json::json!({
            "state":{"skill_id":id,"source_type":"github","status":"update_available"}
        }))
        .unwrap()
    };
    let conflicting = |path: &str| RemoteAddedSkill {
        conflict_existing_skill_id: Some("existing".into()),
        ..addition(path)
    };
    let free = |path: &str| RemoteAddedSkill {
        conflict_existing_skill_id: None,
        ..addition(path)
    };
    let review = |updates: &[&str], added: Vec<RemoteAddedSkill>| {
        let mut review = Review::new(inventory());
        review.data.updatable = updates.iter().map(|id| update(id)).collect();
        review.data.remote_added = added;
        review.data.remote_missing = vec![missing("gone"), missing("kept")];
        for id in ["gone", "kept", "existing"] {
            review.previews.insert(id.into(), preview(id));
        }
        review
    };
    let agents = ["alpha".to_owned(), "beta".to_owned()];
    let before = review(
        &["a", "b"],
        vec![free("one"), free("two"), free("three"), conflicting("four")],
    );
    let mut old = Draft::new(&before, Some(&agents), true);
    old.updates.remove("a");
    old.added[0] = Choice::Skip;
    old.added[1] = Choice::Rename("renamed".into());
    old.added[2] = Choice::Import;
    old.added[3] = Choice::DeleteConflict;
    old.delete.insert("gone".into());
    old.toggle_cleanup(&before, Tab::Leftovers, 0, "two");
    old.toggle_cleanup(&before, Tab::Duplicates, 1, "outside");

    // Items move, "three" gains a conflict, and "c" and "five" are new.
    let after = review(
        &["c", "b", "a"],
        vec![
            conflicting("four"),
            conflicting("three"),
            free("five"),
            free("two"),
            free("one"),
        ],
    );
    let mut draft = Draft::new(&after, Some(&agents), true);
    draft.keep_choices(&after, &before, old);
    let mut updates: Vec<_> = draft.updates.iter().map(String::as_str).collect();
    updates.sort_unstable();
    assert_eq!(updates, ["b", "c"]);
    assert_eq!(
        draft.added,
        [
            Choice::DeleteConflict,
            Choice::Skip,
            Choice::Import,
            Choice::Rename("renamed".into()),
            Choice::Skip,
        ]
    );
    assert_eq!(draft.delete, HashSet::from(["gone".to_owned()]));
    let set = |tab, i| {
        let mut paths: Vec<_> = draft.cleanup_selection(tab, i).unwrap().iter().collect();
        paths.sort_unstable();
        paths
    };
    assert_eq!(set(Tab::Leftovers, 0), ["three"]);
    assert_eq!(set(Tab::Leftovers, 1), ["outside"]);
    assert_eq!(set(Tab::Duplicates, 0), ["one"]);
    assert!(set(Tab::Duplicates, 1).is_empty());

    // Without a delete preview the deletion cannot be offered again.
    let mut unavailable = review(&[], Vec::new());
    unavailable.previews.clear();
    let mut next = Draft::new(&unavailable, None, true);
    next.keep_choices(&unavailable, &after, draft);
    assert!(next.delete.is_empty());
    // Paths selected before stay selected although cleanup is off by default.
    assert_eq!(
        next.cleanup_selection(Tab::Leftovers, 0),
        Some(&HashSet::from(["three".to_owned()]))
    );
}
