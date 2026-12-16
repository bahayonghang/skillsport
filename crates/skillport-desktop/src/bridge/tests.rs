use std::sync::mpsc;
use std::time::Duration;

use gpui::TestAppContext;

use super::spawn_core;

const WAIT: Duration = Duration::from_secs(10);

/// Sends on drop, so the test can see when the core runtime drops the future.
struct DropSignal(mpsc::Sender<()>);

impl Drop for DropSignal {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

#[gpui::test]
async fn bridged_task_returns_the_core_output(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    // `tokio::time::sleep` panics without a tokio reactor, so this only
    // completes if the future really runs on the core runtime.
    let task = cx.update(|cx| {
        spawn_core(cx, async {
            tokio::time::sleep(Duration::from_millis(5)).await;
            40 + 2
        })
    });
    assert_eq!(task.await, Ok(42));
}

#[gpui::test]
fn dropping_the_bridged_task_aborts_the_core_task(cx: &mut TestAppContext) {
    let (started_tx, started_rx) = mpsc::channel::<()>();
    let (dropped_tx, dropped_rx) = mpsc::channel::<()>();
    let (finished_tx, finished_rx) = mpsc::channel::<()>();

    let task = cx.update(|cx| {
        spawn_core(cx, async move {
            let _signal = DropSignal(dropped_tx);
            let _ = started_tx.send(());
            tokio::time::sleep(Duration::from_secs(60)).await;
            let _ = finished_tx.send(());
        })
    });
    started_rx
        .recv_timeout(WAIT)
        .expect("core task should start on the core runtime");

    drop(task);
    cx.run_until_parked();

    dropped_rx
        .recv_timeout(WAIT)
        .expect("dropping the GPUI task should abort and drop the core future");
    assert!(
        finished_rx.try_recv().is_err(),
        "the aborted core task must not run to completion"
    );
}
