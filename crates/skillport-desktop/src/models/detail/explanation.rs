//! Request-scoped skill:explanation events.

use super::{spawn_core, state_error, task_error, DetailServices, DetailState, SkillDetailModel};
use crate::i18n;
use gpui::Context;
use skillport_core::events::CoreEvent;
use skillport_core::ipc_error::IpcError;
use skillport_core::{events::EventSink, operations::marketplace};
use std::sync::Arc;

#[derive(Default)]
pub struct Explanation {
    generation: u64,
    row: String,
    text: String,
    busy: bool,
    error: Option<IpcError>,
    fallback_tried: bool,
    agent_note: bool,
}

impl Explanation {
    pub fn start(&mut self, row: &str) -> u64 {
        self.generation += 1;
        self.row = row.to_owned();
        self.text.clear();
        self.error = None;
        self.fallback_tried = false;
        self.agent_note = false;
        self.busy = true;
        self.generation
    }

    pub fn accept(&mut self, generation: u64, event: CoreEvent) {
        if !self.busy || generation != self.generation {
            return;
        }
        match event {
            CoreEvent::ExplanationChunk(chunk) if chunk.skill_id == self.row => {
                self.text.push_str(&chunk.text)
            }
            CoreEvent::ExplanationComplete(done) if done.skill_id == self.row => {
                self.busy = false;
                if let Some(text) = done.explanation {
                    self.text = text;
                }
            }
            CoreEvent::ExplanationError(failure) if failure.skill_id == self.row => {
                // Never render a provider payload or the legacy free-form details.
                let code = failure
                    .error_info
                    .code
                    .as_deref()
                    .unwrap_or("ai.request_failed");
                self.fallback_tried = failure.error_info.fallback_tried;
                self.fail(IpcError::from_legacy_boundary(format!("{code}:")));
            }
            _ => {}
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn error(&self) -> Option<&IpcError> {
        self.error.as_ref()
    }
    pub fn fallback_tried(&self) -> bool {
        self.fallback_tried
    }
    pub fn agent_note(&self) -> bool {
        self.agent_note
    }
    pub(crate) fn fail(&mut self, error: IpcError) {
        self.busy = false;
        self.text.clear();
        self.error = Some(error);
    }
    pub fn busy(&self) -> bool {
        self.busy
    }
    pub fn waiting(&self) -> bool {
        self.busy && self.text.is_empty()
    }
}

pub(crate) struct StreamSink(pub(crate) async_channel::Sender<CoreEvent>);
impl EventSink for StreamSink {
    fn emit(&self, event: CoreEvent) {
        let _ = self.0.try_send(event);
    }
}

impl SkillDetailModel {
    pub fn explanation(&self) -> &Explanation {
        &self.explanation
    }

    pub(super) fn load_explanation(&mut self, cx: &mut Context<Self>) {
        let DetailState::Ready(detail) = &self.state else {
            return;
        };
        let row = detail
            .key
            .row_id
            .as_ref()
            .unwrap_or(&detail.key.skill_id)
            .clone();
        let core = cx.global::<DetailServices>().core.clone();
        let lang = i18n::language().code().to_owned();
        let generation = self.explanation.start(&row);
        let cached = spawn_core(cx, async move {
            let state = core.get().await.map_err(state_error)?;
            marketplace::get_skill_explanation(&state, row, lang).await
        });
        self.explanation_task = Some(cx.spawn(async move |this, cx| {
            let result = cached.await.unwrap_or_else(|_| Err(task_error()));
            let _ = this.update(cx, |model, cx| {
                let stream = &mut model.explanation;
                if stream.generation != generation {
                    return;
                }
                stream.busy = false;
                match result {
                    Ok(Some(entry)) => {
                        stream.text = entry.explanation;
                        stream.agent_note =
                            entry.model.is_some_and(|model| model.starts_with("agent:"));
                    }
                    Err(error) => stream.fail(error),
                    Ok(None) => {}
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub fn generate(&mut self, overwrite_agent: bool, cx: &mut Context<Self>) {
        let DetailState::Ready(detail) = &self.state else {
            return;
        };
        if self.explanation.busy
            || (self.explanation.agent_note && !overwrite_agent)
            || detail.document.raw.is_empty()
        {
            return;
        }
        let core = cx.global::<DetailServices>().core.clone();
        let row = self.explanation.row.clone();
        let lang = i18n::language().code().to_owned();
        let content = detail.document.raw.clone();
        let refresh = !self.explanation.text.is_empty();
        let generation = self.explanation.start(&row);
        // Each invocation has its own sink. Await its closure before inspecting
        // the operation result so a queued terminal event always wins.
        let (tx, rx) = async_channel::unbounded();
        let operation = spawn_core(cx, async move {
            let state = core.get().await.map_err(state_error)?;
            let sink = Arc::new(StreamSink(tx));
            if refresh {
                marketplace::refresh_skill_explanation(&state, sink, row, content, lang).await
            } else {
                marketplace::explain_skill_stream(&state, sink, row, content, lang).await
            }
        });
        self.explanation_task = Some(cx.spawn(async move |this, cx| {
            while let Ok(first) = rx.recv().await {
                if this
                    .update(cx, |model, cx| {
                        model.explanation.accept(generation, first);
                        while let Ok(next) = rx.try_recv() {
                            model.explanation.accept(generation, next);
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let result = operation.await.unwrap_or_else(|_| Err(task_error()));
            let _ = this.update(cx, |model, cx| {
                let stream = &mut model.explanation;
                if stream.generation == generation && stream.busy {
                    stream.fail(result.err().unwrap_or_else(task_error));
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::Explanation;
    use skillport_core::{
        events::CoreEvent,
        services::ai_provider::{ExplanationChunkPayload, ExplanationCompletePayload},
    };

    #[test]
    fn skill_explanation_errors_discard_partial_text_and_allow_retry() {
        use skillport_core::services::ai_provider::{
            ExplanationErrorInfo, ExplanationErrorKind, ExplanationErrorPayload,
        };
        let mut stream = Explanation::default();
        let request = stream.start("viewer");
        stream.accept(
            request,
            CoreEvent::ExplanationChunk(ExplanationChunkPayload {
                skill_id: "viewer".into(),
                text: "partial".into(),
            }),
        );
        stream.accept(
            request,
            CoreEvent::ExplanationError(ExplanationErrorPayload {
                skill_id: "viewer".into(),
                error: "raw provider text".into(),
                error_info: ExplanationErrorInfo {
                    code: Some("ai.timeout".into()),
                    message: "private response".into(),
                    details: "sensitive response".into(),
                    kind: ExplanationErrorKind::Unknown,
                    retryable: true,
                    fallback_tried: true,
                },
            }),
        );
        assert!(!stream.busy());
        assert!(stream.text().is_empty());
        let error = stream.error().unwrap();
        assert_eq!(error.code, "ai.timeout");
        assert!(!error.message.contains("private"));
        assert!(stream.fallback_tried());
        stream.start("viewer");
        assert!(stream.waiting() && stream.error().is_none());
    }

    #[test]
    fn skill_explanation_stream_ignores_other_rows_and_terminal_events() {
        let mut stream = Explanation::default();
        let row = "plugin:viewer";
        let chunk = |id: &str, text: &str| {
            CoreEvent::ExplanationChunk(ExplanationChunkPayload {
                skill_id: id.into(),
                text: text.into(),
            })
        };
        let first = stream.start(row);
        stream.accept(first, chunk("viewer", "wrong row"));
        assert!(stream.waiting());
        stream.accept(first, chunk(row, "old"));
        let second = stream.start(row);
        stream.accept(first, chunk(row, "stale"));
        assert!(stream.waiting());
        stream.accept(second, chunk(row, "New "));
        stream.accept(second, chunk(row, "answer"));
        assert_eq!(stream.text(), "New answer");
        stream.accept(
            second,
            CoreEvent::ExplanationComplete(ExplanationCompletePayload {
                skill_id: row.into(),
                explanation: Some("New answer.".into()),
            }),
        );
        stream.accept(second, chunk(row, "late"));
        assert_eq!(stream.text(), "New answer.");
        assert!(!stream.busy());
    }
}
