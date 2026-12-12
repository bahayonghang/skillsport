//! A Local target owns the vault catalog and detail cache. Replacing a read
//! drops its bridge task. Writes may finish, but cannot publish to a new epoch.
use super::core_future::{task_error, CoreFuture};
use crate::{bridge::spawn_core, views::obsidian as view};
use gpui::{Context, EventEmitter, Task};
use skillport_core::{
    ipc_error::IpcError,
    services::obsidian::{ObsidianSkill as Skill, ObsidianVault as Vault},
};
use std::{collections::HashMap, sync::Arc};

mod source;
pub use skillport_core::operations::obsidian::{Destination, SourceKey};
pub use source::CoreSource;

#[cfg(test)]
mod tests;

pub trait Source: Send + Sync + 'static {
    fn run(&self, request: Request) -> CoreFuture<Reply>;
}

pub struct Skills {
    pub rows: Vec<Skill>,
    pub summaries: HashMap<String, String>,
}

pub enum Request {
    Vaults,
    Skills(String),
    Reveal(String),
    Read(SourceKey),
    Import(SourceKey, Destination),
}

pub enum Reply {
    Vaults(Vec<Vault>),
    Skills(Skills),
    Revealed,
    Document(String),
    Imported,
}

pub struct RevealFailed(pub IpcError);
impl EventEmitter<RevealFailed> for ObsidianModel {}

pub struct ObsidianModel {
    source: Arc<dyn Source>,
    pub local: bool,
    pub epoch: u64,
    pub vaults: Vec<Vault>,
    requested: Option<String>,
    cache: HashMap<String, Arc<Skills>>,
    scan: Option<Task<()>>,
    detail: Option<Task<()>>,
    error: Option<IpcError>,
}

impl ObsidianModel {
    pub fn new(source: Arc<dyn Source>) -> Self {
        Self {
            source,
            local: false,
            epoch: 0,
            vaults: vec![],
            requested: None,
            cache: HashMap::new(),
            scan: None,
            detail: None,
            error: None,
        }
    }
    pub fn set_local(&mut self, local: bool, cx: &mut Context<Self>) {
        if self.local == local {
            return;
        }
        let epoch = self.epoch + 1;
        *self = Self::new(self.source.clone());
        self.local = local;
        self.epoch = epoch;
        if local {
            self.reload(cx);
        } else {
            cx.notify();
        }
    }
    pub fn selected(&self) -> Option<&Vault> {
        view::selected(&self.vaults, self.requested.as_deref())
    }
    pub fn skills(&self) -> Option<&Arc<Skills>> {
        self.cache.get(&self.selected()?.id)
    }
    pub fn error(&self) -> Option<&IpcError> {
        self.error.as_ref()
    }
    pub fn loading(&self) -> bool {
        self.scan.is_some() || self.detail.is_some()
    }
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        if !self.local {
            return;
        }
        self.detail = None;
        self.cache.clear();
        self.error = None;
        let task = spawn_core(cx, self.source.run(Request::Vaults));
        self.scan = Some(cx.spawn(async move |this, cx| {
            let reply = task.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |m, cx| {
                m.scan = None;
                match reply {
                    Ok(Reply::Vaults(vaults)) => {
                        m.vaults = vaults;
                        m.load_selected(cx);
                    }
                    Err(e) => m.error = Some(e),
                    _ => unreachable!(),
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
    pub fn select(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        if !self.local || self.requested == id {
            return;
        }
        self.requested = id;
        if self.scan.is_none() {
            self.load_selected(cx);
        }
        cx.notify();
    }
    fn load_selected(&mut self, cx: &mut Context<Self>) {
        self.detail = None;
        self.error = None;
        let Some(vault) = self.selected() else {
            return;
        };
        if self.cache.contains_key(&vault.id) {
            return;
        }
        let id = vault.id.clone();
        let task = spawn_core(cx, self.source.run(Request::Skills(id.clone())));
        self.detail = Some(cx.spawn(async move |this, cx| {
            let reply = task.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |m, cx| {
                m.detail = None;
                match reply {
                    Ok(Reply::Skills(data)) => {
                        if let Some(v) = m.vaults.iter_mut().find(|v| v.id == id) {
                            v.skill_count = data.rows.len();
                        }
                        m.cache.insert(id, Arc::new(data));
                    }
                    Err(e) => m.error = Some(e),
                    _ => unreachable!(),
                }
                cx.notify();
            })
            .ok();
        }));
    }
    pub fn reveal(&self, cx: &mut Context<Self>) {
        let Some(vault) = self.selected() else {
            return;
        };
        let task = spawn_core(cx, self.source.run(Request::Reveal(vault.path.clone())));
        let epoch = self.epoch;
        cx.spawn(async move |this, cx| {
            if let Err(e) = task.await.unwrap_or_else(|_| Err(task_error())) {
                this.update(cx, |m, cx| {
                    if m.epoch == epoch {
                        cx.emit(RevealFailed(e));
                    }
                })
                .ok();
            }
        })
        .detach();
    }
}
