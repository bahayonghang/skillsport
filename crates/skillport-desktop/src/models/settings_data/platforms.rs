//! Platforms: custom platforms (1.x `CustomPlatformsSettingsSection` +
//! `PlatformDialog`), per-platform enable switches and the category
//! visibility (`platform_category_visibility`, 1.x `lib/platformVisibility.ts`).
//!
//! The platform list itself is the shell's [`PlatformModel`]; every change
//! here reloads it so the sidebar follows at once.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Entity};
use skillport_core::ipc_error::IpcError;
use skillport_core::services::agents::{CustomAgentConfig, UpdateCustomAgentConfig};

use super::{Done, SettingsDataSource};
use crate::models::platforms::PlatformModel;
use crate::views::platform_targets::CategoryVisibility;

pub const VISIBILITY_KEY: &str = "platform_category_visibility";

// A short-lived drawer can close before the write returns. Keep this
// model until the shared platform list receives the refresh.
fn run<T: Send + 'static>(
    cx: &mut Context<PlatformSettingsModel>,
    work: crate::models::core_future::CoreFuture<T>,
    done: impl FnOnce(&mut PlatformSettingsModel, Result<T, IpcError>, &mut Context<PlatformSettingsModel>)
        + 'static,
) {
    let model = cx.entity();
    super::run(cx, work, move |m, r, cx| {
        done(m, r, cx);
        drop(model);
    })
}

pub struct PlatformSettingsModel {
    source: Arc<dyn SettingsDataSource>,
    platforms: Entity<PlatformModel>,
    /// Platform ids with a change in flight.
    busy: HashSet<String>,
    last_error: Option<IpcError>,
}

impl PlatformSettingsModel {
    pub fn create(
        source: Arc<dyn SettingsDataSource>,
        platforms: Entity<PlatformModel>,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            cx.observe(&platforms, |_, _, cx| cx.notify()).detach();
            Self {
                source,
                platforms,
                busy: HashSet::new(),
                last_error: None,
            }
        })
    }

    pub fn platforms(&self) -> &Entity<PlatformModel> {
        &self.platforms
    }

    pub fn is_busy(&self, id: &str) -> bool {
        self.busy.contains(id)
    }

    pub fn last_error(&self) -> Option<&IpcError> {
        self.last_error.as_ref()
    }

    fn reload_platforms(&self, cx: &mut Context<Self>) {
        self.platforms.update(cx, |model, cx| model.reload(cx));
    }

    /// Add a custom platform; `done` gets the outcome (the dialog closes on
    /// `Ok`).
    pub fn add(&mut self, config: CustomAgentConfig, done: Done, cx: &mut Context<Self>) {
        self.last_error = None;
        run(
            cx,
            self.source.add_platform(config),
            move |model: &mut Self, result, cx| {
                if result.is_ok() {
                    model.reload_platforms(cx);
                }
                done(result.map(|_| ()), cx);
            },
        );
    }

    pub fn update(
        &mut self,
        id: String,
        config: UpdateCustomAgentConfig,
        done: Done,
        cx: &mut Context<Self>,
    ) {
        self.last_error = None;
        run(
            cx,
            self.source.update_platform(id, config),
            move |model: &mut Self, result, cx| {
                if result.is_ok() {
                    model.reload_platforms(cx);
                }
                done(result.map(|_| ()), cx);
            },
        );
    }

    pub fn remove(&mut self, id: &str, cx: &mut Context<Self>) {
        self.track(id, cx, |source, id| source.remove_platform(id));
    }

    /// 1.x platform visibility switch (`set_agent_enabled`).
    pub fn set_enabled(&mut self, id: &str, enabled: bool, cx: &mut Context<Self>) {
        self.track(id, cx, move |source, id| {
            let work = source.set_platform_enabled(id, enabled);
            Box::pin(async move { work.await.map(|_| ()) })
        });
    }

    fn track(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
        start: impl FnOnce(
            &dyn SettingsDataSource,
            String,
        ) -> crate::models::core_future::CoreFuture<()>,
    ) {
        if !self.busy.insert(id.to_string()) {
            return;
        }
        self.last_error = None;
        let owned = id.to_string();
        let work = start(self.source.as_ref(), owned.clone());
        run(cx, work, move |model: &mut Self, result, cx| {
            model.busy.remove(&owned);
            match result {
                Ok(()) => model.reload_platforms(cx),
                Err(error) => model.last_error = Some(error),
            }
        });
        cx.notify();
    }

    /// Show or hide a category; refuses to hide the last visible one (1.x
    /// `ensureAtLeastOnePlatformCategoryVisible`).
    pub fn set_category_visible(&mut self, lobster: bool, visible: bool, cx: &mut Context<Self>) {
        let current = self.platforms.read(cx).visibility();
        let next = if lobster {
            CategoryVisibility {
                lobster: visible,
                ..current
            }
        } else {
            CategoryVisibility {
                coding: visible,
                ..current
            }
        };
        if next == current || !(next.coding || next.lobster) {
            return;
        }
        self.last_error = None;
        let value = serde_json::json!({ "coding": next.coding, "lobster": next.lobster });
        let values = HashMap::from([(VISIBILITY_KEY.to_string(), value.to_string())]);
        run(
            cx,
            self.source.set_settings(values),
            |model: &mut Self, result, cx| match result {
                Ok(()) => model.reload_platforms(cx),
                Err(error) => model.last_error = Some(error),
            },
        );
        cx.notify();
    }
}
