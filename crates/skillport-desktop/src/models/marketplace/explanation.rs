use super::*;
use crate::models::detail::explanation::StreamSink;
impl MarketplaceModel {
    pub(super) fn clear_ai(&mut self) {
        self.summary_id += 1;
        self.summary = Default::default();
    }
    pub fn explain(&mut self, key: String, content: String, cx: &mut Context<Self>) {
        if self.summary.busy() || content.trim().is_empty() {
            return;
        }
        self.clear_ai();
        let id = self.summary_id;
        let key = format!("marketplace:{}:{key}", self.target);
        let generation = self.summary.start(&key);
        let (tx, rx) = async_channel::unbounded();
        let request = Request::Explain(key, content, crate::i18n::language().code().to_owned());
        let work = spawn_core(
            cx,
            self.source
                .call(self.target.clone(), request, Arc::new(StreamSink(tx))),
        );
        cx.spawn(async move |this, cx| {
            while let Ok(first) = rx.recv().await {
                if !this
                    .update(cx, |m, cx| {
                        if id != m.summary_id {
                            return false;
                        }
                        m.summary.accept(generation, first);
                        while let Ok(event) = rx.try_recv() {
                            m.summary.accept(generation, event)
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false)
                {
                    return;
                }
            }
            let result = work.await.unwrap_or_else(|_| Err(task_error()));
            let _ = this.update(cx, |m, cx| {
                if id == m.summary_id && m.summary.busy() {
                    m.summary.fail(result.err().unwrap_or_else(task_error));
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
}
