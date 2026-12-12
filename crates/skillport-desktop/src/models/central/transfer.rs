//! Scope picker responses and previews to a single visit to a target.
use super::*;
use skillport_core::operations::central_store_location as location;
use skillport_core::services::central_store_location::{
    CentralStoreLocationChangeResult, CentralStoreLocationPreview,
};
use skillport_core::{ipc_error::IpcResult, operations::local_archive_import as zip, AppState};
use std::future::Future;

#[derive(Clone)]
pub(crate) struct Visit {
    pub target: String,
    epoch: u64,
}

impl CentralModel {
    pub(crate) fn preview_location(
        &mut self,
        v: &Visit,
        target_path: String,
        cx: &mut Context<Self>,
    ) -> Task<IpcResult<CentralStoreLocationPreview>> {
        self.run(v, false, cx, move |s| async move {
            location::preview_central_store_location_change(
                &s,
                location::CentralStoreLocationPreviewRequest { target_path },
            )
            .await
        })
    }
    pub(crate) fn relocate(
        &mut self,
        v: &Visit,
        preview: CentralStoreLocationPreview,
        cx: &mut Context<Self>,
    ) -> Task<IpcResult<CentralStoreLocationChangeResult>> {
        self.run(v, true, cx, move |s| async move {
            location::apply_confirmed_location(&s, preview).await
        })
    }
    pub(crate) fn visit(&self, target: &str) -> Visit {
        Visit {
            target: target.into(),
            epoch: self.target_epoch,
        }
    }
    pub(crate) fn current(&self, visit: &Visit) -> bool {
        self.target_epoch == visit.epoch
            && self
                .library
                .as_ref()
                .is_some_and(|l| l.target == visit.target)
    }

    // The caller detaches its completion task. Closing a view may drop a
    // reply, never abort an already submitted filesystem mutation.
    fn run<T: Send + 'static, F: Future<Output = IpcResult<T>> + Send + 'static>(
        &mut self,
        visit: &Visit,
        write: bool,
        cx: &mut Context<Self>,
        action: impl FnOnce(Arc<AppState>) -> F + Send + 'static,
    ) -> Task<IpcResult<T>> {
        let Some(core) = self
            .core
            .clone()
            .filter(|_| self.current(visit) && !self.mutating())
        else {
            return Task::ready(Err(task_error()));
        };
        let visit = visit.clone();
        if write {
            self.mutating = true;
            cx.notify();
        }
        let work = spawn_core(cx, async move {
            let state = core.get().await.map_err(state_error)?;
            AppState::for_target(&visit.target, action(state)).await
        });
        let epoch = visit.epoch;
        cx.spawn(async move |this, cx| {
            let result = work.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |model, cx| {
                if model.target_epoch != epoch {
                    return Err(task_error());
                }
                if write {
                    model.mutating = false;
                    model.reload(cx);
                    cx.emit(SummaryChanged);
                }
                result
            })
            .unwrap_or_else(|_| Err(task_error()))
        })
    }

    pub(crate) fn preview_zip(
        &mut self,
        v: &Visit,
        path: String,
        cx: &mut Context<Self>,
    ) -> Task<IpcResult<zip::LocalArchivePreview>> {
        self.run(v, false, cx, move |s| async move {
            zip::preview_local_skill_archive(&s, path).await
        })
    }
    pub(crate) fn import_zip(
        &mut self,
        v: &Visit,
        path: String,
        preview: zip::LocalArchivePreview,
        choice: zip::LocalArchiveImportResolution,
        rename: Option<String>,
        cx: &mut Context<Self>,
    ) -> Task<IpcResult<zip::LocalArchiveImportResult>> {
        self.run(v, true, cx, move |s| async move {
            zip::import_confirmed_archive(&s, path, preview, choice, rename).await
        })
    }
}
