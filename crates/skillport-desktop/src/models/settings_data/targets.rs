//! Connections: SSH / WSL targets (1.x `RemoteTargetsSettingsSection`), the
//! target-config quarantine notice and the local -> remote sync
//! (`LocalRemoteSyncDialog`).
//!
//! The target list and the active-target switch are the shell's
//! [`TargetModel`] (title-bar switcher); every change here reloads it.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Entity};
use skillport_core::ipc_error::IpcError;
use skillport_core::services::local_remote_sync::{
    LocalRemoteSyncApplyResult, LocalRemoteSyncPreview,
};
use skillport_core::targets::{
    SshAuthMethod, TargetConfigQuarantineStatus, TargetKind, TargetSummary, WslDistributionSummary,
};

use super::{run, Done, Load, SettingsDataSource};
use crate::i18n::{
    keys::{settingsPage, targets as k},
    t, t_with,
};
use crate::models::core_future::CoreFuture;
use crate::models::target::TargetModel;
use crate::views::settings::targets::{SshForm, WslForm};

/// A connection test's state for one target (or the add form, id `""`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetTest {
    Testing,
    Passed(String),
    Failed(String),
}

/// The sync dialog.
#[derive(Debug, Clone, Default)]
pub enum SyncState {
    #[default]
    Closed,
    Previewing {
        target: String,
    },
    Preview(LocalRemoteSyncPreview),
    Applying(LocalRemoteSyncPreview),
    Applied(LocalRemoteSyncApplyResult),
    Failed {
        target: String,
        error: IpcError,
    },
}

pub struct RemoteTargetsModel {
    source: Arc<dyn SettingsDataSource>,
    target: Entity<TargetModel>,
    load: Load,
    quarantine: Option<TargetConfigQuarantineStatus>,
    distributions: Vec<WslDistributionSummary>,
    distributions_loading: bool,
    tests: HashMap<String, TargetTest>,
    test_serial: u64,
    pending: HashMap<String, u64>,
    sync_serial: u64,
    deleting: Option<String>,
    sync: SyncState,
    last_error: Option<IpcError>,
}

impl RemoteTargetsModel {
    pub fn create(
        source: Arc<dyn SettingsDataSource>,
        target: Entity<TargetModel>,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            cx.observe(&target, |_, _, cx| cx.notify()).detach();
            Self {
                source,
                target,
                load: Load::Idle,
                quarantine: None,
                distributions: Vec::new(),
                distributions_loading: false,
                tests: HashMap::new(),
                test_serial: 0,
                pending: HashMap::new(),
                sync_serial: 0,
                deleting: None,
                sync: SyncState::Closed,
                last_error: None,
            }
        })
    }

    pub fn target_model(&self) -> &Entity<TargetModel> {
        &self.target
    }

    pub fn load(&self) -> &Load {
        &self.load
    }

    pub fn quarantine(&self) -> Option<&TargetConfigQuarantineStatus> {
        self.quarantine.as_ref()
    }

    pub fn distributions(&self) -> &[WslDistributionSummary] {
        &self.distributions
    }

    pub fn distributions_loading(&self) -> bool {
        self.distributions_loading
    }

    pub fn test(&self, id: &str) -> Option<&TargetTest> {
        self.tests.get(id)
    }

    pub fn deleting(&self) -> Option<&str> {
        self.deleting.as_deref()
    }

    pub fn sync(&self) -> &SyncState {
        &self.sync
    }

    pub fn last_error(&self) -> Option<&IpcError> {
        self.last_error.as_ref()
    }

    /// Read only quarantine status. WSL enumeration is explicitly requested.
    pub fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.load != Load::Idle {
            return;
        }
        self.load = Load::Loading;
        run(
            cx,
            self.source.quarantine(),
            |model: &mut Self, result, _| match result {
                Ok(status) => {
                    model.quarantine = Some(status);
                    model.load = Load::Ready;
                }
                Err(error) => model.load = Load::Failed(error),
            },
        );
        cx.notify();
    }

    /// A failed WSL listing leaves the manual name field (1.x
    /// `wslListManualEmpty`).
    pub fn refresh_distributions(&mut self, cx: &mut Context<Self>) {
        if self.distributions_loading {
            return;
        }
        self.distributions_loading = true;
        run(
            cx,
            self.source.wsl_distributions(),
            |model: &mut Self, result, _| {
                model.distributions_loading = false;
                model.distributions = result.unwrap_or_default();
            },
        );
        cx.notify();
    }

    fn reload_targets(&self, cx: &mut Context<Self>) {
        self.target.update(cx, |model, cx| model.reload(cx));
    }

    /// Create (`id: None`) or update an SSH target. A typed password goes to
    /// the core's `SecretStore`; editing without typing keeps the stored one.
    pub fn save_ssh(
        &mut self,
        id: Option<String>,
        form: &SshForm,
        done: Done,
        cx: &mut Context<Self>,
    ) {
        let payload = form.payload(false);
        let work: CoreFuture<TargetSummary> = match id {
            Some(id) => self.source.update_ssh(payload.update(id)),
            None => self.source.create_ssh(payload.create()),
        };
        self.finish_save(work, done, cx);
    }

    pub fn save_wsl(
        &mut self,
        id: Option<String>,
        form: &WslForm,
        done: Done,
        cx: &mut Context<Self>,
    ) {
        let work = match id {
            Some(id) => self.source.update_wsl(form.update(id)),
            None => self.source.create_wsl(form.create()),
        };
        self.finish_save(work, done, cx);
    }

    fn finish_save(&mut self, work: CoreFuture<TargetSummary>, done: Done, cx: &mut Context<Self>) {
        self.last_error = None;
        run(cx, work, move |model: &mut Self, result, cx| {
            if result.is_ok() {
                model.reload_targets(cx);
            }
            done(result.map(|_| ()), cx);
        });
    }

    /// Test an SSH form before saving (key `""`) or a saved target.
    pub fn test_ssh(
        &mut self,
        key: &str,
        id: Option<String>,
        form: &SshForm,
        cx: &mut Context<Self>,
    ) {
        let request = form.payload(false).test(id);
        let work = self.source.test_ssh(request);
        self.start_test(
            key,
            Box::pin(async move { work.await.map(|r| (r.ok, r.remote_os, r.remote_home)) }),
            cx,
        );
    }

    pub fn test_wsl(
        &mut self,
        key: &str,
        id: Option<String>,
        form: &WslForm,
        cx: &mut Context<Self>,
    ) {
        let work = self.source.test_wsl(form.test(id));
        self.start_test(
            key,
            Box::pin(async move { work.await.map(|r| (r.ok, r.remote_os, r.remote_home)) }),
            cx,
        );
    }

    pub fn update_password(&mut self, id: &str, password: String, cx: &mut Context<Self>) {
        let work = self.source.update_password(id.to_string(), password);
        self.start_test(
            id,
            Box::pin(async move { work.await.map(|r| (r.ok, r.remote_os, r.remote_home)) }),
            cx,
        );
    }

    /// Test a saved target with its stored settings and credential.
    pub fn test_saved(&mut self, target: &TargetSummary, cx: &mut Context<Self>) {
        match target.kind {
            TargetKind::Ssh => {
                let mut form = SshForm::from_target(target);
                if form.auth == SshAuthMethod::Password {
                    form.password.clear();
                }
                self.test_ssh(&target.id.clone(), Some(target.id.clone()), &form, cx);
            }
            TargetKind::Wsl => {
                let form = WslForm::from_target(target);
                self.test_wsl(&target.id.clone(), Some(target.id.clone()), &form, cx);
            }
            TargetKind::Local => {}
        }
    }

    fn start_test(
        &mut self,
        key: &str,
        work: CoreFuture<(bool, Option<String>, Option<String>)>,
        cx: &mut Context<Self>,
    ) {
        if self.tests.get(key) == Some(&TargetTest::Testing) {
            return;
        }
        self.test_serial += 1;
        let serial = self.test_serial;
        self.pending.insert(key.to_string(), serial);
        self.tests.insert(key.to_string(), TargetTest::Testing);
        let key = key.to_string();
        run(cx, work, move |model: &mut Self, result, cx| {
            if model.pending.get(&key) != Some(&serial) {
                return;
            }
            model.pending.remove(&key);
            let outcome = match result {
                Ok((true, os, home)) => TargetTest::Passed(
                    t_with(
                        k::testSucceeded,
                        &[
                            ("os", os.as_deref().unwrap_or_default()),
                            ("home", home.as_deref().unwrap_or_default()),
                        ],
                    )
                    .to_string(),
                ),
                Ok((false, ..)) => {
                    TargetTest::Failed(t(settingsPage::targetTestFailed).to_string())
                }
                Err(error) => {
                    TargetTest::Failed(crate::i18n::format_backend_error(&error).to_string())
                }
            };
            model.tests.insert(key, outcome);
            model.reload_targets(cx);
        });
        cx.notify();
    }

    /// Clear a form's test result (its fields changed).
    pub fn forget_test(&mut self, key: &str, cx: &mut Context<Self>) {
        self.pending.remove(key);
        if self.tests.remove(key).is_some() {
            cx.notify();
        }
    }

    pub fn delete(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.deleting.is_some() {
            return;
        }
        self.deleting = Some(id.to_string());
        self.last_error = None;
        run(
            cx,
            self.source.delete_target(id.to_string()),
            |model: &mut Self, result, cx| {
                model.deleting = None;
                match result {
                    Ok(()) => model.reload_targets(cx),
                    Err(error) => model.last_error = Some(error),
                }
            },
        );
        cx.notify();
    }

    // ── Local -> remote sync ──────────────────────────────────────────

    /// Open the sync dialog for `target` and compute its preview.
    pub fn open_sync(&mut self, target: &str, cx: &mut Context<Self>) {
        if matches!(self.sync, SyncState::Applying(_)) {
            return;
        }
        self.sync_serial += 1;
        let serial = self.sync_serial;
        let target = target.to_string();
        self.sync = SyncState::Previewing {
            target: target.clone(),
        };
        run(
            cx,
            self.source.sync_preview(target.clone()),
            move |model: &mut Self, result, _| {
                if serial != model.sync_serial
                    || !matches!(&model.sync, SyncState::Previewing { target: t } if *t == target)
                {
                    return;
                }
                model.sync = match result {
                    Ok(preview) => SyncState::Preview(preview),
                    Err(error) => SyncState::Failed { target, error },
                };
            },
        );
        cx.notify();
    }

    pub fn apply_sync(&mut self, cx: &mut Context<Self>) {
        let SyncState::Preview(preview) = &self.sync else {
            return;
        };
        if !crate::views::settings::targets::has_changes(preview) {
            return;
        }
        let preview = preview.clone();
        let target = preview.target_id.clone();
        self.sync = SyncState::Applying(preview);
        run(
            cx,
            self.source.sync_apply(target.clone()),
            move |model: &mut Self, result, _| {
                if !matches!(model.sync, SyncState::Applying(_)) {
                    return;
                }
                model.sync = match result {
                    Ok(applied) => SyncState::Applied(applied),
                    Err(error) => SyncState::Failed { target, error },
                };
            },
        );
        cx.notify();
    }

    pub fn close_sync(&mut self, cx: &mut Context<Self>) {
        if matches!(self.sync, SyncState::Applying(_)) {
            return;
        }
        self.sync = SyncState::Closed;
        cx.notify();
    }
}
