use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use gpui::{AppContext as _, Entity, TestAppContext};
use skillport_core::ipc_error::IpcError;

use super::{CentralList, CentralListState, CentralModel, CentralSkillSummary, CentralSource};

#[test]
fn central_job_ids_are_distinct_and_preserve_operation_prefixes() {
    let mut issued = std::collections::HashSet::new();
    for prefix in ["clear", "tag", "desktop-update", "bundle"] {
        for _ in 0..2 {
            let id = super::next_job_id(prefix);
            assert!(id.starts_with(&format!("{prefix}-")));
            assert!(issued.insert(id));
        }
    }
}

fn failure() -> IpcError {
    IpcError::new("internal.unexpected", "The operation failed.", true)
}

fn names(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

fn skills(items: &[&str]) -> Vec<CentralSkillSummary> {
    items
        .iter()
        .map(|item| {
            CentralSkillSummary::new(format!("id-{item}"), *item, Some(format!("{item} text")))
        })
        .collect()
}

#[test]
fn a_load_keeps_the_skill_summaries_for_search() {
    let mut list = CentralList::default();
    assert!(list.skills().is_none());
    let generation = list.begin_load();
    list.finish_load(generation, Ok(skills(&["alpha"])));
    let loaded = list.skills().expect("skills after a load").clone();
    assert_eq!(
        loaded.as_ref(),
        [CentralSkillSummary::new(
            "id-alpha",
            "alpha",
            Some("alpha text")
        )]
    );
    // A failed refresh keeps the last skills (the shown rows stay too).
    let generation = list.begin_load();
    list.finish_load(generation, Err(failure()));
    assert!(list
        .skills()
        .is_some_and(|kept| std::sync::Arc::ptr_eq(kept, &loaded)));
}

#[test]
fn starts_loading_and_applies_a_successful_load() {
    let mut list = CentralList::default();
    assert_eq!(list.state(), &CentralListState::Loading);
    let generation = list.begin_load();
    assert!(list.finish_load(generation, Ok(skills(&["alpha", "beta"]))));
    assert_eq!(
        list.state(),
        &CentralListState::Loaded(names(&["alpha", "beta"]).into())
    );
}

#[test]
fn a_failed_load_shows_the_error() {
    let mut list = CentralList::default();
    let generation = list.begin_load();
    assert!(list.finish_load(generation, Err(failure())));
    assert_eq!(list.state(), &CentralListState::Failed(failure()));
}

#[test]
fn a_stale_result_never_overwrites_a_newer_load() {
    let mut list = CentralList::default();
    let first = list.begin_load();
    let second = list.begin_load();
    assert!(list.finish_load(second, Ok(skills(&["new"]))));
    assert!(!list.finish_load(first, Ok(skills(&["old"]))));
    assert_eq!(
        list.state(),
        &CentralListState::Loaded(names(&["new"]).into())
    );
}

#[test]
fn a_refresh_keeps_rows_but_a_retry_after_failure_shows_loading() {
    let mut list = CentralList::default();
    let generation = list.begin_load();
    list.finish_load(generation, Ok(skills(&["kept"])));
    list.begin_load();
    assert_eq!(
        list.state(),
        &CentralListState::Loaded(names(&["kept"]).into())
    );

    let mut failed = CentralList::default();
    let generation = failed.begin_load();
    failed.finish_load(generation, Err(failure()));
    failed.begin_load();
    assert_eq!(failed.state(), &CentralListState::Loading);
}

fn counting_source(calls: Arc<AtomicUsize>) -> CentralSource {
    Arc::new(move || {
        let call = calls.fetch_add(1, Ordering::SeqCst) + 1;
        Box::pin(async move {
            // Needs the tokio reactor: proves the source runs on the core runtime.
            tokio::time::sleep(Duration::from_millis(5)).await;
            let skill=serde_json::from_value(serde_json::json!({
                "id":format!("id-{call}"),"uid":"test","name":format!("skill-{call}"),
                "file_path":"/skill","is_central":true,"scanned_at":"","created_at":"","updated_at":"",
                "linked_agents":[],"shared_root_agents":[],"tags":[],"is_source_unknown":false
            })).unwrap();
            Ok(super::Library {
                rows: vec![crate::views::central::Row::new(skill, None, false)],
                ..Default::default()
            })
        })
    })
}

fn wait_for_loaded(model: &Entity<CentralModel>, cx: &mut TestAppContext) -> CentralListState {
    for _ in 0..500 {
        cx.run_until_parked();
        let state = model.read_with(cx, |model, _| model.state().clone());
        if !matches!(state, CentralListState::Loading) {
            return state;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("central list never left Loading");
}

#[gpui::test]
fn model_loads_names_through_the_bridge(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let calls = Arc::new(AtomicUsize::new(0));
    let source = counting_source(calls.clone());
    let model = cx.new(|cx| CentralModel::new(source, cx));

    assert_eq!(
        wait_for_loaded(&model, cx),
        CentralListState::Loaded(names(&["skill-1"]).into())
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[gpui::test]
fn target_reload_replaces_a_preload_waiting_for_recovery(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let init = CentralModel::preload(crate::core_state::CoreState::pending());
    let model = cx.new(init);
    cx.run_until_parked();
    assert_eq!(
        model.read_with(cx, |m, _| m.state().clone()),
        CentralListState::Loading
    );
    let calls = Arc::new(AtomicUsize::new(0));
    model.update(cx, |model, cx| {
        model.source = counting_source(calls.clone());
        model.reload_for_target(cx);
    });
    assert_eq!(
        wait_for_loaded(&model, cx),
        CentralListState::Loaded(names(&["skill-1"]).into())
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[gpui::test]
fn model_reports_a_failing_source(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source: CentralSource = Arc::new(|| Box::pin(async { Err(failure()) }));
    let model = cx.new(|cx| CentralModel::new(source, cx));

    assert_eq!(
        wait_for_loaded(&model, cx),
        CentralListState::Failed(failure())
    );
}

#[gpui::test]
fn core_source_reads_names_from_a_fresh_database(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().expect("temp dir");
    let source = super::core_source(crate::core_state::CoreState::new(
        dir.path().join("db.sqlite"),
    ));
    let model = cx.new(|cx| CentralModel::new(source, cx));

    // A new database migrates, seeds agents and has no Central skills yet.
    assert_eq!(
        wait_for_loaded(&model, cx),
        CentralListState::Loaded(Vec::<String>::new().into())
    );
}
