use super::*;
use crate::models::logs::LogError;

impl Page {
    pub(super) fn header(&self, data: &Layer, dense: bool, cx: &Context<Self>) -> ui::PageHeader {
        let mut header = ui::PageHeader::new("logs-header", t(k::title));
        let disabled = self.writing.is_some() || data.selection().is_none();
        let clear = if self.runtime {
            k::runtime::clearSelected
        } else {
            k::clear
        };
        let export = if self.runtime {
            k::exportFile
        } else {
            k::exportMatches
        };
        if self.width >= size::DASHBOARD_SPLIT {
            header = header.action(
                Button::new("logs-export", t(export))
                    .disabled(disabled)
                    .on_click(cx.listener(|page, _, w, cx| page.save(w, cx))),
            );
        } else {
            header = header.action(
                IconButton::new("logs-export", IconName::ArrowUp, t(export))
                    .disabled(disabled)
                    .on_click(cx.listener(|page, _, w, cx| page.save(w, cx))),
            );
        }
        header
            .action(tagged(
                "logs-density",
                IconButton::new(
                    "logs-density",
                    if dense {
                        IconName::ArrowDown
                    } else {
                        IconName::FileText
                    },
                    t(if dense {
                        k::density::comfortable
                    } else {
                        k::density::compact
                    }),
                )
                .on_click(move |_, _, cx| {
                    SettingsModel::global(cx).update(cx, |s, cx| {
                        s.set_logs_density(
                            if dense {
                                LogsDensity::Comfortable
                            } else {
                                LogsDensity::Compact
                            },
                            cx,
                        )
                    });
                }),
            ))
            .action(
                IconButton::new("logs-refresh", IconName::RefreshCw, t(common::refresh))
                    .on_click(cx.listener(|page, _, _, cx| page.refresh(cx))),
            )
            .action(tagged(
                "logs-clear",
                IconButton::new("logs-clear", IconName::Delete, t(clear))
                    .disabled(disabled)
                    .on_click(cx.listener(|page, _, w, cx| page.confirm(w, cx))),
            ))
    }
    pub(super) fn toolbar(&self, data: &Layer, cx: &Context<Self>) -> Div {
        let page = cx.entity();
        let toggle = ui::Segmented::new("log-layer", t(k::console::modeLabel))
            .items([
                t(k::console::modes::operation),
                t(k::console::modes::runtime),
            ])
            .selected(usize::from(self.runtime))
            .on_change(move |i, w, cx| {
                page.update(cx, |page, cx| page.change_layer(i == 1, None, w, cx))
            });
        let mut top = row().flex_shrink_0().flex_wrap().child(toggle).child(
            div()
                .min_w(size::SELECT_MIN_W)
                .flex_1()
                .child(ui::search_input("logs-search", self.input())),
        );
        let mut actions = row().flex_wrap().flex_shrink_0();
        let filter = &data.filter;
        if let Rows::Runtime {
            files, selected, ..
        } = &data.rows
        {
            let layer = self.layer().clone();
            actions = actions.child(
                div().w(size::SIDEBAR_W).child(
                    ui::Select::new("log-file", t(k::runtime::files))
                        .options(files.iter().map(|f| f.name().to_owned().into()))
                        .selected(files.iter().position(|f| Some(f) == selected.as_ref()))
                        .on_change(move |i, _, cx| layer.update(cx, |l, cx| l.select(i, cx))),
                ),
            );
        } else {
            let today = chrono::Local::now().date_naive().to_string();
            for (tag, key, value, selected) in [
                (
                    "logs-today",
                    k::quickFilters::today,
                    "today",
                    filter.from == today && filter.to == today,
                ),
                (
                    "logs-failed",
                    k::quickFilters::failed,
                    "failed",
                    filter.status == "failed",
                ),
                (
                    "logs-local",
                    k::quickFilters::local,
                    "local",
                    filter.target == "local",
                ),
                (
                    "logs-ssh",
                    k::quickFilters::ssh,
                    "ssh",
                    filter.target == "ssh",
                ),
                (
                    "logs-wsl",
                    k::quickFilters::wsl,
                    "wsl",
                    filter.target == "wsl",
                ),
            ] {
                let button = Button::new(tag, t(key));
                let button = if selected {
                    button.primary()
                } else {
                    button.ghost()
                };
                actions = actions.child(tagged(
                    tag,
                    button.on_click(cx.listener(move |page, _, w, cx| {
                        let mut filter = page.layer().read(cx).filter.clone();
                        let next = if selected {
                            String::new()
                        } else {
                            value.to_owned()
                        };
                        match value {
                            "today" => {
                                let day = if selected {
                                    String::new()
                                } else {
                                    chrono::Local::now().date_naive().to_string()
                                };
                                filter.from = day.clone();
                                filter.to = day;
                                filter.utc_day = None;
                            }
                            "failed" => filter.status = next,
                            _ => filter.target = next,
                        }
                        page.apply(filter, w, cx);
                    })),
                ));
            }
        }
        if let Some(day) = filter.utc_day {
            actions = actions.child(format!("{day} UTC"));
        }
        if !filter.id.is_empty() {
            actions = actions.child(div().text_role(TextRole::Code).child(filter.id.clone()));
        }
        top = top.child(tagged(
            "logs-filters",
            IconButton::new(
                "logs-filters",
                IconName::Settings,
                t(k::advancedFilters::show),
            )
            .on_click(cx.listener(|page, _, w, cx| page.filters(w, cx))),
        ));
        top = top.child(
            IconButton::new("logs-reset", IconName::CircleX, t(k::resetFilters))
                .on_click(cx.listener(|page, _, w, cx| page.apply(Default::default(), w, cx))),
        );
        column().gap(spacing::XS).child(top).child(actions)
    }

    fn confirm(&self, w: &mut Window, cx: &mut Context<Self>) {
        let data = self.layer().read(cx);
        let Some(scope) = data.selection() else {
            return;
        };
        let text = match &scope {
            Selection::File(file) => t_with(k::clearFile, &[("file", file.name())]),
            Selection::Operations(_) => t_count(k::clearMatches, data.total, &[]),
        };
        let page = cx.entity();
        Dialog::new("logs-confirm", t(k::confirmClear))
            .text(text)
            .alert(true)
            .action(DialogAction::cancel())
            .action(
                DialogAction::new("logs-confirm-clear", t(k::confirmClear), move |w, cx| {
                    page.update(cx, |p, cx| p.write(scope.clone(), None, w, cx));
                })
                .destructive(),
            )
            .open(w, cx);
    }
    pub(super) fn save(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.writing.is_some() {
            return;
        }
        let Some(scope) = self.layer().read(cx).selection() else {
            return;
        };
        let name = match &scope {
            Selection::Operations(_) => format!(
                "skillport-operation-logs-{}.json",
                chrono::Utc::now().date_naive()
            ),
            Selection::File(file) => format!("export-{}", file.name()),
        };
        let prompt = cx.prompt_for_new_path(std::path::Path::new("."), Some(&name));
        self.writing = Some(cx.spawn_in(w, async move |this, cx| {
            let path = prompt.await;
            let _ = this.update_in(cx, |this, w, cx| {
                this.writing = None;
                match path {
                    Ok(Ok(Some(path))) => this.write(scope, Some(path), w, cx),
                    Ok(Ok(None)) => {}
                    _ => Toast::error(t(k::writeFailed)).push(w, cx),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn write(
        &mut self,
        scope: Selection,
        path: Option<std::path::PathBuf>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let core = self.core.clone();
        let runtime = matches!(scope, Selection::File(_));
        let task = crate::bridge::spawn_core(cx, async move {
            match path {
                Some(path) => scope.save(core, path).await.map(|_| None),
                None => scope.clear(core).await.map(Some),
            }
        });
        self.writing = Some(cx.spawn_in(w, async move |this, cx| {
            let result = task.await.unwrap_or(Err(LogError));
            let _ = this.update_in(cx, |this, w, cx| {
                this.writing = None;
                match result {
                    Ok(count) => {
                        let message = match count {
                            Some(n) => t_count(
                                if runtime {
                                    k::runtime::cleared
                                } else {
                                    k::cleared
                                },
                                n as usize,
                                &[],
                            ),
                            None => t(if runtime {
                                k::runtime::exported
                            } else {
                                k::exported
                            }),
                        };
                        Toast::success(message).push(w, cx);
                        this.refresh(cx);
                    }
                    Err(LogError) => Toast::error(t(k::writeFailed)).push(w, cx),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
