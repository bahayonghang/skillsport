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

pub struct Finished {
    pub key: String,
    pub central: bool,
    pub succeeded: usize,
    pub failures: Vec<(String, IpcError)>,
}
impl EventEmitter<Finished> for ObsidianModel {}

pub struct ObsidianModel {
    busy: std::collections::HashSet<String>,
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
            busy: Default::default(),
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
    pub(crate) fn importing(&self) -> impl Iterator<Item = &String> {
        self.busy.iter()
    }

    pub fn busy(&self, id: &str) -> bool {
        self.busy.contains(id)
    }

    pub fn row(&self, id: &str) -> Option<&Skill> {
        self.skills()?.rows.iter().find(|r| r.id == id)
    }

    pub fn read_document(
        &self,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Option<Task<Result<String, IpcError>>> {
        let key = SourceKey::from_skill(&self.selected()?.id, self.row(id)?);
        let load = spawn_core(cx, self.source.run(Request::Read(key)));
        Some(cx.spawn(
            async move |_, _| match load.await.unwrap_or_else(|_| Err(task_error()))? {
                Reply::Document(text) => Ok(text),
                _ => unreachable!(),
            },
        ))
    }

    pub fn import(
        &mut self,
        id: &str,
        destinations: Vec<Destination>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(row) = self.row(id) else {
            return false;
        };
        let central = matches!(destinations.as_slice(), [Destination::Central]);
        let mut seen = std::collections::HashSet::new();
        if !central
            && destinations.iter().any(|dest| match dest {
                Destination::Central => true,
                Destination::Platform { agent, .. } => agent.is_empty() || !seen.insert(agent),
            })
        {
            return false;
        }
        if destinations.is_empty() || (central && row.is_already_central) || self.busy(id) {
            return false;
        }
        let source = SourceKey::from_skill(&self.selected().expect("loaded vault").id, row);
        let epoch = self.epoch;
        self.busy.insert(id.into());
        cx.notify();
        // Never abort an in-flight copy. Re-enter GPUI before each subsequent
        // platform so switching targets also stops a Local → remote → Local batch.
        cx.spawn(async move |this, cx| {
            let mut outcome = Finished {
                key: source.id.clone(),
                central,
                succeeded: 0,
                failures: Vec::new(),
            };
            for destination in destinations {
                let label = match &destination {
                    Destination::Platform { agent, .. } => agent.clone(),
                    Destination::Central => String::new(),
                };
                let Ok(Some(job)) = this.update(cx, |m, cx| {
                    (m.epoch == epoch).then(|| {
                        spawn_core(
                            cx,
                            m.source.run(Request::Import(source.clone(), destination)),
                        )
                    })
                }) else {
                    return;
                };
                match job.await.unwrap_or_else(|_| Err(task_error())) {
                    Ok(Reply::Imported) => outcome.succeeded += 1,
                    Err(e) => outcome.failures.push((label, e)),
                    _ => unreachable!(),
                }
            }
            this.update(cx, |m, cx| {
                if m.epoch != epoch {
                    return;
                }
                m.busy.remove(&outcome.key);
                if central {
                    // The folder basename may exist in several vaults.
                    m.cache.clear();
                    if m.scan.is_none() {
                        m.load_selected(cx);
                    }
                }
                cx.emit(outcome);
                cx.notify();
            })
            .ok();
        })
        .detach();
        true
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
