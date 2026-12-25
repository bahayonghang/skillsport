//! Target-scoped Usage. Replacing a task drops the GPUI continuation (and its
//! core handle). Only a completed snapshot can replace the visible source.
mod source;
mod unlink;
use crate::views::usage::Install;
pub use source::CoreSource;
pub use unlink::Unlink;

pub enum Notice {
    Unlink { total: usize, failed: usize },
    Cached,
}
impl gpui::EventEmitter<Notice> for UsageModel {}

use super::core_future::{task_error, CoreFuture};
use crate::bridge::spawn_core;
use gpui::{Context, Task};
use skillport_core::{
    ipc_error::{IpcError, IpcResult},
    services::usage::{
        aggregate::{SkillUsageDetail, UnusedSkillsReport},
        UsagePageSnapshot, UsageRefreshResult, UsageScopeInfo,
    },
};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Unlink(Install),
    Refresh(bool, Option<String>),
    Page(Option<String>),
    Unused(Option<String>),
    Detail(String, Option<String>),
}
pub enum Reply {
    Removed,
    Refresh(Box<UsageRefreshResult>),
    Page(UsagePageSnapshot),
    Unused(UnusedSkillsReport),
    Detail(SkillUsageDetail),
}

pub trait Source: Send + Sync + 'static {
    fn call(&self, target: String, request: Request) -> CoreFuture<Reply>;

    /// The local date, which is also the one the core ends its 16 weeks on.
    fn today(&self) -> chrono::NaiveDate {
        chrono::Local::now().date_naive()
    }
}

#[derive(Default)]
struct Reads {
    refresh: Option<Task<()>>,
    page: Option<Task<()>>,
    unused: Option<Task<()>>,
    detail: Option<Task<()>>,
    page_revision: u64,
    scan_revision: u64,
}
pub struct UsageModel {
    backend: Arc<dyn Source>,
    target: String,
    switching: Option<String>,
    reads: Reads,
    intent: Option<String>,
    pub dialog: Option<Unlink>,
    removal: Option<Task<()>>,
    pub detail: Option<(String, Option<IpcResult<Arc<SkillUsageDetail>>>)>,
    pub page: Option<Arc<UsagePageSnapshot>>,
    pub source: Option<String>,
    pub scope: Option<UsageScopeInfo>,
    pub error: Option<IpcError>,
    pub cached: bool,
    pub refreshing: bool,
    pub loading: bool,
    pub scanning: bool,
    pub unused: Option<Arc<UnusedSkillsReport>>,
    pub unused_error: Option<IpcError>,
    pub unused_loading: bool,
}

impl UsageModel {
    pub fn new(backend: Arc<dyn Source>) -> Self {
        Self {
            backend,
            target: String::new(),
            switching: None,
            reads: Reads::default(),
            intent: None,
            detail: None,
            dialog: None,
            removal: None,
            page: None,
            source: None,
            scope: None,
            error: None,
            cached: false,
            refreshing: false,
            loading: false,
            scanning: false,
            unused: None,
            unused_error: None,
            unused_loading: false,
        }
    }

    pub fn target_id(&self) -> &str {
        &self.target
    }

    pub fn today(&self) -> chrono::NaiveDate {
        self.backend.today()
    }

    pub fn enter(&mut self, id: &str, now: i64, cx: &mut Context<Self>) {
        let changed = !self.target.is_empty() && self.target != id;
        if changed {
            *self = Self::new(self.backend.clone());
        }
        self.target = id.into();
        let last = self.page.as_ref().and_then(|p| p.overview.last_scan_ms);
        if last.is_none_or(|t| now.saturating_sub(t) > 300_000) {
            self.refresh(changed, cx);
        } else if self.unused.is_none() && !self.unused_loading {
            self.read_unused(false, cx);
        }
    }

    fn run(
        &self,
        request: Request,
        cx: &mut Context<Self>,
        finish: impl FnOnce(&mut Self, IpcResult<Reply>, &mut Context<Self>) + 'static,
    ) -> Task<()> {
        let task = spawn_core(cx, self.backend.call(self.target.clone(), request));
        cx.spawn(async move |this, cx| {
            let reply = task.await.unwrap_or_else(|_| Err(task_error()));
            this.update(cx, |m, cx| {
                finish(m, reply, cx);
                cx.notify()
            })
            .ok();
        })
    }

    pub fn refresh(&mut self, force: bool, cx: &mut Context<Self>) {
        if self.refreshing || self.target.is_empty() {
            return;
        }
        self.refreshing = true;
        self.error = None;
        let revision = self.reads.page_revision;
        let scan = self.reads.scan_revision;
        let source = self.source.clone();
        self.reads.refresh = Some(self.run(
            Request::Refresh(force, source.clone()),
            cx,
            move |m, result, cx| {
                m.refreshing = false;
                match result {
                    Ok(Reply::Refresh(data)) if data.scope.target_id == m.target => {
                        m.scope = Some(data.scope);
                        if data.refresh_error.is_some() && !data.used_cached_data {
                            // The core also returns a page-shaped payload for a
                            // connection failure without a prior successful scan.
                            m.cached = m.page.is_some();
                            let code = "usage.remote_transport";
                            m.error = Some(IpcError::new(
                                code,
                                skillport_core::ipc_error::public_message_for_code(code)
                                    .expect("reviewed usage error"),
                                true,
                            ));
                            return;
                        }
                        m.cached = data.used_cached_data && data.refresh_error.is_some();
                        if m.cached {
                            cx.emit(Notice::Cached);
                        }
                        m.scanning = data.scanning && m.reads.scan_revision == scan;
                        if m.reads.page_revision != revision || m.intent != source {
                            m.read_page(false, cx);
                        } else {
                            m.publish(
                                UsagePageSnapshot {
                                    overview: data.overview,
                                    recent: data.recent,
                                    providers: data.providers,
                                },
                                source,
                                false,
                                cx,
                            )
                        }
                    }
                    other => {
                        m.cached = m.page.is_some();
                        m.error = Some(other.err().unwrap_or_else(task_error));
                    }
                }
            },
        ));
        cx.notify();
    }

    pub fn detail(&mut self, skill: String, cx: &mut Context<Self>) {
        self.detail = Some((skill.clone(), None));
        self.reads.detail = Some(self.run(
            Request::Detail(skill.clone(), self.source.clone()),
            cx,
            move |m, result, _| {
                let data = match result {
                    Ok(Reply::Detail(detail)) if detail.skill == skill => Ok(Arc::new(detail)),
                    other => Err(other.err().unwrap_or_else(task_error)),
                };
                m.detail = Some((skill, Some(data)));
            },
        ));
        cx.notify();
    }
    pub fn close_detail(&mut self, cx: &mut Context<Self>) {
        self.reads.detail = None;
        self.detail = None;
        cx.notify();
    }

    pub fn select(&mut self, source: Option<String>, cx: &mut Context<Self>) {
        if self.intent == source {
            return;
        }
        self.intent = source;
        self.error = None;
        self.read_page(false, cx);
    }

    pub fn switching(&mut self, id: Option<&str>, cx: &mut Context<Self>) {
        if self.switching.as_deref() == id {
            return;
        }
        self.switching = id.map(str::to_owned);
        if id.is_some() {
            self.dialog = None;
            self.removal = None;
            cx.notify();
        }
    }
    pub fn target_changed(&mut self, id: &str, cx: &mut Context<Self>) {
        // A successful core switch can reach the pump before TargetSwitched.
        // Ignore a delayed event for any other target or an unmounted page.
        if !self.target.is_empty() && self.switching.as_deref() == Some(id) && self.target != id {
            self.enter(id, 0, cx);
        }
    }
    pub fn scan_completed(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.target != id {
            return;
        }
        self.reads.scan_revision += 1;
        self.scanning = false;
        self.read_page(true, cx);
    }

    fn read_page(&mut self, silent: bool, cx: &mut Context<Self>) {
        self.reads.page_revision += 1;
        if !silent {
            self.loading = true
        }
        let source = self.intent.clone();
        self.reads.page = Some(self.run(
            Request::Page(source.clone()),
            cx,
            move |m, result, cx| match result {
                Ok(Reply::Page(page)) => m.publish(page, source, silent, cx),
                other => {
                    m.loading = false;
                    m.intent.clone_from(&m.source);
                    if !silent {
                        m.error = Some(other.err().unwrap_or_else(task_error))
                    }
                }
            },
        ));
        cx.notify();
    }

    fn publish(
        &mut self,
        page: UsagePageSnapshot,
        source: Option<String>,
        silent: bool,
        cx: &mut Context<Self>,
    ) {
        if source.as_ref().is_some_and(|s| {
            !page
                .providers
                .iter()
                .any(|p| p.display_name == *s && p.call_count > 0)
        }) {
            self.intent = None;
            self.read_page(silent, cx);
            return;
        }
        if self.source != source {
            self.close_detail(cx);
            self.unused = None;
            self.unused_error = None;
        }
        self.page = Some(Arc::new(page));
        self.source = source;
        self.loading = false;
        self.error = None;
        self.read_unused(silent, cx);
    }

    pub fn read_unused(&mut self, silent: bool, cx: &mut Context<Self>) {
        // Without rows on the page there is nothing to keep quiet about: a
        // failure would leave it waiting for them.
        let silent = silent && self.unused.is_some();
        if !silent {
            self.unused_loading = true;
            self.unused_error = None;
        }
        self.reads.unused = Some(self.run(
            Request::Unused(self.source.clone()),
            cx,
            move |m, result, _| {
                m.unused_loading = false;
                match result {
                    Ok(Reply::Unused(report)) => {
                        m.sync_dialog(&report);
                        m.unused = Some(Arc::new(report));
                        m.unused_error = None;
                    }
                    other if !silent => {
                        m.unused_error = Some(other.err().unwrap_or_else(task_error))
                    }
                    _ => {}
                }
            },
        ));
        cx.notify();
    }
}
#[cfg(test)]
mod tests;
