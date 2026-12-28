//! 每个更新窗口持有一个独立的短时观测。查询不会占用更新任务或改变清单。
use super::{spawn_core, CentralModel, HolderObservation, HolderStatus, WriteReference};
use gpui::{Context, Entity, Task};
use skillport_core::operations::central_updates::inspect_update_holders;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

const LIFETIME: Duration = Duration::from_secs(30);

#[derive(Default)]
pub(crate) struct Holders(Option<Inspection>);

struct Inspection {
    reference: WriteReference,
    stop: Arc<AtomicBool>,
    result: Option<HolderObservation>,
    task: Option<Task<()>>,
}

impl Drop for Inspection {
    fn drop(&mut self) {
        // 已经进入阻塞池的任务不会因 Future 被丢弃而自行停止。
        self.stop.store(true, Ordering::Release);
    }
}

impl Holders {
    pub(crate) fn active(&self) -> bool {
        self.0.is_some()
    }

    pub(crate) fn showing(&self, reference: &WriteReference) -> bool {
        self.0.as_ref().is_some_and(|inspection| {
            inspection.reference.request() == reference.request()
                && inspection.reference.index() == reference.index()
        })
    }

    pub(crate) fn result(&self) -> Option<&HolderObservation> {
        self.0.as_ref()?.result.as_ref()
    }

    pub(crate) fn clear(&mut self, cx: &mut Context<Self>) {
        if self.0.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn cancel(&mut self, cx: &mut Context<Self>) {
        if let Some(query) = self.0.as_mut() {
            query.stop.store(true, Ordering::Release);
            query.task = None;
            query.result = Some(HolderStatus::Cancelled.into());
            cx.notify();
        }
    }

    pub(crate) fn inspect(
        &mut self,
        central: &Entity<CentralModel>,
        reference: WriteReference,
        cx: &mut Context<Self>,
    ) {
        let model = central.read(cx);
        let epoch = model.target_epoch();
        if model.mutating()
            || !reference.can_inspect_holders(epoch)
            || model
                .library()
                .is_none_or(|l| l.target != reference.target())
        {
            return;
        }
        let Some(core) = model.core.clone() else {
            return;
        };
        let request = model.update_request();
        self.0 = None;
        let stop = Arc::new(AtomicBool::new(false));
        let token = stop.clone();
        let item = reference.clone();
        let work = spawn_core(cx, async move {
            let Ok(state) = core.get().await else {
                return HolderStatus::Expired.into();
            };
            inspect_update_holders(&state, epoch, &item, token).await
        });
        let active = stop.clone();
        let central = central.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = work.await.unwrap_or_else(|_| HolderStatus::Partial.into());
            let published = this.update(cx, |model, cx| {
                let Some(query) = model
                    .0
                    .as_mut()
                    .filter(|query| Arc::ptr_eq(&query.stop, &active))
                else {
                    return false;
                };
                let source = central.read(cx);
                if active.load(Ordering::Acquire)
                    || source.update_request() != request
                    || source.target_epoch() != epoch
                    || !query.reference.can_inspect_holders(epoch)
                {
                    model.clear(cx);
                    return false;
                }
                let expires = !result.entries.is_empty()
                    || matches!(
                        result.status,
                        HolderStatus::Complete | HolderStatus::Partial
                    );
                query.result = Some(result);
                cx.notify();
                expires
            });
            if !matches!(published, Ok(true)) {
                return;
            }
            cx.background_executor().timer(LIFETIME).await;
            let _ = this.update(cx, |model, cx| {
                if let Some(query) = model
                    .0
                    .as_mut()
                    .filter(|query| Arc::ptr_eq(&query.stop, &active))
                {
                    query.result = Some(HolderStatus::Expired.into());
                    cx.notify();
                }
            });
        });
        self.0 = Some(Inspection {
            reference,
            stop,
            result: None,
            task: Some(task),
        });
        cx.notify();
    }
}
