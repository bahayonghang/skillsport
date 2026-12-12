//! One target-scoped Marketplace session shared by the page, Central and deep links.
mod browse;
mod community;
mod detail;
mod explanation;
mod source;
use crate::{
    bridge::spawn_core,
    models::core_future::task_error,
    views::{
        marketplace::{progress_percent, PreviewInput, Review},
        skill_document::SkillDocument,
    },
};
pub use browse::Directory;
pub use community::CommunityState;
pub use detail::Document;
use gpui::{Context, EventEmitter};
use skillport_core::{
    events::{CoreEvent, EventSink},
    ipc_error::{IpcError, IpcResult},
    operations::{github_import as git, marketplace as market},
};
pub use source::*;
use std::sync::Arc;

#[derive(Default)]
pub struct Wizard {
    pub pending: bool,
    pub confirming: bool,
    pub progress: Option<u8>,
    pub error: Option<IpcError>,
    pub preview: Option<Preview>,
    pub result: Option<git::GitHubRepoImportResult>,
    pub selected: usize,
    pub markdown: Option<IpcResult<SkillDocument>>,
    document_id: u64,
    import_attempt: u64,
}

pub struct Preview {
    input: PreviewInput,
    snapshot: Snapshot,
    pub review: Review,
}

impl Preview {
    pub fn data(&self) -> &git::GitHubRepoPreview {
        &self.snapshot.data
    }
}

pub enum Notice {
    Imported,
    Failed(IpcError),
    PasswordSaved,
}
pub struct MarketplaceModel {
    source: Arc<dyn Source>,
    pub wizard: Wizard,
    pub directory: Directory,
    pub community: CommunityState,
    pub detail: Document,
    pub summary: crate::models::detail::explanation::Explanation,
    summary_id: u64,
    target: String,
    generation: u64,
    session: u64,
    pub registries: Vec<market::SkillRegistry>,
    pub registry_error: Option<IpcError>,
    pub loading_registries: bool,
    registry_request: u64,
}
impl EventEmitter<Notice> for MarketplaceModel {}

struct Progress(async_channel::Sender<u8>);
impl EventSink for Progress {
    fn emit(&self, event: CoreEvent) {
        if let CoreEvent::GithubImportProgress(p) = event {
            let _ = self.0.force_send(progress_percent(
                p.completed_files,
                p.total_files,
                p.completed_bytes,
                p.total_bytes,
            ));
        }
    }
}

impl MarketplaceModel {
    pub fn new(source: Arc<dyn Source>) -> Self {
        Self {
            source,
            target: String::new(),
            generation: 0,
            session: 0,
            wizard: Wizard::default(),
            directory: Directory::default(),
            community: CommunityState::default(),
            detail: Default::default(),
            summary: Default::default(),
            summary_id: 0,
            registries: vec![],
            registry_error: None,
            loading_registries: false,
            registry_request: 0,
        }
    }
    pub fn bind(&mut self, target: &str, cx: &mut Context<Self>) {
        if self.target == target {
            return;
        }
        self.generation += 1;
        self.target = target.into();
        self.registries.clear();
        self.directory = Directory::default();
        self.community = CommunityState::default();
        self.detail = Document::default();
        self.registry_error = None;
        self.loading_registries = false;
        self.reset(cx);
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.clear_ai();
        self.session += 1;
        self.wizard = Wizard::default();
        cx.notify();
    }
    pub fn registries(&mut self, cx: &mut Context<Self>) {
        self.registry_request += 1;
        let id = self.registry_request;
        self.loading_registries = true;
        cx.notify();
        self.run(Request::Registries, cx, move |m, result, _| {
            if id != m.registry_request {
                return;
            }
            m.loading_registries = false;
            match result {
                Ok(Reply::Registries(r)) => {
                    m.registries = r;
                    m.registry_error = None;
                }
                Err(e) => m.registry_error = Some(e),
                _ => {}
            }
        });
    }
    fn run(
        &self,
        request: Request,
        cx: &mut Context<Self>,
        apply: impl FnOnce(&mut Self, IpcResult<Reply>, &mut Context<Self>) + 'static,
    ) {
        let generation = self.generation;
        let session = self.session;
        let (tx, rx) = async_channel::bounded(1);
        let track = matches!(request, Request::Confirm(..));
        let attempt = self.wizard.import_attempt;
        let work = spawn_core(
            cx,
            self.source
                .call(self.target.clone(), request, Arc::new(Progress(tx))),
        );
        if track {
            cx.spawn(async move |this, cx| {
                while let Ok(percent) = rx.recv().await {
                    if !this
                        .update(cx, |m, cx| {
                            if m.session != session
                                || m.wizard.import_attempt != attempt
                                || m.wizard.progress.is_none()
                            {
                                return false;
                            }
                            m.wizard.progress = Some(percent);
                            cx.notify();
                            true
                        })
                        .unwrap_or(false)
                    {
                        break;
                    }
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(17))
                        .await;
                }
            })
            .detach();
        }
        // Let writes finish and let orphaned previews reach the cleanup guard.
        cx.spawn(async move |this, cx| {
            let reply = work.await.unwrap_or_else(|_| Err(task_error()));
            let _ = this.update(cx, |m, cx| {
                if m.generation == generation {
                    apply(m, reply, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }
    pub fn preview(
        &mut self,
        input: PreviewInput,
        focus: Option<crate::views::marketplace::Entry>,
        cx: &mut Context<Self>,
    ) {
        if self.wizard.progress.is_some() || input.url.is_empty() {
            return;
        }
        self.reset(cx);
        self.wizard.pending = true;
        let session = self.session;
        self.run(Request::Preview(input.clone()), cx, move |m, result, cx| {
            if m.session != session {
                return;
            }
            m.wizard.pending = false;
            match result {
                Ok(Reply::Preview(snapshot)) => {
                    let mut review = Review::new(&snapshot.data);
                    let mut index = 0;
                    if let Some(entry) = focus {
                        let Some(selected) = entry.candidate(&snapshot.data) else {
                            m.wizard.error = Some(detail::stale());
                            return;
                        };
                        index = selected;
                        for (i, c) in review.choices.iter_mut().enumerate() {
                            c.selected = i == index;
                        }
                    }
                    m.wizard.preview = Some(Preview {
                        input,
                        snapshot,
                        review,
                    });
                    m.select(index, cx);
                }
                Err(e) => m.wizard.error = Some(e),
                _ => {}
            }
        });
    }
    pub fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(p) = &self.wizard.preview else {
            return;
        };
        let data = p.data();
        let Some(skill) = data.skills.get(index) else {
            return;
        };
        let req = Request::Markdown(
            data.preview_id.clone(),
            data.repo.clone(),
            skill.source_path.clone(),
        );
        self.clear_ai();
        self.wizard.selected = index;
        self.wizard.markdown = None;
        self.wizard.document_id += 1;
        let id = (self.session, self.wizard.document_id);
        self.run(req, cx, move |m, result, _| {
            if id == (m.session, m.wizard.document_id) {
                m.wizard.markdown = Some(result.and_then(|r| match r {
                    Reply::Text(body) => Ok(SkillDocument::parse(body)),
                    _ => Err(task_error()),
                }));
            }
        });
        cx.notify();
    }
    pub fn confirm(&mut self, password_missing: bool, cx: &mut Context<Self>) {
        let Some(p) = &self.wizard.preview else {
            return;
        };
        if !self.wizard.confirming || self.wizard.pending || !p.review.can_confirm(password_missing)
        {
            return;
        }
        let request = Request::Confirm(
            p.data().preview_id.clone(),
            p.input.clone(),
            p.review.selections(),
        );
        self.wizard.import_attempt += 1;
        self.wizard.progress = Some(0);
        self.wizard.pending = true;
        self.wizard.error = None;
        let session = self.session;
        self.run(request, cx, move |m, result, cx| {
            if session != m.session {
                return;
            }
            m.wizard.pending = false;
            m.wizard.progress = None;
            match result {
                Ok(Reply::Imported(result)) => {
                    if let Some(p) = &mut m.wizard.preview {
                        p.snapshot.consumed();
                    }
                    m.reset(cx);
                    m.wizard.result = Some(result);
                    m.registries(cx);
                    cx.emit(Notice::Imported);
                }
                Err(error) => {
                    cx.emit(Notice::Failed(error.clone()));
                    m.wizard.error = Some(error);
                }
                _ => {}
            }
        });
        cx.notify();
    }
    pub fn password(&mut self, value: String, cx: &mut Context<Self>) {
        if value.is_empty() || self.wizard.pending {
            return;
        }
        self.wizard.pending = true;
        let session = self.session;
        self.run(Request::Password(value), cx, move |m, result, cx| {
            if session != m.session {
                return;
            }
            m.wizard.pending = false;
            m.wizard.error = result.err();
            if m.wizard.error.is_none() {
                cx.emit(Notice::PasswordSaved);
            }
        });
        cx.notify();
    }
}
