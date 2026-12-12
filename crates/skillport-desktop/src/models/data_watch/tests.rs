use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use gpui::{Entity, TestAppContext};
use skillport_core::ipc_error::IpcError;

use super::*;

#[test]
fn the_first_read_is_the_baseline_and_only_a_moved_marker_refreshes() {
    let mut baseline = MarkerBaseline::default();
    assert!(!baseline.observe(7, true), "no baseline yet");
    assert!(!baseline.observe(7, true), "unchanged");
    assert!(baseline.observe(8, true), "moved");
    assert!(
        !baseline.observe(9, false),
        "a baseline read never refreshes"
    );
    assert_eq!(baseline.last(), Some(9));
}

/// A marker the test moves; `-1` fails the read.
#[derive(Default)]
struct Marker {
    value: AtomicI64,
    reads: AtomicUsize,
}

impl MarkerSource for Marker {
    fn marker(&self) -> CoreFuture<i64> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let value = self.value.load(Ordering::SeqCst);
        Box::pin(async move {
            if value < 0 {
                Err(IpcError::new("internal.unexpected", "failed", true))
            } else {
                Ok(value)
            }
        })
    }
}

fn wait_reads(cx: &mut TestAppContext, source: &Marker, reads: usize) {
    for _ in 0..400 {
        cx.run_until_parked();
        if source.reads.load(Ordering::SeqCst) >= reads {
            // Let the read's result land.
            std::thread::sleep(std::time::Duration::from_millis(5));
            cx.run_until_parked();
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the marker was not read");
}

fn settle_baseline(cx: &mut TestAppContext, model: &Entity<DataWatchModel>, expected: Option<i64>) {
    for _ in 0..400 {
        cx.run_until_parked();
        if cx.read(|cx| model.read(cx).baseline().last()) == expected {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the baseline did not settle");
}

#[gpui::test]
fn activation_reloads_only_after_the_debounce_and_a_moved_marker(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source = Arc::new(Marker::default());
    source.value.store(10, Ordering::SeqCst);
    let model = cx.update(|cx| DataWatchModel::create(source.clone(), cx));
    let changed = Arc::new(Mutex::new(0));
    cx.update(|cx| {
        let changed = changed.clone();
        cx.subscribe(&model, move |_, _: &DataChanged, _| {
            *changed.lock().unwrap() += 1
        })
        .detach();
    });
    settle_baseline(cx, &model, Some(10));
    assert_eq!(*changed.lock().unwrap(), 0, "the baseline reloads nothing");

    // Unchanged marker: a read, no reload.
    model.update(cx, |model, cx| model.schedule(cx));
    cx.run_until_parked();
    assert_eq!(source.reads.load(Ordering::SeqCst), 1, "still debouncing");
    cx.executor().advance_clock(DEBOUNCE);
    wait_reads(cx, &source, 2);
    assert_eq!(*changed.lock().unwrap(), 0);

    // Two activations inside the debounce: one read, one reload.
    source.value.store(11, Ordering::SeqCst);
    model.update(cx, |model, cx| model.schedule(cx));
    cx.executor().advance_clock(DEBOUNCE / 2);
    model.update(cx, |model, cx| model.schedule(cx));
    cx.executor().advance_clock(DEBOUNCE);
    wait_reads(cx, &source, 3);
    settle_baseline(cx, &model, Some(11));
    assert_eq!(source.reads.load(Ordering::SeqCst), 3);
    assert_eq!(*changed.lock().unwrap(), 1);

    // A failed read keeps the last marker.
    source.value.store(-1, Ordering::SeqCst);
    model.update(cx, |model, cx| model.schedule(cx));
    cx.executor().advance_clock(DEBOUNCE);
    wait_reads(cx, &source, 4);
    assert_eq!(cx.read(|cx| model.read(cx).baseline().last()), Some(11));
    assert_eq!(*changed.lock().unwrap(), 1);
}
