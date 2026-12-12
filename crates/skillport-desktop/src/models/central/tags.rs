//! Only reviewed status and skill IDs survive the AI provider boundary.
use super::{
    progress::{Family, Status},
    transfer::Visit,
    *,
};
use skillport_core::{
    db::SkillAiTagReview,
    ipc_error::IpcResult,
    operations::{central_metadata as op, settings},
    services::ai_tagging::{AiTagProgressPayload, AiTagProgressStatus as Event},
};
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Default)]
pub(crate) struct Batch {
    pub items: BTreeMap<String, Status>,
    pub rate_limited: bool,
}

impl Batch {
    pub(super) fn receive(&mut self, p: &AiTagProgressPayload) {
        let Some(item) = p.skill_id.as_ref().and_then(|id| self.items.get_mut(id)) else {
            return;
        };
        *item = match p.status {
            Event::Running => Status::Running,
            Event::Succeeded => Status::Completed,
            Event::Failed => Status::Failed,
            _ => return,
        };
    }
}

#[derive(Clone)]
pub(crate) enum EditTags {
    Add(Vec<String>, Vec<String>),
    Create(String, Vec<String>),
    Remove(String, String),
    Accept(String, String),
    Replace(String, Vec<String>),
    Skip(String),
}

pub(crate) struct Profile {
    pub configured: bool,
    pub concurrency: usize,
    pub interval: u64,
    pub stop: bool,
}

impl CentralModel {
    pub(crate) fn reviews(
        &mut self,
        v: &Visit,
        cx: &mut Context<Self>,
    ) -> Task<IpcResult<Vec<SkillAiTagReview>>> {
        self.run(v, false, cx, |s| async move {
            op::get_pending_ai_tag_reviews(&s).await
        })
    }
    pub(crate) fn profile(
        &mut self,
        v: &Visit,
        cx: &mut Context<Self>,
    ) -> Task<IpcResult<Profile>> {
        self.run(v, false, cx, |s| async move {
            let configured = settings::get_ai_api_key_state(&s, None).await?.configured;
            let (concurrency, interval, stop) = op::ai_tag_rate_profile(&s).await?;
            Ok(Profile {
                configured,
                concurrency,
                interval,
                stop,
            })
        })
    }
    pub(crate) fn edit_tags(
        &mut self,
        v: &Visit,
        edit: EditTags,
        cx: &mut Context<Self>,
    ) -> Task<IpcResult<()>> {
        self.run(v, true, cx, move |s| async move {
            match edit {
                EditTags::Add(ids, tags) => op::assign_skill_tags(&s, ids, tags).await,
                EditTags::Create(name, ids) => {
                    let tag = op::create_skill_tag(&s, name, None, None).await?;
                    op::assign_skill_tags(&s, ids, vec![tag.id]).await
                }
                EditTags::Remove(id, tag) => op::unassign_skill_tags(&s, id, vec![tag]).await,
                EditTags::Accept(id, tag) => op::accept_ai_tag_review(&s, id, vec![tag]).await,
                EditTags::Skip(id) => op::skip_ai_tag_review(&s, id).await,
                EditTags::Replace(id, tags) => {
                    op::assign_skill_tags(&s, vec![id.clone()], tags).await?;
                    op::skip_ai_tag_review(&s, id).await
                }
            }
        })
    }
    pub(crate) fn suggest(
        &mut self,
        v: &Visit,
        ids: Vec<String>,
        cx: &mut Context<Self>,
    ) -> Task<IpcResult<()>> {
        static SEQUENCE: AtomicU64 = AtomicU64::new(1);
        let id = format!(
            "tag-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        );
        if ids.is_empty()
            || !self.current(v)
            || self.mutating()
            || !self.progress.begin(Family::Ai, &id)
        {
            return Task::ready(Err(task_error()));
        }
        self.tagging = Batch {
            items: ids.iter().map(|id| (id.clone(), Status::Idle)).collect(),
            rate_limited: false,
        };
        let job = id.clone();
        let events = self.events.clone();
        let task = self.run(v, true, cx, move |s| async move {
            let (rows, cancelled) = op::bulk_suggest_in_job(events, &s, ids, job).await?;
            let mut items = BTreeMap::new();
            let mut rate_limited = false;
            let mut reviews = 0;
            for row in rows {
                let error = row
                    .error
                    .as_deref()
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                rate_limited |= error.contains("429") || error.contains("rate limit");
                reviews += row.low_confidence_count;
                items.insert(
                    row.skill_id,
                    if row.succeeded {
                        Status::Completed
                    } else if cancelled && error.contains("cancel") {
                        Status::Cancelled
                    } else {
                        Status::Failed
                    },
                );
            }
            Ok((
                Batch {
                    items,
                    rate_limited,
                },
                cancelled,
                reviews,
            ))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |m, cx| {
                if m.progress.job(Family::Ai).id != id {
                    return Err(task_error());
                }
                let (batch, cancelled, reviews) = match result {
                    Ok(data) => data,
                    Err(e) => {
                        m.progress.finish(Family::Ai, &id, Status::Failed);
                        m.tagging
                            .items
                            .values_mut()
                            .for_each(|s| *s = Status::Failed);
                        cx.notify();
                        return Err(e);
                    }
                };
                let job = m.progress.mutable(Family::Ai);
                job.total = batch.items.len();
                job.completed = job.total;
                job.succeeded = batch
                    .items
                    .values()
                    .filter(|s| **s == Status::Completed)
                    .count();
                job.failed = batch
                    .items
                    .values()
                    .filter(|s| **s == Status::Failed)
                    .count();
                job.reviews = reviews;
                job.status = if cancelled {
                    Status::Cancelled
                } else if job.failed > 0 {
                    Status::Failed
                } else {
                    Status::Completed
                };
                m.tagging = batch;
                cx.notify();
                Ok(())
            })
            .unwrap_or_else(|_| Err(task_error()))
        })
    }
}
