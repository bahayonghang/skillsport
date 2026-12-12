//! One retained update operation shared by the title bar and Settings.
use std::sync::Arc;

use crate::bridge;
use crate::updater::{Delivery, Progress, Release, UpdateError, Updater};
use futures_util::future::BoxFuture;
use gpui::{Context, Task};

pub type UpdateFuture<T> = BoxFuture<'static, Result<T, UpdateError>>;

pub trait UpdateSource: Send + Sync + 'static {
    fn check(&self) -> UpdateFuture<Option<Release>>;
    fn install(
        &self,
        release: Release,
        progress: async_channel::Sender<Progress>,
    ) -> UpdateFuture<()>;
}

pub struct ReleaseSource;

impl UpdateSource for ReleaseSource {
    fn check(&self) -> UpdateFuture<Option<Release>> {
        Box::pin(async { Updater::production()?.check().await })
    }

    fn install(
        &self,
        release: Release,
        progress: async_channel::Sender<Progress>,
    ) -> UpdateFuture<()> {
        Box::pin(async move {
            let stage = tempfile::Builder::new()
                .prefix("skillport-update-")
                .tempdir()
                .map_err(|_| UpdateError::Stage)?;
            let mut last = None;
            let child = Updater::production()?
                .install(&release, stage.path(), |value| {
                    let now = std::time::Instant::now();
                    if last.is_none_or(|time| now.duration_since(time).as_millis() >= 100)
                        || value.total == Some(value.downloaded)
                    {
                        let _ = progress.force_send(value);
                        last = Some(now);
                    }
                })
                .await?;
            // NSIS reopens itself after launch. Leave the verified file to
            // OS temp cleanup and let the installer outlive the GPUI process.
            let _ = stage.keep();
            drop(child);
            Ok(())
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Checking,
    Available(Release),
    Current,
    Failed(UpdateError),
    Downloading(Progress),
    HandedOff,
}

pub struct AppUpdateModel {
    source: Arc<dyn UpdateSource>,
    state: State,
    task: Option<Task<()>>,
}

impl AppUpdateModel {
    pub fn new(source: Arc<dyn UpdateSource>) -> Self {
        Self {
            source,
            state: State::Idle,
            task: None,
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn check(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.state,
            State::Checking | State::Downloading(_) | State::HandedOff
        ) {
            return;
        }
        self.state = State::Checking;
        cx.notify();
        let job = bridge::spawn_core(cx, self.source.check());
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = job.await.unwrap_or(Err(UpdateError::Task));
            let _ = this.update(cx, |model, cx| {
                model.state = match result {
                    Ok(Some(release)) => State::Available(release),
                    Ok(None) => State::Current,
                    Err(error) => State::Failed(error),
                };
                cx.notify();
            });
        }));
    }

    pub fn install(&mut self, cx: &mut Context<Self>) {
        let State::Available(release) = &self.state else {
            return;
        };
        if !matches!(release.delivery, Delivery::Windows(_)) {
            return;
        }
        let (progress, updates) = async_channel::bounded(1);
        let job = bridge::spawn_core(cx, self.source.install(release.clone(), progress));
        self.state = State::Downloading(Progress::default());
        cx.notify();
        self.task = Some(cx.spawn(async move |this, cx| {
            while let Ok(value) = updates.recv().await {
                let _ = this.update(cx, |model, cx| {
                    model.state = State::Downloading(value);
                    cx.notify();
                });
            }
            let result = job.await.unwrap_or(Err(UpdateError::Task));
            let _ = this.update(cx, |model, cx| match result {
                Ok(()) => {
                    model.state = State::HandedOff;
                    cx.quit();
                }
                Err(error) => {
                    model.state = State::Failed(error);
                    cx.notify();
                }
            });
        }));
    }
}

#[cfg(test)]
mod tests;
