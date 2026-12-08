use super::*;
use std::time::Duration;

#[test]
fn worker_threads_are_capped_at_four_and_never_zero() {
    assert_eq!(worker_threads_for(0), 1);
    assert_eq!(worker_threads_for(1), 1);
    assert_eq!(worker_threads_for(3), 3);
    assert_eq!(worker_threads_for(4), 4);
    assert_eq!(worker_threads_for(16), 4);
}

/// Minimal non-tokio executor: stands in for the GPUI foreground/background
/// executor, which has no tokio context.
pub(crate) fn block_on_without_tokio<F: std::future::Future>(future: F) -> F::Output {
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake, Waker};

    struct ThreadWaker(std::thread::Thread);
    impl Wake for ThreadWaker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    assert!(
        tokio::runtime::Handle::try_current().is_err(),
        "helper must run outside any tokio context"
    );
    let waker = Waker::from(Arc::new(ThreadWaker(std::thread::current())));
    let mut context = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(output) => return output,
            Poll::Pending => std::thread::park_timeout(Duration::from_secs(5)),
        }
    }
}

#[test]
fn spawned_tokio_future_completes_when_awaited_from_a_non_tokio_executor() {
    let runtime = CoreRuntime::new(2).expect("runtime");
    let handle = runtime.spawn(async {
        tokio::time::sleep(Duration::from_millis(5)).await;
        7
    });
    assert_eq!(block_on_without_tokio(handle), Ok(7));
}

/// Signals on a channel when the owning future is dropped.
struct DropSignal(std::sync::mpsc::Sender<()>);
impl Drop for DropSignal {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

#[test]
fn dropping_the_handle_aborts_a_pending_task() {
    let runtime = CoreRuntime::new(1).expect("runtime");
    let (dropped_tx, dropped_rx) = std::sync::mpsc::channel();
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let handle = runtime.spawn(async move {
        let _signal = DropSignal(dropped_tx);
        started_tx.send(()).expect("started");
        std::future::pending::<()>().await;
    });
    started_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("task started");

    drop(handle);

    dropped_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("dropping the handle must drop (abort) the task's future");
}

#[test]
fn panicking_task_resolves_to_panicked_with_its_message() {
    let runtime = CoreRuntime::new(1).expect("runtime");
    let handle = runtime.spawn(async { panic!("boom") });
    assert_eq!(
        block_on_without_tokio(handle),
        Err::<(), _>(TaskError::Panicked("boom".to_owned()))
    );
}

#[test]
fn shutdown_cancels_pending_tasks_and_reports_shut_down() {
    let runtime = CoreRuntime::new(1).expect("runtime");
    let (dropped_tx, dropped_rx) = std::sync::mpsc::channel();
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let handle = runtime.spawn(async move {
        let _signal = DropSignal(dropped_tx);
        started_tx.send(()).expect("started");
        std::future::pending::<()>().await;
    });
    started_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("task started");

    assert!(runtime.shutdown(Duration::from_secs(1)));

    dropped_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("shutdown must drop pending task futures");
    assert_eq!(block_on_without_tokio(handle), Err(TaskError::ShutDown));
}

#[test]
fn shutdown_is_idempotent_and_later_spawns_never_run() {
    let runtime = CoreRuntime::new(1).expect("runtime");
    assert!(!runtime.is_shut_down());
    assert!(runtime.shutdown(Duration::from_secs(1)));
    assert!(
        !runtime.shutdown(Duration::from_secs(1)),
        "second call is a no-op"
    );
    assert!(runtime.is_shut_down());

    let ran = Arc::new(AtomicBool::new(false));
    let ran_in_task = Arc::clone(&ran);
    let handle = runtime.spawn(async move { ran_in_task.store(true, Ordering::SeqCst) });
    assert_eq!(block_on_without_tokio(handle), Err(TaskError::ShutDown));
    let blocking = runtime.spawn_blocking(|| 1);
    assert_eq!(block_on_without_tokio(blocking), Err(TaskError::ShutDown));
    assert!(!ran.load(Ordering::SeqCst));
}

#[test]
fn shutdown_waits_for_running_blocking_work_at_most_the_timeout() {
    let runtime = CoreRuntime::new(1).expect("runtime");
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let _blocking = runtime.spawn_blocking(move || {
        started_tx.send(()).expect("started");
        std::thread::sleep(Duration::from_secs(10));
    });
    started_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("blocking task started");

    let started = std::time::Instant::now();
    assert!(runtime.shutdown(Duration::from_millis(100)));
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "shutdown must not wait for blocking work beyond its timeout, took {:?}",
        started.elapsed()
    );
}

#[test]
fn spawn_blocking_returns_the_closure_result() {
    let runtime = CoreRuntime::new(1).expect("runtime");
    let handle = runtime.spawn_blocking(|| std::thread::current().name().map(str::to_owned));
    let thread_name = block_on_without_tokio(handle).expect("joined");
    assert_eq!(thread_name.as_deref(), Some("skillport-core"));
}

#[test]
fn global_runtime_uses_min_four_logical_cores_workers() {
    let logical = std::thread::available_parallelism().map_or(1, usize::from);
    assert_eq!(global().worker_threads(), worker_threads_for(logical));
    assert!(std::ptr::eq(global(), global()), "one runtime per process");
}

#[test]
fn free_spawn_functions_run_on_the_global_runtime_from_a_plain_thread() {
    let output = std::thread::spawn(|| {
        let future = spawn(async {
            tokio::time::sleep(Duration::from_millis(1)).await;
            tokio::runtime::Handle::current().metrics().num_workers()
        });
        let blocking = spawn_blocking(|| 5);
        (
            block_on_without_tokio(future),
            block_on_without_tokio(blocking),
        )
    })
    .join()
    .expect("thread");
    assert_eq!(output, (Ok(global().worker_threads()), Ok(5)));
}

#[test]
fn detached_task_keeps_running_after_its_handle_is_gone() {
    let runtime = CoreRuntime::new(1).expect("runtime");
    let (gate_tx, gate_rx) = tokio::sync::oneshot::channel::<()>();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    runtime
        .spawn(async move {
            let _ = gate_rx.await;
            done_tx.send(()).expect("done");
        })
        .detach();

    gate_tx.send(()).expect("gate");

    done_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("a detached task must run to completion");
}
