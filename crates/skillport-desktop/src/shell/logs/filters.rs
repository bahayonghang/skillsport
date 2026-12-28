//! Form state lives only for the dialog lifetime. In particular an unfinished
//! UUID never broadens a clear operation to all rows.
use super::*;
use crate::models::logs::Scope;
use ui::{Select, TextInput};

struct Filters {
    page: gpui::WeakEntity<Page>,
    runtime: bool,
    filter: Filter,
    inputs: [Entity<InputState>; 6],
    invalid: bool,
}

impl Page {
    pub(super) fn filters(&self, w: &mut Window, cx: &mut Context<Self>) {
        let filter = self.layer().read(cx).filter.clone();
        let inputs = [
            &filter.id,
            &filter.source,
            &filter.category,
            &filter.action,
            &filter.from,
            &filter.to,
        ]
        .map(|value| {
            let field = ui::input_state("", w, cx);
            field.update(cx, |field, cx| field.set_value(value.clone(), w, cx));
            field
        });
        let page = cx.weak_entity();
        let form = cx.new(|_| Filters {
            page,
            runtime: self.runtime,
            filter,
            inputs,
            invalid: false,
        });
        Dialog::new("logs-filters", t(k::advancedFilters::show))
            .closable()
            .dismiss_on_backdrop()
            .body(form)
            .action(DialogAction::cancel())
            .open(w, cx);
    }
}
impl Filters {
    fn input(&self, i: usize, key: Key) -> Div {
        column()
            .gap(spacing::XS)
            .child(t(key))
            .child(TextInput::new(("logs-filter", i), &self.inputs[i]).label(t(key)))
    }
    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let [id, source, category, action, from, to] = self
            .inputs
            .each_ref()
            .map(|input| input.read(cx).value().trim().to_owned());
        let mut next = self.filter.clone();
        if from != next.from || to != next.to {
            next.utc_day = None;
        }
        next.id = id;
        next.source = source;
        next.category = category;
        next.action = action;
        next.from = from;
        next.to = to;
        if Scope::operations(&next).is_none() {
            self.invalid = true;
            cx.notify();
            return;
        }
        ui::close_dialog("logs-filters", w, cx);
        let _ = self.page.update(cx, |page, cx| page.apply(next, w, cx));
    }
    fn select(
        &self,
        tag: &'static str,
        label: Key,
        options: Vec<(&'static str, SharedString)>,
        field: fn(&mut Filter) -> &mut String,
        cx: &Context<Self>,
    ) -> Div {
        let value = field(&mut self.filter.clone()).clone();
        let editor = cx.entity();
        let menu = Select::new(tag, t(label))
            .options(options.iter().map(|(_, s)| s.clone()))
            .selected(options.iter().position(|(v, _)| *v == value))
            .on_change(move |i, _, cx| {
                editor.update(cx, |editor, cx| {
                    *field(&mut editor.filter) = options[i].0.into();
                    cx.notify();
                })
            });
        column()
            .debug_selector(move || tag.into())
            .gap(spacing::XS)
            .child(t(label))
            .child(menu)
    }
}
impl Render for Filters {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let levels = vec![
            ("", t(k::filters::allLevels)),
            ("info", "INFO".into()),
            ("warn", "WARN".into()),
            ("error", "ERROR".into()),
            ("debug", "DEBUG".into()),
            ("trace", "TRACE".into()),
        ];
        let mut body = column()
            .gap(spacing::MD)
            .child(tagged(
                "logs-id-draft",
                TextInput::new("logs-id", &self.inputs[0]).label(t(k::filters::operationId)),
            ))
            .child(self.select(
                "logs-level",
                k::filters::level,
                levels,
                |f| &mut f.level,
                cx,
            ));
        if self.runtime {
            let sources = vec![
                ("", t(k::runtime::allEventSources)),
                ("backend", t(k::runtime::sources::backend)),
                ("frontend", t(k::runtime::sources::frontend)),
            ];
            body = body
                .child(self.input(1, k::runtime::sourceLabel))
                .child(self.select(
                    "event-source",
                    k::runtime::eventSourceLabel,
                    sources,
                    |f| &mut f.event,
                    cx,
                ));
        } else {
            let statuses = vec![
                ("", t(k::filters::allStatuses)),
                ("started", t(k::status::started)),
                ("succeeded", t(k::status::succeeded)),
                ("failed", t(k::status::failed)),
                ("partial", t(k::status::partial)),
                ("cancelled", t(k::status::cancelled)),
                ("interrupted", t(k::status::interrupted)),
            ];
            let targets = vec![
                ("", t(k::filters::allTargets)),
                ("local", t(k::targets::local)),
                ("ssh", t(k::targets::ssh)),
                ("wsl", t(k::targets::wsl)),
            ];
            body = body
                .child(
                    row()
                        .child(
                            self.select(
                                "logs-status",
                                k::filters::status,
                                statuses,
                                |f| &mut f.status,
                                cx,
                            )
                            .flex_1(),
                        )
                        .child(
                            self.select(
                                "logs-target",
                                k::filters::target,
                                targets,
                                |f| &mut f.target,
                                cx,
                            )
                            .flex_1(),
                        ),
                )
                .child(self.input(2, k::fields::category))
                .child(self.input(3, k::filters::action))
                .child(
                    row()
                        .child(self.input(4, k::filters::from).flex_1())
                        .child(self.input(5, k::filters::to).flex_1()),
                )
                .child(div().text_role(TextRole::Meta).child(t(k::localDates)));
        }
        if self.invalid {
            body = body.child(tagged(
                "logs-invalid-filter",
                div()
                    .text_color(theme::tokens(cx).danger)
                    .child(t(k::invalidFilter)),
            ));
        }
        column()
            .gap(spacing::MD)
            .child(t(k::filters::operationId))
            .child(body)
            .child(tagged(
                "logs-filter-submit",
                Button::new("logs-submit", t(common::search))
                    .full_width()
                    .primary()
                    .on_click(cx.listener(|form, _, w, cx| form.submit(w, cx))),
            ))
    }
}
