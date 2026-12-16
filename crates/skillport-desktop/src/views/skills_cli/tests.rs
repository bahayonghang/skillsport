use super::*;

#[test]
fn updates_are_pinned() {
    use skillport_core::services::skills_cli::SkillsCliUpdateStatus::*;
    let skills = [
        skill("a", "org/repo", &[State::ManagedLink]),
        skill("b", "org/repo", &[State::DirectCopy]),
        skill("c", "org/other", &[State::Missing]),
    ];
    let mut rows = skills
        .iter()
        .map(|s| {
            serde_json::from_value::<UpdateRow>(serde_json::json!({
    "skillName":s.name,"repositoryKey":s.source,"skillPath":s.canonical_path,
    "status":"update_available","pendingRevisionSha":"pending","pendingUpstreamDigest":"digest",
    "installedRevisionSha":"installed","installedLocalDigest":"local",
    "isStale":false,"blockers":[],"changeSummary":[],"argvPreview":["--force","--keep-links","safe"]
})).unwrap()
        })
        .collect::<Vec<_>>();
    let names = skills
        .iter()
        .map(|s| s.name.clone())
        .collect::<HashSet<_>>();
    let requests = apply_groups(&skills, &rows, &names, false, false);
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].0, "org/repo");
    let item = &requests[0].1[0];
    assert_eq!(
        item.expected_installed_local_digest.as_deref(),
        Some("local")
    );
    assert_eq!(item.expected_pending_revision, "pending");
    assert_eq!(requests[0].1.len(), 1);
    assert!(apply_groups(&skills, &rows, &names, false, true).is_empty());
    rows[0].status = BaselineRequired;
    rows[2].is_stale = true;
    assert!(apply_groups(&skills, &rows, &names, false, false).is_empty());
    assert_eq!(apply_groups(&skills, &rows, &names, true, false).len(), 1);
    assert_eq!(display_args(&rows[0]), "safe");
}

#[test]
fn export_omits_credentials_in_external_lock_metadata() {
    let mut row = skill("one", "ghp_invalid_fixture", &[]);
    row.source_url = Some("https://example.invalid/path/github_pat_invalid_fixture".into());
    let json = export(&[row], &[], None);
    assert!(json["skills"][0]["source"].is_null());
    assert!(json["skills"][0]["sourceUrl"].is_null());
}

#[test]
fn batch_and_export() {
    use State::*;
    let mut stale = skill("gone", "", &[Unavailable]);
    stale.placements[0].reason_code = Some("canonical_missing".into());
    let skills = vec![
        skill("a", "o/r", &[Missing, DirectCopy, ManagedLink]),
        stale,
        skill("off", "", &[Unavailable]),
        skill("none", "", &[]),
    ];
    assert_eq!(cleanup(&skills[1]), Some(true));
    assert_eq!(cleanup(&skills[2]), Some(false));
    assert_eq!(cleanup(&skills[3]), None);
    let names = HashSet::from(["off".to_string(), "a".to_string()]);
    let (links, skipped) = partition(&skills, &names, None, Mutation::Link);
    assert_eq!((links[0].skillport_agent_id.as_str(), skipped), ("0", 3));
    assert_eq!(
        partition(&skills, &names, None, Mutation::Unlink).0[0].skillport_agent_id,
        "2"
    );
    assert!(partition(&skills, &names, Some("1"), Mutation::Force)
        .0
        .is_empty());
    let mut targets = targets();
    targets.reverse();
    let json = export(&skills, &targets, Some(&names));
    assert_eq!(json["skills"][0]["name"], "a");
    assert_eq!(json["skills"][0]["placements"][0]["agentId"], "2");
    assert_eq!(json.as_object().unwrap().len(), 4);
    assert_eq!(json["skills"][0].as_object().unwrap().len(), 10);
    assert_eq!(
        json["skills"][0]["placements"][0]
            .as_object()
            .unwrap()
            .len(),
        3
    );
    assert!(!json.to_string().contains("private"));
    assert_eq!(export(&skills, &targets, None)["skillCount"], 4);
}

#[test]
fn install_preview_selection() {
    let t = targets();
    let mut session = Install {
        source: "owner/repo".into(),
        ..Default::default()
    };
    let skills = [skill("existing", "other/repo", &[])];
    assert!(!session.publish("different/repo", vec!["other".into()], &skills, &t));
    assert!(session.publish(
        "owner/repo",
        vec!["new skill".into(), "existing".into(), "new skill".into()],
        &skills,
        &t
    ));
    assert_eq!(session.names.len(), 1);
    assert_eq!(
        session.command("skills", &t),
        r#"npx skills add owner/repo -s "new skill" -g -a cli-1 -y"#
    );
    session.agents.insert("0".into());
    assert_eq!(session.selection(&t).unwrap().agents, ["0", "1"]);
    session.names.clear();
    assert!(session.selection(&t).is_none());
    let mut recent = (0..8).map(|n| format!("org/repo-{n}")).collect::<Vec<_>>();
    push_recent(&mut recent, "org/repo-3");
    push_recent(&mut recent, "org/repo-9");
    assert_eq!(recent.len(), 8);
    assert_eq!(&recent[..2], ["org/repo-9", "org/repo-3"]);
    assert!(recent_sources(Some(r#"["https://bad@github.com/o/r"]"#)).is_none());
    assert!(recent_sources(Some(r#"["o/r","o/r"]"#)).is_none());
}

fn skill(name: &str, source: &str, states: &[State]) -> Skill {
    let placements = states.iter().enumerate().map(|(n,state)|serde_json::json!({
        "agentId":n.to_string(),"displayName":n.to_string(),"state":state,"targetPath":"private"
    })).collect::<Vec<_>>();
    serde_json::from_value(serde_json::json!({
        "name":name,"canonicalPath":format!("/root/{name}"),"source":source,"installKind":"canonical",
        "agents":[],"sourceTypeBucket":"github","placements":placements
    })).unwrap()
}

fn targets() -> Vec<Target> {
    (0..3)
        .map(|n| Target {
            id: n.to_string(),
            display_name: format!("Agent {n}"),
            icon_name: None,
            cli_agent: format!("cli-{n}"),
            is_enabled: n != 2,
            default_selected: n == 1,
        })
        .collect()
}

#[test]
fn census_and_overlapping_groups_distinguish_linked_copy_and_enabled_missing() {
    use State::*;
    let skills = vec![
        skill("a", "org/repo", &[ManagedLink, Missing]),
        skill("b", "org/repo", &[DirectCopy, Conflict, Missing]),
        skill("c", "", &[Unavailable]),
    ];
    let targets = targets();
    let result = project(
        &skills,
        &targets,
        &Filter {
            group: Group::Status,
            ..Default::default()
        },
    );
    assert_eq!(
        result.census,
        Census {
            installed: 3,
            linked: 1,
            unlinked: 1,
            repositories: 1
        }
    );
    assert_eq!(
        result
            .groups
            .iter()
            .map(|g| g.rows.clone())
            .collect::<Vec<_>>(),
        [vec![0], vec![0], vec![1]]
    );
    let filter = Filter {
        query: " /ROOT/ ".into(),
        agent: Some("0".into()),
        group: Group::Platform,
        ..Default::default()
    };
    let by_platform = project(&skills, &targets, &filter);
    assert_eq!(by_platform.groups[0].rows, [0, 1]);
    assert_eq!(by_platform.groups[1].rows, [0]);
    let repo = project(
        &skills,
        &targets,
        &Filter {
            group: Group::Repository,
            ..Default::default()
        },
    );
    assert_eq!(repo.groups[0].rows, [0, 1]);
    assert_eq!(repo.groups[1].rows, [2]);
}
