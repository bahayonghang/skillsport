//! A preview is bound to one target. The model keeps the write alive
//! until core returns, even if the dialog is invalidated by a switch.
use super::{
    progress::{Family, Progress, Status},
    spawn_core, state_error, task_error, CentralModel,
};
use gpui::{App, AppContext as _, Context, EventEmitter, Task};
use skillport_core::{
    events::EventSink,
    ipc_error::{IpcError, IpcResult},
    operations::{central_clear, central_metadata, central_updates, portable_bundle},
    services::central_skills::{ClearCentralPreview, ClearCentralRequest, ClearCentralResult},
    AppState,
};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

pub struct Cleared {
    pub result: IpcResult<ClearCentralResult>,
    pub refresh: bool,
}
pub struct CancelFailed(pub IpcError);

impl EventEmitter<Cleared> for CentralModel {}
impl EventEmitter<CancelFailed> for CentralModel {}

impl CentralModel {
    pub fn with_events(mut self, events: Arc<dyn EventSink>) -> Self {
        self.events = events;
        self
    }

    pub fn tasks(&self) -> &Progress {
        &self.progress
    }

    pub fn preview_clear(&self, expected: &str, cx: &App) -> Task<IpcResult<ClearCentralPreview>> {
        let target = expected.to_owned();
        let core = self.core.clone();
        let work = spawn_core(cx, async move {
            let state = core
                .ok_or_else(task_error)?
                .get()
                .await
                .map_err(state_error)?;
            AppState::for_target(&target, central_clear::preview_clear_central_skills(&state)).await
        });
        cx.background_spawn(async move { work.await.unwrap_or_else(|_| Err(task_error())) })
    }

    pub fn clear(
        &mut self,
        expected: &str,
        request: ClearCentralRequest,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.mutating || self.library.as_ref().is_none_or(|l| l.target != expected) {
            return false;
        }
        let Some(core) = self.core.clone() else {
            return false;
        };
        static SEQUENCE: AtomicU64 = AtomicU64::new(1);
        let id = format!(
            "clear-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        );
        if !self.progress.begin_clear(&id) {
            return false;
        }
        let job = id.clone();
        let target = expected.to_owned();
        let events = self.events.clone();
        let epoch = self.target_epoch;
        self.mutating = true;
        cx.notify();
        let work = spawn_core(cx, async move {
            let state = core.get().await.map_err(state_error)?;
            AppState::for_target(
                &target,
                central_clear::clear_central_skills(events, &state, job, request),
            )
            .await
        });
        cx.spawn(async move |this, cx| {
            let result = work.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |model, cx| {
                if model.target_epoch != epoch || model.progress.job(Family::Clear).id != id {
                    return;
                }
                model.mutating = false;
                let status = match &result {
                    Ok(r) if r.cancelled => Status::Cancelled,
                    Ok(r) if r.failed_count() == 0 && r.recovery.failed == 0 => Status::Completed,
                    _ => Status::Failed,
                };
                model.progress.finish_clear(&id, status);
                let refresh = match &result {
                    Err(e) => !matches!(
                        e.safe_code(),
                        "job.central_clear_busy" | "central_skills.mutation_lock_failed"
                    ),
                    Ok(_) => true,
                };
                if refresh {
                    model.reload(cx);
                }
                cx.emit(Cleared { result, refresh });
                cx.notify();
            })
            .ok();
        })
        .detach();
        true
    }

    pub fn cancel_job(&mut self, family: Family, cx: &mut Context<Self>) {
        let Some(core) = self.core.clone() else {
            return;
        };
        let Some(id) = self.progress.cancel(family) else {
            return;
        };
        let epoch = self.target_epoch;
        let job = id.clone();
        let cancel = spawn_core(cx, async move {
            let state = core.get().await.map_err(state_error)?;
            match family {
                // An early cancellation returns false and is queued by the
                // registry until the worker acquires this exact job ID.
                Family::Clear => central_clear::cancel_central_clear(&state, job)
                    .await
                    .map(|_| ()),
                Family::Ai => central_metadata::cancel_ai_tag_job(&state, job)
                    .await
                    .map(|_| ()),
                Family::Update => central_updates::cancel_central_skill_updates(&state, job)
                    .await
                    .map(|_| ()),
                Family::Bundle => portable_bundle::cancel_portable_bundle_job(&state, job)
                    .await
                    .map(|_| ()),
            }
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cancel.await.unwrap_or_else(|_| Err(task_error()));
            let Err(error) = result else {
                return;
            };
            this.update(cx, |model, cx| {
                let current = model.progress.job(family);
                if model.target_epoch != epoch
                    || current.id != id
                    || current.status != Status::Cancelling
                {
                    return;
                }
                model.progress.cancel_failed(family, &id);
                cx.emit(CancelFailed(error));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
