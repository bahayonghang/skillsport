use super::*;
use crate::views::marketplace::Entry;

#[derive(Default)]
pub struct Document {
    pub body: Option<IpcResult<Arc<SkillDocument>>>,
    pub serial: u64,
    pub files: Vec<market::SkillsShFileEntry>,
    pub path: Option<String>,
}

pub(super) fn stale() -> IpcError {
    IpcError::new(
        "github_import.preview_mismatch",
        "The repository preview no longer matches. Preview again.",
        true,
    )
}

impl MarketplaceModel {
    pub fn close_detail(&mut self, cx: &mut Context<Self>) {
        self.clear_ai();
        self.detail = Document {
            serial: self.detail.serial + 1,
            ..Default::default()
        };
        cx.notify();
    }
    pub fn detail(&mut self, entry: Entry, cx: &mut Context<Self>) {
        self.close_detail(cx);
        let id = self.detail.serial;
        if matches!(
            entry.origin,
            crate::views::marketplace::Origin::Community { .. }
        ) {
            self.run(
                Request::Files(entry.repo.clone(), entry.id),
                cx,
                move |m, result, cx| {
                    if m.detail.serial != id {
                        return;
                    }
                    match result {
                        Ok(Reply::Files(files)) => {
                            let default = files
                                .iter()
                                .filter(|f| !f.is_dir && f.name.eq_ignore_ascii_case("SKILL.md"))
                                .min_by_key(|f| f.path.len())
                                .map(|f| f.path.clone());
                            m.detail.files = files;
                            if let Some(path) = default {
                                m.read_file(entry.repo, path, cx);
                            } else {
                                m.detail.body = Some(Err(stale()));
                            }
                        }
                        Err(e) => m.detail.body = Some(Err(e)),
                        _ => {}
                    }
                },
            );
            return;
        }
        let input = PreviewInput::new(&format!("https://github.com/{}", entry.repo), "");
        self.run(Request::Preview(input), cx, move |m, result, cx| {
            if id != m.detail.serial {
                return;
            }
            match result {
                Ok(Reply::Preview(snapshot)) => {
                    let Some(i) = entry.candidate(&snapshot.data) else {
                        m.detail.body = Some(Err(stale()));
                        return;
                    };
                    let data = &snapshot.data;
                    let req = Request::Markdown(
                        data.preview_id.clone(),
                        data.repo.clone(),
                        data.skills[i].source_path.clone(),
                    );
                    m.run(req, cx, move |m, reply, _| {
                        drop(snapshot);
                        m.finish_document(id, reply);
                    });
                }
                Err(error) => m.detail.body = Some(Err(error)),
                _ => {}
            }
        });
    }
    pub fn read_file(&mut self, repo: String, path: String, cx: &mut Context<Self>) {
        if !self
            .detail
            .files
            .iter()
            .any(|f| !f.is_dir && f.path == path)
        {
            return;
        }
        self.clear_ai();
        self.detail.serial += 1;
        self.detail.path = Some(path.clone());
        self.detail.body = None;
        let id = self.detail.serial;
        self.run(Request::Read(repo, path), cx, move |m, result, _| {
            m.finish_document(id, result)
        });
        cx.notify();
    }
    fn finish_document(&mut self, id: u64, result: IpcResult<Reply>) {
        if self.detail.serial == id {
            self.detail.body = Some(result.and_then(|reply| match reply {
                Reply::Text(text) => Ok(Arc::new(SkillDocument::parse(text))),
                _ => Err(task_error()),
            }));
        }
    }
}
