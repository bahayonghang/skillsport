use super::*;
use gpui::{AppContext as _, Entity, TestAppContext};
use skillport_core::services::usage::{
    aggregate::*, ProviderHealth, RefreshSummary, UsageSkillMatchStatus,
};

struct Script(async_channel::Sender<(String, Request, async_channel::Sender<IpcResult<Reply>>)>);
impl Source for Script {
    fn call(&self, target: String, request: Request) -> CoreFuture<Reply> {
        let (tx, rx) = async_channel::bounded(1);
        self.0.try_send((target, request, tx)).unwrap();
        Box::pin(async move { rx.recv().await.unwrap_or_else(|_| Err(task_error())) })
    }
}
fn page(n: usize) -> UsagePageSnapshot {
    let top_skills = (0..n)
        .map(|i| SkillUsageSummary {
            skill: format!("row{i}"),
            count: 1,
            projects: 1,
            sessions: 1,
            last_used_ms: i as i64,
            match_status: UsageSkillMatchStatus::Matched,
            resolved_skill_id: Some(i.to_string()),
            static_token_estimate: None,
            static_byte_count: None,
        })
        .collect();
    UsagePageSnapshot {
        overview: UsageOverview {
            kpis: UsageKpis {
                total_calls: n as i64,
                ..Default::default()
            },
            top_skills,
            heatmap: vec![],
            last_scan_ms: Some(1000 + n as i64),
        },
        recent: vec![RecentSkillCall {
            skill: format!("row{n}"),
            timestamp_ms: 5,
            session_id: String::new(),
            project: String::new(),
            source: "Claude".into(),
            match_status: UsageSkillMatchStatus::Unmatched,
            resolved_skill_id: None,
        }],
        providers: ["Claude", "Codex"]
            .into_iter()
            .map(|p| ProviderHealth {
                display_name: p.into(),
                provider_id: p.into(),
                available: true,
                call_count: n as i64,
                scanned_at_ms: 0,
            })
            .collect(),
    }
}
fn refresh(n: usize) -> UsageRefreshResult {
    let page = page(n);
    UsageRefreshResult {
        summary: RefreshSummary {
            cached: false,
            calls_written: 0,
            providers_available: 2,
            scanned_at_ms: 1,
        },
        overview: page.overview,
        recent: page.recent,
        providers: page.providers,
        scope: UsageScopeInfo {
            target_id: "local".into(),
            is_remote: false,
            label: "Local".into(),
            remote_reachable: true,
        },
        used_cached_data: false,
        scanning: true,
        refresh_error: None,
    }
}
fn wait(cx: &mut TestAppContext, m: &Entity<UsageModel>, ready: impl Fn(&UsageModel) -> bool) {
    for _ in 0..500 {
        cx.run_until_parked();
        if m.read_with(cx, |m, _| ready(m)) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("usage did not settle")
}

#[gpui::test]
fn refresh_and_background_publish_full_snapshots_for_the_latest_intent(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (tx, rx) = async_channel::unbounded();
    let model = cx.new(|_| UsageModel::new(Arc::new(Script(tx))));
    let request = |expected: Request| {
        let (target, request, tx) = rx.try_recv().unwrap();
        assert_eq!(target, "local");
        assert_eq!(request, expected);
        tx
    };
    model.update(cx, |m, cx| m.enter("local", 0, cx));
    request(Request::Refresh(false, None))
        .try_send(Ok(Reply::Refresh(Box::new(refresh(51)))))
        .unwrap();
    wait(cx, &model, |m| m.page.is_some());
    request(Request::Unused(None))
        .try_send(Ok(Reply::Unused(UnusedSkillsReport {
            central: vec![],
            platforms: vec![],
        })))
        .unwrap();
    wait(cx, &model, |m| m.unused.is_some());
    let claude = Some("Claude".to_string());
    let codex = Some("Codex".to_string());
    model.update(cx, |m, cx| {
        assert!(m.scanning);
        m.enter("local", 300_000, cx);
        assert!(rx.is_empty());
        m.enter("local", 302_000, cx);
        m.select(claude.clone(), cx);
        m.select(codex.clone(), cx);
        assert_eq!(m.page.as_ref().unwrap().overview.top_skills.len(), 51);
        assert!(m.source.is_none());
    });
    let stale = request(Request::Refresh(false, None));
    let old = request(Request::Page(claude));
    let pending = request(Request::Page(codex.clone()));
    model.update(cx, |m, cx| {
        m.scan_completed("other", cx);
        assert!(rx.is_empty());
        m.scan_completed("local", cx);
    });
    request(Request::Page(codex.clone()))
        .try_send(Ok(Reply::Page(page(144))))
        .unwrap();
    wait(cx, &model, |m| m.source == codex);
    let _unused = request(Request::Unused(codex.clone()));
    model.update(cx, |m, _| {
        assert!(!m.loading && !m.scanning);
        let p = m.page.as_ref().unwrap();
        assert_eq!(p.overview.top_skills.len(), 144);
        assert_eq!(p.providers[0].call_count, 144);
        assert_eq!(p.recent[0].skill, "row144");
    });
    let _ = old.try_send(Ok(Reply::Page(page(2))));
    let _ = pending.try_send(Ok(Reply::Page(page(5))));
    stale
        .try_send(Ok(Reply::Refresh(Box::new(refresh(3)))))
        .unwrap();
    wait(cx, &model, |_| !rx.is_empty());
    let mut absent = page(1);
    absent.providers[1].call_count = 0;
    request(Request::Page(codex))
        .try_send(Ok(Reply::Page(absent)))
        .unwrap();
    wait(cx, &model, |_| !rx.is_empty());
    request(Request::Page(None))
        .try_send(Ok(Reply::Page(page(1000))))
        .unwrap();
    wait(cx, &model, |m| m.source.is_none());
    model.update(cx, |m, _| {
        assert_eq!(m.page.as_ref().unwrap().overview.top_skills.len(), 1000);
        assert!(!m.refreshing && !m.loading && !m.scanning);
    });
}

#[gpui::test]
fn details_belong_to_the_committed_source_and_target_errors_cannot_republish(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    let (tx, rx) = async_channel::unbounded();
    let model = cx.new(|_| UsageModel::new(Arc::new(Script(tx))));
    let request = |target: &str, expected: Request| {
        let (id, request, tx) = rx.try_recv().unwrap();
        assert_eq!(target, id);
        assert_eq!(request, expected);
        tx
    };
    model.update(cx, |m, cx| m.enter("local", 0, cx));
    request("local", Request::Refresh(false, None))
        .try_send(Ok(Reply::Refresh(Box::new(refresh(51)))))
        .unwrap();
    wait(cx, &model, |m| m.page.is_some());
    let unused = request("local", Request::Unused(None));
    let claude = Some("Claude".to_string());
    model.update(cx, |m, cx| {
        m.select(claude.clone(), cx);
        m.detail("unknown".into(), cx);
    });
    let page_read = request("local", Request::Page(claude.clone()));
    let old = request("local", Request::Detail("unknown".into(), None));
    page_read.try_send(Ok(Reply::Page(page(1000)))).unwrap();
    wait(cx, &model, |m| m.source == claude);
    let _ = old.try_send(Err(task_error()));
    let _ = unused.try_send(Err(task_error()));
    let _unused = request("local", Request::Unused(claude.clone()));
    model.update(cx, |m, cx| {
        assert!(m.detail.is_none());
        m.detail("row1".into(), cx);
    });
    request("local", Request::Detail("row1".into(), claude.clone()))
        .try_send(Err(task_error()))
        .unwrap();
    wait(cx, &model, |m| matches!(&m.detail, Some((_, Some(Err(_))))));
    model.update(cx, |m, cx| {
        m.close_detail(cx);
        m.refresh(true, cx);
    });
    request("local", Request::Refresh(true, claude.clone()))
        .try_send(Err(task_error()))
        .unwrap();
    wait(cx, &model, |m| m.cached && m.error.is_some());
    model.update(cx, |m, cx| {
        assert_eq!(m.page.as_ref().unwrap().overview.top_skills.len(), 1000);
        m.select(None, cx);
        m.enter("lab", 1, cx);
        assert!(
            !m.loading
                && m.refreshing
                && m.page.is_none()
                && m.source.is_none()
                && m.unused.is_none()
                && m.error.is_none()
        );
    });
    let _ = request("local", Request::Page(None)).try_send(Err(task_error()));
    let mut remote = refresh(144);
    remote.scope = UsageScopeInfo {
        target_id: "lab".into(),
        is_remote: true,
        label: "Lab".into(),
        remote_reachable: false,
    };
    remote.used_cached_data = true;
    remote.refresh_error = Some("unreachable".into());
    request("lab", Request::Refresh(true, None))
        .try_send(Ok(Reply::Refresh(Box::new(remote))))
        .unwrap();
    wait(cx, &model, |m| m.page.is_some());
    model.read_with(cx, |m, _| {
        assert!(m.cached && !m.scope.as_ref().unwrap().remote_reachable && m.error.is_none());
        assert_eq!(m.page.as_ref().unwrap().overview.top_skills.len(), 144);
    });
}

#[gpui::test]
fn unlink_removes_only_selected_writable_rows_and_retries_failures_on_the_original_target(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    let (tx, rx) = async_channel::unbounded();
    let model = cx.new(|_| UsageModel::new(Arc::new(Script(tx))));
    let install = |agent: &str, row: &str, kind: &str| UnusedPlatformInstall {
        agent_id: agent.into(),
        row_id: Some(row.into()),
        skill_id: format!("{agent}-id"),
        source_kind: Some(kind.into()),
        link_type: "copy".into(),
        is_read_only: false,
        has_pending_recovery: false,
        installed_path: String::new(),
    };
    let item = UnusedSkillEntry {
        name: "review".into(),
        origin: UnusedSkillOrigin::Platform,
        status: UnusedSkillStatus::NeverUsed,
        match_status: UsageSkillMatchStatus::Unmatched,
        installs: vec![
            install("a", "p", "plugin"),
            install("a", "user-a", "user"),
            install("b", "user-b", "user"),
        ],
        agents: vec![],
        installed_path: None,
        skill_id: None,
        call_count: 0,
        last_used_ms: None,
        static_byte_count: None,
        static_token_estimate: None,
    };
    model.update(cx, |m, cx| m.enter("local", 0, cx));
    rx.try_recv()
        .unwrap()
        .2
        .try_send(Ok(Reply::Refresh(Box::new(refresh(1)))))
        .unwrap();
    wait(cx, &model, |m| m.page.is_some());
    rx.try_recv()
        .unwrap()
        .2
        .try_send(Ok(Reply::Unused(UnusedSkillsReport {
            central: vec![],
            platforms: vec![item],
        })))
        .unwrap();
    wait(cx, &model, |m| m.unused.is_some());
    model.update(cx, |m, cx| {
        m.open_unlink(&m.unused.clone().unwrap().platforms[0], cx);
        m.confirm(cx);
        assert!(rx.is_empty());
        m.choose(None, cx);
        assert_eq!(m.dialog.as_ref().unwrap().selected.len(), 2);
        m.confirm(cx);
        assert_eq!(m.dialog.as_ref().unwrap().pending.len(), 2);
    });
    let request = |agent: &str| {
        let (id, req, tx) = rx.try_recv().unwrap();
        assert_eq!(id, "local");
        assert_eq!(
            req,
            Request::Unlink(Install {
                agent: agent.into(),
                skill: format!("{agent}-id"),
                row: Some(format!("user-{agent}"))
            })
        );
        tx
    };
    let a = request("a");
    assert!(rx.is_empty());
    a.try_send(Ok(Reply::Removed)).unwrap();
    wait(cx, &model, |m| {
        m.dialog.as_ref().unwrap().pending.len() == 1
    });
    request("b").try_send(Err(task_error())).unwrap();
    wait(cx, &model, |m| {
        m.dialog.as_ref().unwrap().pending.is_empty()
    });
    assert_eq!(rx.try_recv().unwrap().1, Request::Unused(None));
    model.update(cx, |m, cx| {
        let d = m.dialog.as_ref().unwrap();
        assert_eq!(d.selected.len(), 1);
        assert_eq!(d.errors.len(), 1);
        m.confirm(cx);
        m.enter("lab", 1, cx);
        assert!(m.dialog.is_none());
    });
    let _ = request("b").try_send(Ok(Reply::Removed));
    assert_eq!(rx.try_recv().unwrap().1, Request::Refresh(true, None));
    assert!(rx.is_empty());
}

#[gpui::test]
fn events_do_not_rescan_hidden_targets_or_duplicate_a_switch(cx: &mut TestAppContext) {
    use crate::launch::{dispatch, shell_channel, LaunchRouter, ShellConsumers};
    use crate::models::import_intent::ImportIntentModel;
    use skillport_core::events::CoreEvent;
    cx.executor().allow_parking();
    let (tx, rx) = async_channel::unbounded();
    let model = cx.new(|_| UsageModel::new(Arc::new(Script(tx))));
    let (sender, receiver) = shell_channel();
    let router = LaunchRouter::new(sender);
    let consumers = ShellConsumers {
        import_intents: cx.new(|_| ImportIntentModel::default()),
        projects: None,
        startup: None,
        skills_cli: None,
        central: None,
        usage: Some(model.clone()),
    };
    let send = |cx: &mut TestAppContext, event| {
        router.event_sink().emit(event);
        let msg = receiver.try_recv().unwrap();
        cx.update(|cx| dispatch(msg, &router, &consumers, cx));
    };
    send(
        cx,
        CoreEvent::UsageTargetChanged {
            target_id: "local".into(),
        },
    );
    assert!(rx.is_empty());
    model.update(cx, |m, cx| m.enter("local", 0, cx));
    let stale = rx.try_recv().unwrap();
    send(
        cx,
        CoreEvent::UsageScanCompleted {
            target_id: "lab".into(),
        },
    );
    assert!(rx.is_empty());
    send(
        cx,
        CoreEvent::UsageScanCompleted {
            target_id: "local".into(),
        },
    );
    assert_eq!(rx.try_recv().unwrap().1, Request::Page(None));
    model.update(cx, |m, cx| m.switching(Some("lab"), cx));
    send(
        cx,
        CoreEvent::UsageTargetChanged {
            target_id: "lab".into(),
        },
    );
    model.update(cx, |m, cx| m.enter("lab", 0, cx));
    let (target, request, _) = rx.try_recv().unwrap();
    assert_eq!(target, "lab");
    assert_eq!(request, Request::Refresh(true, None));
    let _ = stale.2.try_send(Err(task_error()));
    assert!(rx.is_empty());
}

#[gpui::test]
fn offline_without_a_snapshot_shows_retry_instead_of_zero_statistics(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (tx, rx) = async_channel::unbounded();
    let model = cx.new(|_| UsageModel::new(Arc::new(Script(tx))));
    model.update(cx, |m, cx| m.enter("lab", 0, cx));
    let mut remote = refresh(0);
    remote.scope = UsageScopeInfo {
        target_id: "lab".into(),
        is_remote: true,
        label: "Lab".into(),
        remote_reachable: false,
    };
    remote.refresh_error = Some("unreachable".into());
    remote.overview.last_scan_ms = None;
    rx.try_recv()
        .unwrap()
        .2
        .try_send(Ok(Reply::Refresh(Box::new(remote))))
        .unwrap();
    wait(cx, &model, |m| !m.refreshing);
    model.update(cx, |m, cx| {
        assert!(m.page.is_none() && !m.cached && m.error.is_some());
        m.refresh(true, cx);
    });
    assert_eq!(rx.try_recv().unwrap().1, Request::Refresh(true, None));
}

#[gpui::test]
fn a_background_read_reports_its_failure_when_there_are_no_rows_to_keep(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (tx, rx) = async_channel::unbounded();
    let model = cx.new(|_| UsageModel::new(Arc::new(Script(tx))));
    let answer = |expected: Request, reply: IpcResult<Reply>| {
        let (_, request, tx) = rx.try_recv().unwrap();
        assert_eq!(request, expected);
        tx.try_send(reply).unwrap();
    };
    let report = || {
        Ok(Reply::Unused(UnusedSkillsReport {
            central: vec![],
            platforms: vec![],
        }))
    };
    let codex = Some("Codex".to_string());
    model.update(cx, |m, cx| m.enter("local", 0, cx));
    answer(
        Request::Refresh(false, None),
        Ok(Reply::Refresh(Box::new(refresh(3)))),
    );
    wait(cx, &model, |m| m.page.is_some());
    answer(Request::Unused(None), report());
    model.update(cx, |m, cx| m.select(codex.clone(), cx));
    answer(Request::Page(codex.clone()), Ok(Reply::Page(page(2))));
    wait(cx, &model, |m| m.source == codex);
    answer(Request::Unused(codex.clone()), report());
    wait(cx, &model, |m| m.unused.is_some());

    // The scan finds no calls of Codex any more, so all platforms take over,
    // and their report cannot be read.
    model.update(cx, |m, cx| m.scan_completed("local", cx));
    let mut absent = page(1);
    absent.providers[1].call_count = 0;
    answer(Request::Page(codex), Ok(Reply::Page(absent)));
    wait(cx, &model, |_| !rx.is_empty());
    answer(Request::Page(None), Ok(Reply::Page(page(1))));
    wait(cx, &model, |m| m.source.is_none());
    model.read_with(cx, |m, _| assert!(m.unused_loading));
    answer(Request::Unused(None), Err(task_error()));
    wait(cx, &model, |m| m.unused_error.is_some());
    model.read_with(cx, |m, _| assert!(!m.unused_loading));
}
