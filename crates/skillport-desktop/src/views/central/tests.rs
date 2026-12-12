use super::*;
use skillport_core::db::{SkillRepository, SkillTag, SkillUpdateStatus};
use skillport_core::services::central_skills::SkillWithLinks;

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
