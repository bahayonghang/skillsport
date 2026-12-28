use super::*;
use crate::events::NoopEventSink;
use crate::operations::skill_update_inventory::retry_failed_writes;
use central_updates::write_fault::{Fault, INJECT};
use std::io::{Read, Seek};

async fn stage_failure(pool: &DbPool, home: &Path, ids: &[&str]) -> ForceSkillUpdateResult {
    let dir = home.join(".skillsmanage/skills/current");
    crate::test_support::seed_central_skill(pool, &dir, "current", "old").await;
    assign_test_repo(pool, "current", "skills/current").await;
    let snapshot = skill_snapshot(vec![(
        "skills/current/SKILL.md",
        b"---\nname: New\n---\nnew",
    )]);
    let cache = snapshots_cache_with(vec![(test_repo(), snapshot)]);
    INJECT
        .scope(
            Fault::Stage,
            force_update_central_skills_impl(
                pool,
                &CentralFs::Local,
                None,
                &http_client(),
                &cache,
                SnapshotCachePolicy::UseFresh,
                ForceSkillUpdateRequest {
                    skill_ids: ids.iter().map(|id| id.to_string()).collect(),
                    refresh_copy_installations: false,
                },
            ),
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn rejected_write_retries_keep_the_operation_command_and_correlation() {
    let home = TempDir::new().unwrap();
    let pool = setup_test_db_with_home(home.path()).await;
    let state = crate::test_support::app_state(pool.clone());
    let mut failed = stage_failure(&pool, home.path(), &["current"]).await;
    let reference = failed.failed.pop().unwrap().diagnostic.reference.unwrap();
    reference.revoke();
    for (selection, command) in [
        (RetryWrites::Apply(vec![]), "apply_skill_update_decisions"),
        (
            RetryWrites::ConfirmOverwrite(reference),
            "force_update_central_skills",
        ),
    ] {
        let log = Arc::new(tempfile::tempfile().unwrap());
        let subscriber = tracing_subscriber::fmt()
            .with_writer(log.clone())
            .with_ansi(false)
            .finish();
        let _guard = crate::test_support::capture_logs(subscriber);
        let error = retry_failed_writes(Arc::new(NoopEventSink), &state, "retry".into(), selection)
            .await
            .unwrap_err();
        let id = error.correlation_id.unwrap();
        let page = db::list_operation_logs(
            &pool,
            db::OperationLogFilter {
                operation_id: Some(id.clone()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.entries[0].action, command);
        assert_eq!(page.entries[0].status, "failed");
        let mut runtime = String::new();
        log.as_ref().rewind().unwrap();
        log.as_ref().read_to_string(&mut runtime).unwrap();
        let mut events = runtime
            .lines()
            .filter(|s| s.contains("IPC operation failed"));
        let event = events.next().unwrap();
        assert!(events.next().is_none());
        assert!(event.contains(&format!("command=\"{command}\"")), "{event}");
        assert!(event.contains(&id));
        assert!(event.contains("target_kind=\"local\""));
    }
}
