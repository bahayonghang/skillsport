//! Serialize preference writes without coupling independent queues.
use gpui::{Context, Task};

use super::appearance::StoreFuture;
use crate::bridge::spawn_core;

/// The caller owns the queue tail (one per appearance key, one for all
/// settings batches). A failed write reports the error and unblocks the next.
pub(super) fn ordered_save<M: 'static>(
    previous: Option<Task<()>>,
    future: StoreFuture<()>,
    code: &'static str,
    record_error: fn(&mut M, String),
    cx: &mut Context<M>,
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        if let Some(previous) = previous {
            previous.await;
        }
        let save = cx.update(|cx| spawn_core(cx, future));
        let result = save.await.unwrap_or_else(|error| Err(error.to_string()));
        if let Err(error) = result {
            tracing::warn!(code, "Could not save a setting");
            let _ = this.update(cx, |model, cx| {
                record_error(model, error);
                cx.notify();
            });
        }
    })
}
