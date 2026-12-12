use super::*;
use serde_json::json;

#[test]
fn groups_repository_plugin_local_unknown_with_sorted_filtered_rows() {
    let rows = Rows::new(vec![
        SkillForAgent {
            source_kind: None,
            file_path: String::new(),
            dir_path: String::new(),
            ..skill("unknown")
        },
        skill("local"),
        SkillForAgent {
            source_kind: Some("plugin".into()),
            source_root: Some(r"D:\plugins\cache\team\extension\v2".into()),
            ..skill("tools")
        },
        SkillForAgent {
            repository: Some(repo("core", "")),
            installed_at: Some("2026-01-04".into()),
            updated_at: Some("2026-01-02".into()),
            ..skill("tools10")
        },
        SkillForAgent {
            repository: Some(repo("core", "")),
            created_at: Some("2026-01-03".into()),
            scanned_at: "2026-01-05".into(),
            ..skill("tools2")
        },
    ]);
    assert_eq!(rows.counts(), [5, 3, 1], "unknown rows belong only to All");
    let mut view = View {
        grouped: true,
        ..View::default()
    };
    let page = rows.project(&view);
    assert_eq!(
        page.groups.iter().map(|g| &g.rows).collect::<Vec<_>>(),
        [&vec![4, 3], &vec![2], &vec![1], &vec![0]]
    );
    assert_eq!(page.groups[0].title, Title::Label("team/skills".into()));
    assert_eq!(page.groups[1].title, Title::Label("team/extension".into()));
    view.sort = Sort::Repository;
    assert_eq!(rows.project(&view).visible, [0, 1, 2, 4, 3]);
    view.query = "team".into();
    view.sort = Sort::Installed;
    assert_eq!(rows.project(&view).visible, [3, 4, 2]);
    view.sort = Sort::Updated;
    assert_eq!(rows.project(&view).visible, [4, 3, 2]);
    view.sort = Sort::Name;
    assert_eq!(rows.project(&view).visible, [3, 4, 2]);
    view.source = Source::Plugin;
    assert_eq!(rows.project(&view).visible, [2]);
}

#[test]
fn all_history_counts_break_ties_on_last_use_and_rank_per_group_by_row() {
    let mut rows = Rows::new(vec![
        skill("a"),
        skill("b"),
        skill("c"),
        skill("d"),
        skill("e"),
        SkillForAgent {
            id: "a".into(),
            name: "a".into(),
            source_kind: Some("plugin".into()),
            ..skill("duplicate")
        },
    ]);
    let mut view = View::default();
    assert_eq!(rows.project(&view).visible, [0, 5, 1, 2, 3, 4]);
    assert!(rows.project(&view).usage.is_empty());
    rows.history = Some(
        [("a", 2, 1), ("b", 5, 4), ("c", 5, 3), ("d", 5, 3)]
            .map(|(key, count, ms)| {
                (
                    key.to_owned(),
                    SkillUsageStat {
                        count,
                        last_used_ms: Some(ms),
                    },
                )
            })
            .into(),
    );
    let page = rows.project(&view);
    assert_eq!(page.visible, [1, 2, 3, 0, 5, 4]);
    assert_eq!(
        page.visible
            .iter()
            .map(|i| page.usage[i].rank)
            .collect::<Vec<_>>(),
        [Some(1), Some(2), Some(2), Some(4), Some(4), None]
    );
    view.ascending = true;
    view.grouped = true;
    let page = rows.project(&view);
    assert_eq!(page.visible, [4, 0, 5, 2, 3, 1]);
    assert_eq!(
        page.usage[&5],
        LifetimeUsage {
            count: 2,
            rank: Some(1)
        }
    );
    assert_eq!(page.usage[&0].rank, Some(4));
}

#[test]
fn batch_requires_writable_observations_and_maps_partial_errors_back_to_their_keys() {
    let mut rows = Rows::new(vec![
        skill("first"),
        SkillForAgent {
            id: "first".into(),
            ..skill("same-id")
        },
        SkillForAgent {
            source_kind: Some("plugin".into()),
            id: "first".into(),
            ..skill("plugin")
        },
        SkillForAgent {
            is_read_only: true,
            ..skill("locked")
        },
    ]);
    for key in ["plugin", "locked", "absent"] {
        assert!(rows.batch("claude-code", &["first", key]).is_none());
    }
    let batch = rows.batch("claude-code", &["first", "same-id"]).unwrap();
    assert_eq!(batch.ids(), ["first"]);
    assert_eq!(batch.requests()[1].row_id.as_deref(), Some("same-id"));
    assert_eq!(batch.failure_key("first", Some("same-id")), "same-id");
    assert!(batch.valid(
        &rows
            .items
            .iter()
            .map(|r| r.skill.clone())
            .collect::<Vec<_>>()
    ));
    rows.items[0].skill.is_read_only = true;
    assert!(!batch.valid(
        &rows
            .items
            .iter()
            .map(|r| r.skill.clone())
            .collect::<Vec<_>>()
    ));
    let plain = rows.batch("kiro", &["same-id"]).unwrap();
    assert_eq!(plain.requests()[0].row_id, None);
    assert_eq!(plain.failure_key("first", None), "same-id");
}

#[test]
fn most_covered_keeps_positive_ties_in_the_current_writable_results() {
    let rows = Rows::new(vec![
        skill("a"),
        skill("b"),
        skill("c"),
        skill("d"),
        SkillForAgent {
            source_kind: Some("plugin".into()),
            ..skill("plugin")
        },
    ]);
    let central = |key: &str, agents: &[&str], shared: &[&str]| {
        let skill = serde_json::from_value(json!({
            "id": key, "uid":key, "name":key, "file_path":"SKILL.md", "is_central":true,
            "scanned_at":"", "created_at":"", "updated_at":"", "tags":[],
            "is_source_unknown":false, "linked_agents":agents, "shared_root_agents":shared,
        }))
        .unwrap();
        crate::views::central::Row::new(skill, None, false)
    };
    let library = [
        central("a", &["kiro"], &["kiro", "claude-code"]),
        central("b", &["kiro", "codex"], &[]),
        central("c", &["kiro"], &[]),
        central("plugin", &["kiro", "codex", "claude-code"], &[]),
    ];
    assert_eq!(rows.most_covered(&[2, 1, 0, 4], &library), ["b", "a"]);
    assert_eq!(rows.most_covered(&[2, 3, 4], &library), ["c"]);
    assert!(rows.most_covered(&[3, 4], &library).is_empty());
}

fn skill(key: &str) -> SkillForAgent {
    serde_json::from_value(json!({
        "id":key, "row_id": key, "name":key, "dir_path": "tools", "file_path":"tools/SKILL.md",
        "link_type":"copy","install_origin":"","is_central":false, "scanned_at":"",
        "is_source_unknown":false, "is_read_only":false, "conflict_count":0,
        "source_kind":"user"
    }))
    .unwrap()
}

fn repo(id: &str, label: &str) -> SkillRepository {
    serde_json::from_value(json!({
        "id":id, "name":label, "source_type":"github", "owner":"team","repo":"skills",
        "pinned":false,"is_unknown":id=="unknown","created_at":"","updated_at":""
    }))
    .unwrap()
}

#[test]
fn navigation_counts_only_central_repositories_after_source_tabs_before_search() {
    let link = |id, repository| SkillForAgent {
        link_type: "symlink".into(),
        repository,
        ..skill(id)
    };
    let rows = vec![
        link("alpha", Some(repo("a", "Tools 10"))),
        link("beta", Some(repo("b", "Tools 2"))),
        link("gamma", Some(repo("b", "Tools 2"))),
        link("gone", Some(repo("unknown", "Missing"))),
        link("unassigned", None),
        SkillForAgent {
            install_origin: "skills_cli".into(),
            ..link("cli", None)
        },
        SkillForAgent {
            install_origin: "standalone".into(),
            ..link("external", Some(repo("a", "Tools 10")))
        },
        SkillForAgent {
            installed_at: Some("2020-09-12".into()),
            repository: Some(repo("b", "Tools 2")),
            ..skill("copy")
        },
        SkillForAgent {
            source_kind: Some("plugin".into()),
            ..link("plugin", None)
        },
    ];
    let rows = Rows::new(rows);
    let view = View {
        source: Source::User,
        origin: Origin::Repository("b".into()),
        query: "BETA".into(),
        ..View::default()
    };
    let page = rows.project(&view);
    assert_eq!(
        (
            page.nav.total,
            page.nav.central,
            page.nav.cli,
            page.nav.standalone
        ),
        (8, 5, 1, 2)
    );
    assert_eq!(page.nav.unassigned, 2);
    assert_eq!(
        page.nav.repos,
        [
            ("b".into(), "Tools 2".into(), 2),
            ("a".into(), "Tools 10".into(), 1)
        ]
    );
    assert_eq!(page.before_search, 2);
    assert_eq!(page.visible, [1]);
    for (origin, expected) in [
        (Origin::Cli, vec![5]),
        (Origin::Standalone, vec![7, 6]),
        (Origin::Unassigned, vec![3, 4]),
        (Origin::Central, vec![0, 1, 2, 3, 4]),
    ] {
        let page = rows.project(&View {
            source: Source::User,
            origin,
            ..View::default()
        });
        assert_eq!(page.visible, expected);
    }
}
