//! What a project's own skill looks like inside, read for the detail dialog.
use super::*;
use crate::views::skill_document::SkillDocument;
use skillport_core::{ipc_error::IpcResult, services::central_skills::DirectoryTreeEntry};

/// One reading. A tree that cannot be listed does not hide the document, nor
/// the other way round.
pub struct Preview {
    pub document: IpcResult<SkillDocument>,
    pub files: IpcResult<Arc<Vec<DirectoryTreeEntry>>>,
}

/// The skill at one location of one project. It belongs to the dialog that
/// shows it: once that is gone, a late answer has nowhere to go.
pub struct PreviewModel {
    source: Arc<dyn ProjectsSource>,
    project: String,
    location: SkillLocationId,
    read: Option<Arc<Preview>>,
    load: Option<Task<()>>,
}

impl ProjectsModel {
    pub fn preview(
        &self,
        project: &str,
        location: SkillLocationId,
        cx: &mut App,
    ) -> Entity<PreviewModel> {
        let source = self.source.clone();
        let project = project.to_owned();
        cx.new(|cx| {
            let mut model = PreviewModel {
                source,
                project,
                location,
                read: None,
                load: None,
            };
            model.reload(cx);
            model
        })
    }
}

impl PreviewModel {
    pub fn project(&self) -> &str {
        &self.project
    }

    pub fn location(&self) -> &SkillLocationId {
        &self.location
    }

    /// `None` until the first answer, and while a retry runs.
    pub fn read(&self) -> Option<&Arc<Preview>> {
        self.read.as_ref()
    }

    /// Read again after a failure.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.read = None;
        self.reload(cx);
    }

    /// Read again; what is shown stays until the answer is there.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let read = self
            .source
            .preview(self.project.clone(), self.location.clone());
        let work = spawn_core(cx, read);
        self.load = Some(cx.spawn(async move |this, cx| {
            let reply = work.await.unwrap_or_else(|_| Err(task_error()));
            let read = reply.unwrap_or_else(|error| Preview {
                document: Err(error.clone()),
                files: Err(error),
            });
            this.update(cx, |model, cx| {
                model.load = None;
                model.read = Some(Arc::new(read));
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}
