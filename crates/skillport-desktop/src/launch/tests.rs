use std::sync::Arc;

use gpui::{AppContext as _, Entity, TestAppContext};
use skillport_core::events::{CoreEvent, MigrationProgress};
use skillport_core::services::startup::StartupStatus;

use super::{
    dispatch, shell_channel, Dispatched, LaunchRouter, ShellConsumers, ShellMessage, ShellReceiver,
};
use crate::models::import_intent::ImportIntentModel;
use crate::models::startup::{MigrationState, StartupFuture, StartupModel, StartupSource};

const EXE: &str = "skillport.exe";

fn uri(repo: &str) -> String {
    format!("skillport://import?source=https%3A%2F%2Fgithub.com%2FOwner%2F{repo}")
}

fn argv(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

/// Drain the shell channel the way the app pump does; returns how many
/// activations were requested.
fn pump(
    receiver: &ShellReceiver,
    router: &LaunchRouter,
    model: &Entity<ImportIntentModel>,
    cx: &mut TestAppContext,
) -> usize {
    let consumers = ShellConsumers {
        skills_cli: None,
        usage: None,
        central: None,
        import_intents: model.clone(),
        projects: None,
        startup: None,
    };
    let mut activations = 0;
    while let Ok(message) = receiver.try_recv() {
        if cx.update(|cx| dispatch(message, router, &consumers, cx)) == Dispatched::Activate {
            activations += 1;
        }
    }
    activations
}

fn state(
    model: &Entity<ImportIntentModel>,
    cx: &mut TestAppContext,
) -> (bool, String, Vec<String>) {
    model.read_with(cx, |model, _| {
        let session = model.session();
        (
            session.wizard_open(),
            session.source().to_string(),
            session.pending().to_vec(),
        )
    })
}

#[gpui::test]
fn a_cold_start_link_waits_for_ready_then_opens_the_import_flow(cx: &mut TestAppContext) {
    let (sender, receiver) = shell_channel();
    let router = LaunchRouter::new(sender);
    let model = cx.new(|_| ImportIntentModel::default());

    // Before any window exists: the intent is queued in core, not emitted.
    router.submit_args(&argv(&[EXE, &uri("Repo")]));
    assert!(receiver.is_empty(), "nothing is delivered before ready");

    router.mark_ready();
    assert_eq!(pump(&receiver, &router, &model, cx), 0);
    assert_eq!(
        state(&model, cx),
        (true, "https://github.com/owner/repo".into(), vec![])
    );

    // Ready is idempotent: no replay.
    router.mark_ready();
    assert!(receiver.is_empty());
}

#[gpui::test]
fn a_forwarded_link_raises_the_window_and_opens_the_import_flow(cx: &mut TestAppContext) {
    let (sender, receiver) = shell_channel();
    let router = LaunchRouter::new(sender.clone());
    let model = cx.new(|_| ImportIntentModel::default());
    router.mark_ready();

    // What the single-instance listener thread does with a second launch.
    sender
        .try_send(ShellMessage::Forwarded(argv(&[EXE, &uri("Repo")])))
        .expect("send");
    assert_eq!(pump(&receiver, &router, &model, cx), 1);
    assert_eq!(
        state(&model, cx),
        (true, "https://github.com/owner/repo".into(), vec![])
    );

    // A second link while that session is open waits in the FIFO.
    sender
        .try_send(ShellMessage::Forwarded(argv(&[EXE, &uri("Other")])))
        .expect("send");
    assert_eq!(pump(&receiver, &router, &model, cx), 1);
    assert_eq!(
        state(&model, cx).2,
        vec!["https://github.com/owner/other".to_string()]
    );
}

#[gpui::test]
fn a_plain_second_launch_only_raises_the_window(cx: &mut TestAppContext) {
    let (sender, receiver) = shell_channel();
    let router = LaunchRouter::new(sender.clone());
    let model = cx.new(|_| ImportIntentModel::default());
    router.mark_ready();

    sender
        .try_send(ShellMessage::Forwarded(argv(&[EXE])))
        .expect("send");
    assert_eq!(pump(&receiver, &router, &model, cx), 1);
    assert_eq!(state(&model, cx), (false, String::new(), vec![]));
}

#[gpui::test]
fn an_invalid_forwarded_link_raises_the_window_but_opens_nothing(cx: &mut TestAppContext) {
    let (sender, receiver) = shell_channel();
    let router = LaunchRouter::new(sender.clone());
    let model = cx.new(|_| ImportIntentModel::default());
    router.mark_ready();

    let bad = "skillport://import?source=https%3A%2F%2Fgithub.com%2Fowner%2Frepo&token=secret";
    sender
        .try_send(ShellMessage::Forwarded(argv(&[EXE, bad])))
        .expect("send");
    assert_eq!(pump(&receiver, &router, &model, cx), 1);
    assert_eq!(state(&model, cx), (false, String::new(), vec![]));
}

#[gpui::test]
fn macos_open_urls_take_the_same_path(cx: &mut TestAppContext) {
    let (sender, receiver) = shell_channel();
    let router = LaunchRouter::new(sender.clone());
    let model = cx.new(|_| ImportIntentModel::default());
    router.mark_ready();

    sender
        .try_send(ShellMessage::OpenUrls(vec![uri("Repo")]))
        .expect("send");
    assert_eq!(pump(&receiver, &router, &model, cx), 1);
    assert_eq!(state(&model, cx).1, "https://github.com/owner/repo");
}

#[gpui::test]
fn other_core_events_are_ignored_for_now(cx: &mut TestAppContext) {
    let (sender, receiver) = shell_channel();
    let router = LaunchRouter::new(sender.clone());
    let model = cx.new(|_| ImportIntentModel::default());
    sender
        .try_send(ShellMessage::Core(CoreEvent::UsageScanCompleted {
            target_id: "local".into(),
        }))
        .expect("send");
    assert_eq!(pump(&receiver, &router, &model, cx), 0);
    assert_eq!(state(&model, cx), (false, String::new(), vec![]));
}

/// Ready at once; no recovery action is ever asked for.
struct ReadyStartup;

impl StartupSource for ReadyStartup {
    fn initial(&self) -> StartupFuture<Option<StartupStatus>> {
        Box::pin(async { Some(StartupStatus::Ready) })
    }
    fn retry(&self) -> StartupFuture<StartupStatus> {
        Box::pin(async { StartupStatus::Ready })
    }
    fn rebuild(&self) -> StartupFuture<Option<StartupStatus>> {
        Box::pin(async { None })
    }
}

#[gpui::test]
fn migration_progress_reaches_the_startup_model(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (sender, receiver) = shell_channel();
    let router = LaunchRouter::new(sender.clone());
    let intents = cx.new(|_| ImportIntentModel::default());
    let startup = cx.update(|cx| StartupModel::create(Arc::new(ReadyStartup), cx));
    let consumers = ShellConsumers {
        skills_cli: None,
        usage: None,
        central: None,
        import_intents: intents,
        projects: None,
        startup: Some(startup.clone()),
    };
    router
        .event_sink()
        .emit(CoreEvent::MigrationProgress(MigrationProgress::Started));
    while let Ok(message) = receiver.try_recv() {
        assert_eq!(
            cx.update(|cx| dispatch(message, &router, &consumers, cx)),
            Dispatched::Handled
        );
    }
    assert_eq!(
        startup.read_with(cx, |model, _| model.migration()),
        MigrationState::Running
    );
}

#[test]
fn delivery_fails_once_the_shell_is_gone() {
    let (sender, receiver) = shell_channel();
    let router = LaunchRouter::new(sender);
    drop(receiver);
    router.mark_ready();
    assert!(!router.submit_args(&argv(&[EXE, &uri("Repo")])));
}
