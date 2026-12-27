use super::*;
use skillport_core::db::{SkillRepository, SkillTag, SkillUpdateStatus};
use skillport_core::services::central_skills::SkillWithLinks;

#[test]
fn startup_rows_keep_natural_order_but_never_override_an_early_filter() {
    let rows = ["item10", "item2", "item1"].map(|id| Row::new(skill(id), None, false));
    let first = InitialList::prepare(&rows, &[]);
    let mut view = View::parse("");
    view.presentation = crate::ui::skill_card::Presentation::List;
    assert!(first.accepts(&view));
    assert_eq!(first.projection.matches, [2, 1, 0]);
    for (index, core) in &first.rows {
        assert_eq!(core.key.as_ref(), rows[*index].skill.id);
        assert_eq!(core.name.as_ref(), rows[*index].skill.name);
    }
    view.q = "item2".into();
    assert!(!first.accepts(&view));
    view.q.clear();
    view.installed = Installed::Any;
    assert!(!first.accepts(&view));
    view.installed = Installed::All;
    view.descending = !view.descending;
    assert!(!first.accepts(&view));
}

fn tag(id: &str, name: &str) -> SkillTag {
    serde_json::from_value(serde_json::json!({
        "id": id, "name": name, "is_builtin": false, "created_at": "", "updated_at": ""
    }))
    .unwrap()
}

fn repo(id: &str, owner: &str) -> SkillRepository {
    serde_json::from_value(serde_json::json!({
        "id": id, "name": "skills", "owner": owner, "repo": "skills", "source_type": "github",
        "pinned": false, "is_unknown": false, "created_at": "", "updated_at": ""
    }))
    .unwrap()
}

fn skill(name: &str) -> SkillWithLinks {
    serde_json::from_value(serde_json::json!({
        "id":name, "uid": format!("uid-{name}"), "name":name, "file_path":"/x",
        "is_central": true, "scanned_at": "2026-04-17T00:00:00Z",
        "created_at":"2026-04-17T00:00:00Z", "updated_at":"2026-04-17T00:00:00Z",
        "is_source_unknown":false, "linked_agents":[], "shared_root_agents":[], "tags":[]
    }))
    .unwrap()
}

#[test]
fn uninstall_groups_real_links_once_per_skill_and_skips_its_own_shared_roots() {
    let mut first = skill("first");
    first.linked_agents = ["claude-code", "codex", "codex", "central"]
        .map(String::from)
        .into();
    first.shared_root_agents = vec!["claude-code".into()];
    let mut second = skill("second");
    second.linked_agents = vec!["claude-code".into()];
    let mut third = second.clone();
    third.id = "third".into();
    third.shared_root_agents = vec!["claude-code".into()];
    let empty = skill("empty");
    let plan = actions::Uninstall::new([&first, &second, &first, &third, &empty]);
    assert_eq!(plan.groups.len(), 2);
    assert_eq!(plan.count(), 2);
    assert_eq!(plan.groups["codex"][0].skill_id, "first");
    assert_eq!(plan.groups["codex"][0].row_id, None);
    assert_eq!(plan.groups["claude-code"][0].skill_id, "second");
    assert_eq!(plan.shared.len(), 2);
    assert_eq!(plan.only_shared, ["third"]);
    assert_eq!(plan.no_installs, ["empty"]);
}

#[test]
fn install_choices_follow_the_visible_targets_project_capability_and_remote_policy() {
    use crate::views::platform_targets::CategoryVisibility;
    let mut s = skill("demo");
    s.shared_root_agents = vec!["cursor".into()];
    s.linked_agents = vec!["claude-code".into()];
    let mut target = crate::models::target::local_target();
    target.kind = skillport_core::targets::TargetKind::Wsl;
    let agents = [
        "central",
        "codex",
        "cursor",
        "claude-code",
        "custom",
        "hidden",
    ]
    .map(|id| skillport_core::services::agents::AgentWithStatus {
        id: id.into(),
        display_name: id.into(),
        category: "coding".into(),
        global_skills_dir: format!("/opt/{id}"),
        project_skills_dir: (id == "claude-code").then(|| ".claude/skills".into()),
        icon_name: None,
        is_builtin: true,
        is_detected: true,
        is_enabled: id != "hidden",
    });
    let mut form = actions::Install::new(&target);
    form.refresh(&agents, CategoryVisibility::default(), Some(&s));
    assert_eq!(form.destinations.len(), 3);
    assert!(form
        .destinations
        .iter()
        .any(|d| d.linked && d.id == "claude-code"));
    let plan = form.request("").unwrap();
    assert_eq!(plan.agents, ["claude-code", "custom"]);
    assert!(!plan.symlink);
    form.project = true;
    assert!(form.request(" ").is_none());
    assert!(form.request("C:/example").is_none());
    let project = form.request(" /src/app ").unwrap();
    assert_eq!(project.project.as_deref(), Some("/src/app"));
    assert_eq!(project.agents, ["codex", "claude-code"]);
    form.excluded.extend(project.agents);
    assert!(form.request("/src/app").is_none());
}

#[test]
fn delete_intersects_optional_copies_per_skill_and_only_forces_eligible_recovery() {
    use skillport_core::services::central_skills::DeleteCentralSkillPreview;
    let preview = |name: &str, agent: &str, eligible: bool| -> DeleteCentralSkillPreview {
        serde_json::from_value(serde_json::json!({
            "skill_id":name,"skill_name":name,"central_path":"/skill",
            "copy_installations":[{"skill_id":name,"agent_id":agent,"installed_path":"/copy","link_type":"copy","installed_at":""}],
            "auto_removed_agent_ids":["auto"],
            "pending_recovery":{"operation_id":"private","operation_kind":"install","phase":"blocked","force_delete_eligible":eligible,"blocker_codes":[]}
        })).unwrap()
    };
    let previews = [
        preview("one", "codex", true),
        preview("two", "claude-code", false),
    ];
    let mut form = actions::Delete::default();
    assert!(form
        .requests(&previews, false)
        .iter()
        .all(|item| item.remove_agent_ids.is_empty() && !item.force));
    form.copies.extend(["claude-code".into(), "auto".into()]);
    assert!(form
        .requests(&previews, true)
        .iter()
        .all(|item| !item.force));
    form.armed = true;
    let forced = form.requests(&previews, true);
    assert!(forced[0].force && forced[0].remove_agent_ids.is_empty());
    assert!(!forced[1].force);
    assert_eq!(forced[1].remove_agent_ids, ["claude-code"]);
}

#[test]
fn clear_confirmation_scopes_copies_and_wildcards_and_handles_recovery_only() {
    use skillport_core::services::central_skills::ClearCentralPreview;
    let mut p:ClearCentralPreview = serde_json::from_value(serde_json::json!({
        "previewId":"preview1", "targetKind":"local", "centralRoot":"/central", "skillIds":[],
        "skillPreviewFailed":[], "agentSummaries":[
            {"agentId":"copies","linkCount":0,"copyCount":1,"orphanLinkCount":0},
            {"agentId":"links","linkCount":1,"copyCount":0,"orphanLinkCount":0}
        ],
        "projectLinks":[{"key":"project", "path":"/project", "ownerKind":"project","ownerId":"p","dangling":false}],
        "orphanLinks":[], "untrackedCentralEntries":[], "projectLinkCount":1,
        "orphanLinkCount":8, "untrackedCentralEntryCount":3, "skippedUnmanagedCount":0,
        "pendingRecoveryCount":0, "sweepWarnings":[], "truncated":true
    })).unwrap();
    let mut form = actions::Clear::default();
    assert!(form.request(&p, "", "").is_none());
    assert!(form.request(&p, "clear", "clear central").is_none());
    assert_eq!(form.residue(&p), 12);
    assert!(form
        .request(&p, " CLEAR CENTRAL ", "clear central")
        .unwrap()
        .remove_copy_agent_ids
        .is_empty());
    form.copies
        .extend(["copies".into(), "links".into(), "elsewhere".into()]);
    form.include[2] = false;
    let request = form.request(&p, "确认", "确认").unwrap();
    assert_eq!(request.preview_id, "preview1");
    assert_eq!(request.remove_copy_agent_ids, ["copies"]);
    assert_eq!(request.project_link_keys, ["project"]);
    assert_eq!(request.orphan_link_keys, ["*"]);
    assert!(request.untracked_entry_keys.is_empty());
    form.include = [false; 3];
    assert!(form.request(&p, "确认", "确认").is_none());
    p.pending_recovery_count = 1;
    assert!(form.request(&p, "确认", "确认").is_some());
    p.skill_ids.push("demo".into());
    assert_eq!(
        form.request(&p, "确认", "确认").unwrap().skill_ids,
        ["demo"]
    );
}

fn sample() -> Vec<Row> {
    let mut alpha = skill("skill10");
    alpha.repository = Some(repo("one", "B"));
    alpha.tags = vec![tag("b", "Beta"), tag("a", "Alpha")];
    alpha.linked_agents = vec!["claude-code".into(), "codex".into()];
    alpha.shared_root_agents = vec!["codex".into(), "cursor".into()];
    let mut beta = skill("skill2");
    beta.repository = Some(repo("two", "A"));
    beta.tags = vec![tag("a", "Alpha")];
    beta.updated_at.clear();
    beta.scanned_at = "2026-05-01".into();
    let mut gamma = skill("extra");
    gamma.is_source_unknown = true;
    vec![
        Row::new(alpha, Some(SkillUpdateStatus::UpdateAvailable), false),
        Row::new(beta, Some(SkillUpdateStatus::UpToDate), true),
        Row::new(gamma, None, false),
    ]
}

#[test]
fn grouping_preserves_order_and_repeats_tagged_rows_without_mutating_the_data() {
    use crate::shell::palette::GroupByMode::*;
    let mut rows = sample();
    let ids = [2, 1, 0];
    let groups = |mode| {
        group(&rows, &ids, mode)
            .into_iter()
            .map(|g| g.indices)
            .collect::<Vec<_>>()
    };
    assert_eq!(groups(None), [vec![2, 1, 0]]);
    assert_eq!(groups(Tag), [vec![1, 0], vec![0], vec![2]]);
    assert_eq!(groups(Owner), [vec![1], vec![0], vec![2]]);
    assert_eq!(groups(Status), [vec![0], vec![1], vec![2]]);
    assert_eq!(groups(Repository).last(), Some(&vec![2]));
    rows[0].skill.repository.as_mut().unwrap().source_type = "local".into();
    assert_eq!(group(&rows, &ids, Owner)[1].title, Title::Local);
    assert_eq!(group(&[], &[], None).len(), 1);
    let unknown = rows[0].skill.repository.as_mut().unwrap();
    unknown.is_unknown = true;
    assert!(
        !matches!(group(&rows, &[0], Repository)[0].title, Title::Name(_)),
        "the built-in repository must use a translated label, never its database seed"
    );
}

#[test]
fn repository_tree_matches_owner_or_repo_and_sorts_pinned_first_hiding_empty_unknowns() {
    use skillport_core::db::SkillRepositoryWithStats;
    let mut repos = Vec::new();
    for (id, owner) in [
        ("one", "B"),
        ("alpha", "A"),
        ("pin", "A"),
        ("unknown", ""),
        ("local", ""),
        ("none", ""),
    ] {
        let mut repository = repo(id, owner);
        repository.pinned = id == "pin";
        repository.is_unknown = id == "unknown";
        if matches!(id, "unknown" | "local") {
            repository.owner = None;
            repository.source_type = "local".into();
        }
        repos.push(SkillRepositoryWithStats {
            repository,
            skill_count: 1,
            unknown_skill_count: 0,
        });
    }
    let ids = |word| {
        repositories(&repos, word)
            .into_iter()
            .flat_map(|g| g.indices)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(""), [2, 1, 0, 5, 4]);
    assert_eq!(ids("B/skills"), [0]);
    assert_eq!(ids("pin"), [2]);
    assert_eq!(ids("local"), [4]);
    assert!(ids("unknown").is_empty());
    repos[3].unknown_skill_count = 3;
    assert_eq!(repositories(&repos, "unknown")[0].total, 3);
    assert!(repositories(&[], "").is_empty());
}

#[test]
fn filters_combine_smart_and_tag_or_with_repo_search_and_installed() {
    let rows = sample();
    let tags = vec![tag("a", "Alpha"), tag("b", "Beta"), tag("unused", "Unused")];
    let project = |view: View| project(&rows, &tags, &view, 0);
    let mut view = View::parse("q=skill&repos=one&tags=ai-review,b,stale");
    let hit = project(view.clone());
    assert_eq!(hit.matches, [0]);
    assert_eq!(hit.counts.repositories["all"], 2);
    assert_eq!(hit.counts.repositories["two"], 1);
    assert_eq!(hit.counts.tags["a"], 1);
    assert_eq!(hit.counts.tags["unused"], 0);
    assert_eq!(hit.counts.smart, [3, 1, 1, 1]);
    view.repo = None;
    view.tags.clear();
    assert_eq!(project(view.clone()).matches, [1, 0]);
    assert_eq!(
        project(View::parse("q=Alpha&sort=updatedAt:desc")).matches,
        [1, 0]
    );
    assert_eq!(
        project(View::parse("tags=updates,uncategorized")).matches,
        [2, 0]
    );
    assert_eq!(project(View::parse("repos=unassigned")).matches, [2]);
    assert_eq!(
        project(View::parse("sort=installedPlatformCount:desc")).matches,
        [0, 2, 1]
    );
    assert_eq!(rows[0].installed.len(), 3);
    for installed in [
        Installed::Any,
        Installed::Platform("universal-agents".into()),
        Installed::Platform("cursor".into()),
    ] {
        view.installed = installed;
        assert_eq!(project(view.clone()).matches, [0]);
    }
    assert_eq!(project(View::parse("q=skill+owner:B")).matches, [0]);
    assert_eq!(super::project(&[], &tags, &view, 0).counts.smart, [0; 4]);
}

#[test]
fn saved_views_match_exact_legacy_urlsearchparams_and_trim_selections() {
    use crate::ui::skill_card::Presentation;
    let default = View::parse("");
    assert_eq!(default.presentation, Presentation::Grid);
    assert_eq!(default.encode(), "");
    assert_eq!(View::parse("view=foo&group=bar&sort=bogus:asc"), default);
    let mut view = View::parse("?q=tag:editor+paper&repos=, r1 , ,r2&tags=t1,t2&view=list&density=compact&group=tag&sort=updatedAt:desc&savedView=v1");
    assert_eq!(view.repo.as_deref(), Some("r1"));
    assert_eq!(view.tags, ["t1", "t2"]);
    assert_eq!(view.sort, Sort::Updated);
    assert!(view.descending);
    assert_eq!(view.encode(), "q=tag%3Aeditor+paper&repos=r1&tags=t1%2Ct2&view=list&density=compact&group=tag&sort=updatedAt%3Adesc&savedView=v1");
    assert_eq!(View::parse(&view.encode()), view);
    assert_eq!(
        View::parse("sort=installedPlatformCount:desc").sort,
        Sort::Installed
    );
    view.q = r#"tag:"a b" source:manual -source:local other"#.into();
    view.set_source(Some("github"));
    assert_eq!(view.q, r#"tag:"a b" other source:github"#);
    view.set_source(None);
    assert_eq!(view.q, r#"tag:"a b" other"#);
}

#[test]
fn projection_keeps_inclusive_age_boundaries_negation_and_unicode_names() {
    let mut rows = sample();
    rows[0].skill.tags[0].name = "Éditeur".into();
    rows[0].updated = Some(0);
    rows[1].updated = Some(-1);
    rows[2].updated = None;
    for (q, expected) in [
        ("tag:ÉDIT updated:<=1D", vec![0]),
        ("updated:>=24h", vec![1]),
        ("-updated:1440m", vec![2, 1]),
        ("updated:invalid", vec![]),
        ("-updated:invalid", vec![2, 1, 0]),
        ("updated:18446744073709551615d", vec![1, 0]),
    ] {
        let mut view = View::parse("");
        view.q = q.into();
        let result = project(&rows, &[], &view, 86_400_000);
        assert_eq!(result.matches, expected, "{q}");
        assert_eq!(result.counts.repositories["all"], 3);
        assert_eq!(result.counts.tags["a"], 2);
    }
}

#[test]
fn matches_structured_search_with_tags_sources_status_time_and_negation() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-04-18T00:00:00Z")
        .unwrap()
        .timestamp_millis();
    let mut data = skill("test");
    data.tags.push(tag("t1", "Editor"));
    data.repository = Some(repo("r1", "anthropics"));
    data.linked_agents.push("claude-code".into());
    data.shared_root_agents.push("codex-cli".into());
    let item = Row::new(data.clone(), Some(SkillUpdateStatus::UpdateAvailable), true);
    for expression in [
        "",
        "free text only",
        "tag:editor owner:anthropics",
        "tag:t1 tag:dit",
        "repo:anthropics/* repo:anthropics/skills repo:r1 repo:kill",
        "source:github has:source -source:local",
        "has:update has:ai-review",
        "platform:claude-code platform:codex-cli",
        "updated:<7d created:>2025-01-01",
        "created:2026-04-17 updated:>=2026-04 created:>2025",
        "updated:<=24h -updated:>1440m",
    ] {
        assert!(
            query::Query::parse(expression).matches_filters(&item, now),
            "{expression}"
        );
    }
    for expression in [
        "-tag:editor",
        "tag:editor owner:other",
        "repo:other/*",
        "platform:cursor",
        "has:no-tag",
        "source:local",
        "-has:source",
        "created:garbage",
        "updated:<1h",
    ] {
        assert!(
            !query::Query::parse(expression).matches_filters(&item, now),
            "{expression}"
        );
    }
    data.tags.clear();
    data.repository = None;
    data.created_at = "2024-08-08T00:00:00Z".into();
    data.updated_at = "2026-03-18T00:00:00Z".into();
    let local = Row::new(data.clone(), None, false);
    assert!(query::Query::parse("source:local has:no-tag -has:source -has:update -has:ai-review -updated:<7d -created:>2025-01-01").matches_filters(&local, now));
    data.tags.push(tag("uncategorized", "Other"));
    data.repository = Some(repo("r2", "other"));
    data.is_source_unknown = true;
    assert!(
        query::Query::parse("source:local has:uncategorized -has:source")
            .matches_filters(&Row::new(data, None, false), now)
    );
}
