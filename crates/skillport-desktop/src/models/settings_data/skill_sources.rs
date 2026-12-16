//! Skill Sources: the extra scan directories (1.x `settingsStore` scan
//! directory actions) and the Central update-check mode
//! (`central_update_check_mode_v1`, 1.x `lib/updateCheckMode.ts`).

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Entity};
use skillport_core::db::ScanDirectory;
use skillport_core::ipc_error::IpcError;

use super::{run, Load, SettingsDataSource};

pub const UPDATE_CHECK_MODE_KEY: &str = "central_update_check_mode_v1";

/// How Central looks for skill updates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UpdateCheckMode {
    /// Check installed Central skills for content updates.
    #[default]
    Regular,
    /// Include additions and removals from syncable repositories.
    Sync,
}

impl UpdateCheckMode {
    pub const ALL: [UpdateCheckMode; 2] = [UpdateCheckMode::Regular, UpdateCheckMode::Sync];

    pub fn as_setting(self) -> &'static str {
        match self {
            UpdateCheckMode::Regular => "regular",
            UpdateCheckMode::Sync => "sync",
        }
    }

    /// 1.x `normalizeUpdateCheckMode`: anything but `sync` is regular.
    pub fn from_setting(value: Option<&str>) -> Self {
        match value {
            Some("sync") => UpdateCheckMode::Sync,
            _ => UpdateCheckMode::Regular,
        }
    }
}

/// Successful scan directory mutation, to refresh platform counts.
pub struct DirectoriesChanged;
impl gpui::EventEmitter<DirectoriesChanged> for SkillSourcesModel {}

pub struct SkillSourcesModel {
    source: Arc<dyn SettingsDataSource>,
    load: Load,
    directories: Vec<ScanDirectory>,
    mode: UpdateCheckMode,
    saving_mode: bool,
    adding: bool,
    last_error: Option<IpcError>,
}

impl SkillSourcesModel {
    pub fn create(source: Arc<dyn SettingsDataSource>, cx: &mut App) -> Entity<Self> {
        cx.new(|_| Self {
            source,
            load: Load::Idle,
            directories: Vec::new(),
            mode: UpdateCheckMode::default(),
            saving_mode: false,
            adding: false,
            last_error: None,
        })
    }

    pub fn load(&self) -> &Load {
        &self.load
    }

    pub fn directories(&self) -> &[ScanDirectory] {
        &self.directories
    }

    pub fn mode(&self) -> UpdateCheckMode {
        self.mode
    }

    pub fn saving_mode(&self) -> bool {
        self.saving_mode
    }

    pub fn is_adding(&self) -> bool {
        self.adding
    }

    /// The last failed change, until the next one.
    pub fn last_error(&self) -> Option<&IpcError> {
        self.last_error.as_ref()
    }

    /// Read once, the first time the category shows.
    pub fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.load == Load::Idle {
            self.reload(cx);
        }
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.load = Load::Loading;
        let source = self.source.clone();
        let read = Box::pin(async move {
            let directories = source.scan_directories().await?;
            let values = source
                .settings(vec![UPDATE_CHECK_MODE_KEY.to_string()])
                .await?;
            Ok((directories, values))
        });
        run(cx, read, |model: &mut Self, result, _| match result {
            Ok((directories, values)) => {
                model.directories = directories;
                model.mode = UpdateCheckMode::from_setting(
                    values.get(UPDATE_CHECK_MODE_KEY).and_then(|v| v.as_deref()),
                );
                model.load = Load::Ready;
            }
            Err(error) => model.load = Load::Failed(error),
        });
        cx.notify();
    }

    /// Optimistic; reverted on failure.
    pub fn set_mode(&mut self, mode: UpdateCheckMode, cx: &mut Context<Self>) {
        let previous = self.mode;
        if previous == mode || self.saving_mode {
            return;
        }
        self.saving_mode = true;
        self.mode = mode;
        self.last_error = None;
        let values = HashMap::from([(
            UPDATE_CHECK_MODE_KEY.to_string(),
            mode.as_setting().to_string(),
        )]);
        run(
            cx,
            self.source.set_settings(values),
            move |model: &mut Self, result, _| {
                model.saving_mode = false;
                if let Err(error) = result {
                    model.mode = previous;
                    model.last_error = Some(error);
                }
            },
        );
        cx.notify();
    }

    /// Add a folder (1.x `addScanDirectory`; the label is left to the core).
    pub fn add(&mut self, path: String, done: super::Done, cx: &mut Context<Self>) {
        let path = path.trim().to_string();
        if path.is_empty() || self.adding {
            return;
        }
        self.adding = true;
        self.last_error = None;
        run(
            cx,
            self.source.add_scan_directory(path),
            move |model: &mut Self, result, cx| {
                model.adding = false;
                match result {
                    Ok(directory) => {
                        model.directories.retain(|d| d.path != directory.path);
                        model.directories.push(directory);
                        cx.emit(DirectoriesChanged);
                        done(Ok(()), cx);
                    }
                    Err(error) => done(Err(error), cx),
                }
            },
        );
        cx.notify();
    }

    /// Remove a user folder; restored on failure.
    pub fn remove(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(index) = self.directories.iter().position(|d| d.path == path) else {
            return;
        };
        if self.directories[index].is_builtin {
            return;
        }
        let removed = self.directories.remove(index);
        self.last_error = None;
        run(
            cx,
            self.source.remove_scan_directory(path.to_string()),
            move |model: &mut Self, result, cx| {
                if let Err(error) = result {
                    let at = index.min(model.directories.len());
                    model.directories.insert(at, removed);
                    model.last_error = Some(error);
                } else {
                    cx.emit(DirectoriesChanged);
                }
            },
        );
        cx.notify();
    }

    /// 1.x `toggleScanDirectory`: optimistic, reverted on failure.
    pub fn set_active(&mut self, path: &str, active: bool, cx: &mut Context<Self>) {
        if !self.flip(path, active) {
            return;
        }
        self.last_error = None;
        let owned = path.to_string();
        run(
            cx,
            self.source.set_scan_directory_active(owned.clone(), active),
            move |model: &mut Self, result, cx| {
                if let Err(error) = result {
                    model.flip(&owned, !active);
                    model.last_error = Some(error);
                } else {
                    cx.emit(DirectoriesChanged);
                }
            },
        );
        cx.notify();
    }

    fn flip(&mut self, path: &str, active: bool) -> bool {
        match self.directories.iter_mut().find(|d| d.path == path) {
            Some(directory) => {
                directory.is_active = active;
                true
            }
            None => false,
        }
    }
}
