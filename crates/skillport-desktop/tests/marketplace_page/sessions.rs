//! Deliberately reordered replies exercise actual GPUI tasks, including late event delivery.
use super::*;
use gpui::AppContext as _;
use skillport_core::{
    events::CoreEvent,
    operations::github_import::{GitHubImportProgressPayload, GitHubImportProgressPhase},
};
use skillport_desktop::views::marketplace::registry_repo;

#[test]
fn canonical_registry_identity_ignores_url_case_and_optional_suffixes() {
    assert!(registry_repo(" HTTPS://GitHub.com/Sample/Tools.GIT/ ")
        .is_some_and(|repo| repo.eq_ignore_ascii_case("sample/tools")));
    assert!(registry_repo("https://github.com/sample/tools/tree/main").is_none());
    assert!(registry_repo("https://elsewhere.test/sample/tools").is_none());
}

type Pending = (
    String,
    Arc<dyn EventSink>,
    async_channel::Sender<skillport_core::ipc_error::IpcResult<Reply>>,
);
struct Held(async_channel::Sender<Pending>);
impl Source for Held {
    fn call(
        &self,
        target: String,
        request: Request,
        sink: Arc<dyn EventSink>,
    ) -> CoreFuture<Reply> {
        if matches!(request, Request::Markdown(..)) {
            return Box::pin(async { Ok(Reply::Text("# fixture".into())) });
        }
        let (tx, rx) = async_channel::bounded(1);
        self.0.try_send((target, sink, tx)).unwrap();
        Box::pin(async move { rx.recv().await.unwrap() })
    }
}
fn settle(cx: &mut TestAppContext, ready: impl Fn(&mut TestAppContext) -> bool) {
    for _ in 0..200 {
        cx.run_until_parked();
        if ready(cx) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("request did not settle");
}

#[gpui::test]
fn a_late_reply_is_discarded_even_after_returning_to_the_original_target(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (tx, rx) = async_channel::unbounded();
    let model = cx.new(|_| MarketplaceModel::new(Arc::new(Held(tx))));
    model.update(cx, |m, cx| {
        m.bind("first", cx);
        m.preview(
            PreviewInput::new("https://github.com/sample/tools", ""),
            None,
            cx,
        );
        m.bind("second", cx);
        m.bind("first", cx);
    });
    let (target, _, reply) = rx.try_recv().unwrap();
    let (dropped, observed) = async_channel::bounded(1);
    reply
        .try_send(Ok(Reply::Preview(Snapshot::new(preview(), move |id| {
            dropped.try_send((target, id)).unwrap()
        }))))
        .unwrap();
    settle(cx, |_| !observed.is_empty());
    assert_eq!(
        observed.try_recv().unwrap(),
        ("first".into(), "private-test-id".into())
    );
    model.update(cx, |m, _| assert!(m.wizard.preview.is_none()));
}

fn report(sink: &dyn EventSink, bytes: u64) {
    sink.emit(CoreEvent::GithubImportProgress(
        GitHubImportProgressPayload {
            phase: GitHubImportProgressPhase::Writing,
            current_skill: None,
            current_path: None,
            completed_files: 1,
            total_files: 2,
            completed_bytes: bytes,
            total_bytes: 100,
        },
    ));
}

#[gpui::test]
fn retry_ignores_the_first_attempts_late_progress(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (tx, rx) = async_channel::unbounded();
    let model = cx.new(|_| MarketplaceModel::new(Arc::new(Held(tx))));
    model.update(cx, |m, cx| {
        m.bind("fixture", cx);
        m.preview(
            PreviewInput::new("https://github.com/sample/tools", ""),
            None,
            cx,
        );
    });
    rx.try_recv()
        .unwrap()
        .2
        .try_send(Ok(Reply::Preview(Snapshot::new(preview(), |_| {}))))
        .unwrap();
    settle(cx, |cx| model.update(cx, |m, _| m.wizard.preview.is_some()));
    model.update(cx, |m, cx| {
        m.wizard.confirming = true;
        m.confirm(false, cx);
    });
    let (_, old, reply) = rx.try_recv().unwrap();
    reply
        .try_send(Err(IpcError::new(
            "github_import.preview_busy",
            "Busy",
            true,
        )))
        .unwrap();
    settle(cx, |cx| model.update(cx, |m, _| !m.wizard.pending));
    model.update(cx, |m, cx| m.confirm(false, cx));
    let (_, current, reply) = rx.try_recv().unwrap();
    report(&*old, 91);
    cx.run_until_parked();
    model.update(cx, |m, _| assert_eq!(m.wizard.progress, Some(0)));
    report(&*current, 26);
    settle(cx, |cx| {
        model.update(cx, |m, _| m.wizard.progress == Some(26))
    });
    reply
        .try_send(Err(IpcError::new(
            "github_import.preview_busy",
            "Busy",
            true,
        )))
        .unwrap();
    settle(cx, |cx| model.update(cx, |m, _| !m.wizard.pending));
}
