//! Isolated process. Redirect every agent before exercising the real linker.
use skillport_core::{db, events::NoopEventSink, operations::linker, paths, test_support};
use skillport_desktop::{
    core_state::CoreState,
    models::usage::{CoreSource, Reply, Request, Source},
    views::usage::targets,
};
use std::sync::Arc;

#[tokio::test]
async fn a_target_bound_unlink_removes_only_the_agent_copy() {
    let dir = tempfile::tempdir().unwrap();
    paths::set_app_data_dir_override(dir.path()).unwrap();
    let state = test_support::app_state(test_support::mem_pool().await);
    let pool = state.db.clone();
    for agent in db::get_all_agents(&pool).await.unwrap() {
        let root = if agent.id == "central" {
            paths::central_skills_dir()
        } else {
            dir.path().join(&agent.id)
        };
        test_support::set_agent_dir(&pool, &agent.id, &root).await;
    }
    let central = paths::central_skills_dir().join("alpha");
    test_support::seed_central_skill(&pool, &central, "alpha", "Fixture").await;
    linker::install_skill_to_agent(
        &state,
        "alpha".into(),
        "claude-code".into(),
        Some("copy".into()),
    )
    .await
    .unwrap();
    let copy = dir.path().join("claude-code/alpha/SKILL.md");
    assert!(copy.exists());
    let core = CoreState::pending();
    assert!(core.install(state));
    let source = CoreSource(core, Arc::new(NoopEventSink));
    let Reply::Unused(report) = source
        .call("local".into(), Request::Unused(None))
        .await
        .unwrap()
    else {
        panic!()
    };
    let t = targets(&report.central[0])
        .into_iter()
        .find(|t| t.id.agent == "claude-code")
        .unwrap();
    assert!(t.disabled.is_none());
    let req = Request::Unlink(t.id);
    assert!(source.call("another".into(), req.clone()).await.is_err());
    assert!(copy.is_file());
    assert!(matches!(
        source.call("local".into(), req).await,
        Ok(Reply::Removed)
    ));
    assert!(!copy.exists());
    assert!(central.join("SKILL.md").is_file());
    let Reply::Unused(report) = source
        .call("local".into(), Request::Unused(None))
        .await
        .unwrap()
    else {
        panic!()
    };
    assert!(!report.central[0]
        .agents
        .iter()
        .any(|a| a.agent_id == "claude-code"));
}
