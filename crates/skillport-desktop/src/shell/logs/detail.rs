use super::*;
use crate::bridge::spawn_core;
use crate::models::logs::detail;
use crate::models::logs::LogError;
use skillport_core::ipc_error::IpcError;

impl Page {
    pub(super) fn open(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.active = index;
        w.focus(&self.focus, cx);
        match &self.layer().read(cx).rows {
            Rows::Runtime { lines, .. } => {
                if let Some(line) = lines.get(index) {
                    self.dialog(Entry::Runtime(line.clone()), w, cx);
                }
            }
            Rows::Operations { rows, .. } => {
                let Some(row) = rows.get(index) else {
                    return;
                };
                let id = row.id.clone();
                let core = self.core.clone();
                let task = spawn_core(cx, async move {
                    let row = detail(&core, id).await?;
                    let diag = Diagnostic::parse(row.details_json.as_deref());
                    Ok::<_, LogError>(Entry::Operation(Box::new((row, diag))))
                });
                self.detail = Some(cx.spawn_in(w, async move |this, cx| {
                    let result = task.await.unwrap_or(Err(LogError));
                    let _ = this.update_in(cx, |this, w, cx| match result {
                        Ok(entry) => this.dialog(entry, w, cx),
                        Err(LogError) => {
                            Toast::error(t(k::diagnostics::reasons::unavailable)).push(w, cx)
                        }
                    });
                }));
            }
        }
        cx.notify();
    }
    fn dialog(&self, entry: Entry, w: &mut Window, cx: &mut Context<Self>) {
        let runtime = matches!(entry, Entry::Runtime(_));
        let page = cx.weak_entity();
        let body = cx.new(|_| Detail {
            entry,
            expanded: false,
            page,
        });
        Dialog::new(
            "logs-detail",
            t(if runtime {
                k::runtime::lineDetail
            } else {
                k::detailTitle
            }),
        )
        .dismiss_on_backdrop()
        .width(
            (w.viewport_size().width - spacing::PAGE * 2.).min(size::DIALOG_W + size::MENU_MIN_W),
        )
        .body(body)
        .action(DialogAction::new("close", t(common::close), |_, _| {}))
        .open(w, cx);
    }
}

enum Entry {
    Operation(Box<(OperationLogEntry, Diagnostic)>),
    Runtime(RuntimeLogLine),
}
struct Detail {
    entry: Entry,
    expanded: bool,
    page: gpui::WeakEntity<Page>,
}

fn copy(text: String, w: &mut Window, cx: &mut App) {
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
    let toast = if cx
        .read_from_clipboard()
        .and_then(|item| item.text())
        .as_deref()
        == Some(&text)
    {
        Toast::success(t(k::copy::success))
    } else {
        Toast::error(t(k::copy::failure))
    };
    toast.push(w, cx);
}

pub(super) fn reason(code: &str) -> SharedString {
    crate::i18n::format_backend_error(&IpcError {
        code: code.into(),
        message: t(k::diagnostics::reasons::unavailable).to_string(),
        retryable: false,
        correlation_id: None,
    })
}
fn field(label: Key, value: impl Into<SharedString>, cx: &App) -> Div {
    row()
        .items_start()
        .child(
            div()
                .w(size::MENU_MIN_W)
                .flex_shrink_0()
                .text_color(theme::tokens(cx).muted)
                .child(t(label)),
        )
        .child(div().flex_1().min_w_0().child(value.into()))
}

impl Detail {
    fn link(&self, id: Option<&str>) -> Div {
        let Some(id) = id.and_then(correlation_id) else {
            return div().child(t(k::diagnostics::legacyId));
        };
        let text = id.to_owned();
        let jump = text.clone();
        let page = self.page.clone();
        let runtime = matches!(self.entry, Entry::Operation(_));
        column()
            .child(div().text_role(TextRole::Code).child(text.clone()))
            .child(
                row()
                    .flex_wrap()
                    .child(tagged(
                        "logs-copy-id",
                        Button::new("logs-copy-id", t(k::copy::id))
                            .on_click(move |_, w, cx| copy(text.clone(), w, cx)),
                    ))
                    .child(tagged(
                        "logs-jump",
                        Button::new(
                            "logs-jump",
                            t(if runtime {
                                k::diagnostics::viewRuntime
                            } else {
                                k::runtime::viewOperation
                            }),
                        )
                        .on_click(move |_, w, cx| {
                            ui::close_dialog("logs-detail", w, cx);
                            let _ = page.update(cx, |page, cx| {
                                page.change_layer(runtime, Some(jump.clone()), w, cx)
                            });
                        }),
                    )),
            )
    }

    fn operation(
        &self,
        row_data: &OperationLogEntry,
        diag: &Diagnostic,
        cx: &Context<Self>,
    ) -> Div {
        use k::diagnostics::{nextActions as actions, reasons, statusSummaries as summary};
        let r = row_data;
        let (summary, reason_key, next) = match r.status.as_str() {
            "started" => (summary::started, reasons::started, actions::started),
            "succeeded" => (summary::succeeded, reasons::succeeded, actions::succeeded),
            "cancelled" => (summary::cancelled, reasons::cancelled, actions::cancelled),
            "interrupted" => (
                summary::interrupted,
                reasons::unavailable,
                actions::interrupted,
            ),
            "partial" => (summary::partial, reasons::unavailable, actions::partial),
            "failed" => (summary::failed, reasons::unavailable, actions::failed),
            _ => (summary::default, reasons::unavailable, actions::default),
        };
        let mut body = column()
            .child(
                row()
                    .child(table::status(&r.status))
                    .child(display(&r.action)),
            )
            .child(t(summary))
            .child(field(
                k::diagnostics::reason,
                diag.code().map(reason).unwrap_or_else(|| t(reason_key)),
                cx,
            ))
            .child(field(
                k::diagnostics::nextAction,
                t(if diag.retryable() == Some(true) {
                    actions::retryable
                } else {
                    next
                }),
                cx,
            ))
            .child(
                div()
                    .text_role(TextRole::Title)
                    .child(t(k::diagnostics::title)),
            )
            .child(self.link(Some(&r.id)));
        if let Some(code) = diag.code() {
            body = body
                .child(field(k::fields::errorCode, display(code), cx))
                .child(field(
                    k::fields::errorCategory,
                    display(code.split('.').next().unwrap_or_default()),
                    cx,
                ));
        }
        if let Some(phase) = diag.phase() {
            body = body.child(field(k::fields::phase, display(phase), cx));
        }
        if let Some(retryable) = diag.retryable() {
            body = body.child(field(
                k::fields::retryable,
                t(if retryable {
                    k::diagnostics::retryableYes
                } else {
                    k::diagnostics::retryableNo
                }),
                cx,
            ));
        }
        body = body
            .child(
                div()
                    .text_role(TextRole::Title)
                    .child(t(k::diagnostics::metadata)),
            )
            .child(field(k::fields::createdAt, display(&r.created_at), cx))
            .child(field(k::fields::level, display(&r.level), cx))
            .child(field(
                k::fields::targetKind,
                table::target(&r.target_kind),
                cx,
            ))
            .child(field(k::fields::category, display(&r.category), cx))
            .child(field(
                k::fields::duration,
                view::duration(r.duration_ms.map(|v| v as f64)),
                cx,
            ));
        if let Some(id) = &r.batch_id {
            body = body.child(field(k::fields::batchId, id.clone(), cx));
        }
        if !diag.failures.is_empty() {
            body = body.child(t(k::fields::failures)).children(
                diag.failures
                    .iter()
                    .map(|code| div().child(format!("{code} · {}", reason(code)))),
            );
        }
        if diag.truncated > 0 {
            body = body.child(t_count(
                k::diagnostics::failuresTruncated,
                diag.truncated,
                &[],
            ));
        }
        if let Some(text) = diag.pretty() {
            body = body.child(tagged(
                "logs-expand",
                Button::new("logs-expand", t(k::diagnostics::structuredDetails))
                    .expanded(self.expanded)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.expanded = !this.expanded;
                        cx.notify();
                    })),
            ));
            if self.expanded {
                body = body
                    .child(tagged(
                        "logs-safe-json",
                        div().text_role(TextRole::Code).child(text.clone()),
                    ))
                    .child(
                        Button::new("copy-json", t(k::copy::json))
                            .on_click(move |_, w, cx| copy(text.clone(), w, cx)),
                    );
            }
        } else {
            body = body.child(t(if diag.invalid {
                k::diagnostics::detailsInvalid
            } else {
                k::diagnostics::detailsEmpty
            }));
        }
        body
    }
}
impl Render for Detail {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match &self.entry {
            Entry::Operation(pair) => self.operation(&pair.0, &pair.1, cx),
            Entry::Runtime(line) => {
                let raw = line.raw.clone();
                let mut body = column()
                    .child(table::origin(line))
                    .child(field(
                        k::runtime::fields::timestamp,
                        display(line.timestamp.as_deref().unwrap_or_default()),
                        cx,
                    ))
                    .child(field(k::runtime::fields::source, display(&line.source), cx))
                    .child(field(
                        k::fields::level,
                        display(line.level.as_deref().unwrap_or_default()),
                        cx,
                    ))
                    .child(self.link(line.operation_id.as_deref()));
                if !raw.is_empty() {
                    body = body
                        .child(div().text_role(TextRole::Code).child(raw.clone()))
                        .child(
                            Button::new("copy-runtime", t(k::runtime::copyRaw))
                                .on_click(move |_, w, cx| copy(raw.clone(), w, cx)),
                        );
                }
                body
            }
        };
        div()
            .id("logs-detail-scroll")
            .max_h(w.viewport_size().height - size::TITLE_BAR - size::PAGE_HEADER * 3.)
            .overflow_y_scroll()
            .child(content)
    }
}
