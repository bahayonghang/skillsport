use super::*;
use crate::models::central::{
    progress::{Family, Job, Status},
    tags::{EditTags, Profile},
    transfer::Visit,
};
use skillport_core::{db::SkillAiTagReview, ipc_error::IpcResult};

const ID: &str = "central-tags";
#[derive(PartialEq, Eq, Clone, Copy)]
pub(in crate::shell::central) enum Tab {
    Manual,
    Ai,
    Review,
}

impl CentralPage {
    pub(in crate::shell::central) fn categorize(
        &self,
        key: Option<SharedString>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.categorize_on(key, Tab::Manual, w, cx);
    }

    pub(in crate::shell::central) fn categorize_on(
        &self,
        key: Option<SharedString>,
        initial_tab: Tab,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(lib) = self.library.as_ref() else {
            return;
        };
        let model = self.central.read(cx);
        let visit = model.visit(&lib.target);
        let target = self.target.read(cx).state();
        let ai_active = model.tasks().job(Family::Ai).status.active();
        let mutating = model.mutating();
        let allow_ai_view = initial_tab == Tab::Ai && key.is_none() && ai_active;
        if self.projecting.is_some()
            || target.active().id != lib.target
            || target.switching().is_some()
            || !model.current(&visit)
            || (mutating && !allow_ai_view)
        {
            return;
        }
        let defer_profile = initial_tab == Tab::Ai && mutating;
        let card = key.is_some();
        let scope = key.map(|k| vec![k.to_string()]).unwrap_or_else(|| {
            self.list
                .read(cx)
                .selected_keys()
                .iter()
                .map(ToString::to_string)
                .collect()
        });
        let results = self
            .results
            .matches
            .iter()
            .map(|&i| lib.rows[i].skill.id.clone())
            .collect();
        let search = ui::input_state(t(c::cardTagSearchPlaceholder), w, cx);
        let locked = Rc::new(Cell::new(false));
        let close = cx.focus_handle().tab_stop(true);
        let drawer = cx.new(|cx: &mut Context<Tags>| {
            cx.observe_in(&self.central, w, |p, _, w, cx| p.check(w, cx))
                .detach();
            cx.observe_in(&self.target, w, |p, _, w, cx| p.check(w, cx))
                .detach();
            cx.subscribe(&search, |p, _, _: &InputEvent, cx| {
                p.scroll = ui::VirtualListScrollHandle::new();
                cx.notify()
            })
            .detach();
            Tags {
                central: self.central.clone(),
                target: self.target.clone(),
                visit,
                card,
                scope,
                results,
                search,
                locked: locked.clone(),
                close: close.clone(),
                tab: initial_tab,
                chosen: HashSet::new(),
                reviews: Vec::new(),
                profile: None,
                profile_deferred: defer_profile,
                error: None,
                scroll: ui::VirtualListScrollHandle::new(),
            }
        });
        Dialog::new(
            ID,
            t(if card {
                c::tagSelectLabel
            } else {
                c::categorizePanelTitle
            }),
        )
        .closable()
        .dismiss_on_backdrop()
        .body(drawer.clone())
        .lock_while(locked)
        .open(w, cx);
        close.focus(w, cx);
        if initial_tab == Tab::Ai && !mutating {
            drawer.update(cx, |tags, cx| tags.load_profile(w, cx));
        }
    }
}
struct Tags {
    central: Entity<CentralModel>,
    target: Entity<TargetModel>,
    visit: Visit,
    card: bool,
    scope: Vec<String>,
    results: Vec<String>,
    search: Entity<InputState>,
    locked: Rc<Cell<bool>>,
    close: FocusHandle,
    tab: Tab,
    chosen: HashSet<String>,
    reviews: Vec<SkillAiTagReview>,
    profile: Option<Profile>,
    profile_deferred: bool,
    error: Option<SharedString>,
    scroll: ui::VirtualListScrollHandle,
}

fn tagged(id: &'static str, el: impl IntoElement) -> Div {
    div().debug_selector(move || id.into()).child(el)
}
impl Tags {
    fn check(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.central.read(cx).current(&self.visit)
            || self.target.read(cx).state().active().id != self.visit.target
        {
            self.locked.set(false);
            ui::close_dialog(ID, w, cx);
        } else if self.profile_deferred && self.tab == Tab::Ai && self.ready(cx) {
            self.profile_deferred = false;
            self.load_profile(w, cx);
        } else {
            cx.notify();
        }
    }
    fn ready(&self, cx: &App) -> bool {
        let model = self.central.read(cx);
        let target = self.target.read(cx).state();
        !self.locked.get()
            && !model.mutating()
            && model.current(&self.visit)
            && target.switching().is_none()
            && target.active().id == self.visit.target
    }
    fn wait<T: 'static>(
        &mut self,
        task: Task<IpcResult<T>>,
        w: &mut Window,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.locked.set(true);
        self.error = None;
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |p, w, cx| {
                p.locked.set(false);
                if !p.central.read(cx).current(&p.visit) {
                    return;
                }
                p.close.focus(w, cx);
                match result {
                    Ok(value) => done(p, value, w, cx),
                    Err(e) => p.error = Some(i18n::format_backend_error(&e)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
    fn load_profile(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.ready(cx) {
            return;
        }
        self.profile = None;
        let work = self.central.update(cx, |m, cx| m.profile(&self.visit, cx));
        self.wait(work, w, cx, |p, profile, _, _| p.profile = Some(profile));
    }
    fn start_suggest(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.ready(cx) {
            return;
        }
        self.error = None;
        let central = self.central.clone();
        let visit = self.visit.clone();
        let task = self
            .central
            .update(cx, |m, cx| m.suggest(&self.visit, self.scope.clone(), cx));
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let result = task.await;
            if let Err(e) = result {
                let message = i18n::format_backend_error(&e);
                let current = cx
                    .update(|_, cx| central.read(cx).current(&visit))
                    .unwrap_or(false);
                if !current {
                    return;
                }
                if this
                    .update_in(cx, |p, w, cx| {
                        p.error = Some(message.clone());
                        Toast::error(message.clone()).push(w, cx);
                        cx.notify();
                    })
                    .is_err()
                {
                    let _ = cx.update(|w, cx| Toast::error(message).push(w, cx));
                }
                return;
            }
            let _ = this.update_in(cx, |p, _, cx| {
                if p.central.read(cx).current(&p.visit) {
                    cx.notify();
                }
            });
        })
        .detach();
    }
    fn tab(&mut self, tab: Tab, w: &mut Window, cx: &mut Context<Self>) {
        if !self.ready(cx) {
            return;
        }
        self.tab = tab;
        self.profile_deferred = false;
        self.scroll = ui::VirtualListScrollHandle::new();
        self.error = None;
        match tab {
            Tab::Manual => cx.notify(),
            Tab::Review => {
                self.reviews.clear();
                let work = self.central.update(cx, |m, cx| m.reviews(&self.visit, cx));
                self.wait(work, w, cx, |p, rows, _, _| p.reviews = rows);
            }
            Tab::Ai => self.load_profile(w, cx),
        }
    }
    fn edit(&mut self, edit: EditTags, w: &mut Window, cx: &mut Context<Self>) {
        if !self.ready(cx) {
            return;
        }
        let work = self
            .central
            .update(cx, |m, cx| m.edit_tags(&self.visit, edit, cx));
        self.wait(work, w, cx, |p, (), w, cx| {
            if p.tab == Tab::Review {
                p.tab(Tab::Review, w, cx);
            } else {
                if !p.card {
                    Toast::success(count(c::tagsAssigned, p.scope.len())).push(w, cx);
                }
                p.chosen.clear();
                p.search.update(cx, |i, cx| i.set_value("", w, cx));
            }
        });
    }
    fn scope(&self, cx: &Context<Self>) -> Div {
        let busy = self.locked.get() || self.central.read(cx).mutating();
        let mut row = line()
            .flex_wrap()
            .child(count(c::selectedSkillSummary, self.scope.len()));
        for (id, label, untagged) in [
            ("filter", c::selectCurrentFilter, false),
            ("uncategorized", c::selectUncategorized, true),
        ] {
            row = row.child(Button::new(id, t(label)).ghost().disabled(busy).on_click(
                cx.listener(move |p, _, _, cx| {
                    if let Some(lib) = p.central.read(cx).library() {
                        let eligible = lib
                            .rows
                            .iter()
                            .filter(|r| !untagged || r.untagged())
                            .map(|r| &r.skill.id)
                            .collect::<HashSet<_>>();
                        p.scope = p
                            .results
                            .iter()
                            .filter(|s| eligible.contains(s))
                            .cloned()
                            .collect();
                        cx.notify();
                    }
                }),
            ));
        }
        row
    }
    fn manual(&self, lib: &Library, cx: &Context<Self>) -> Div {
        let busy = self.locked.get() || self.central.read(cx).mutating();
        let mut body = stack();
        let assigned = if self.card {
            let Some(row) = lib
                .rows
                .iter()
                .find(|r| self.scope.first() == Some(&r.skill.id))
            else {
                return body.child(t(keys::shell::operationFailed));
            };
            body = body.child(row.skill.name.clone());
            let mut current = line().flex_wrap();
            for (i, tag) in row
                .skill
                .tags
                .iter()
                .filter(|t| t.id != "uncategorized")
                .enumerate()
            {
                let edit = EditTags::Remove(row.skill.id.clone(), tag.id.clone());
                current = current.child(
                    div()
                        .debug_selector(move || format!("tag-remove-{i}"))
                        .child(
                            Button::new(("remove", i), tag.name.clone())
                                .accessible_name(t_with(c::cardTagRemove, &[("name", &tag.name)]))
                                .trailing_icon(IconName::Close)
                                .disabled(busy)
                                .on_click(
                                    cx.listener(move |p, _, w, cx| p.edit(edit.clone(), w, cx)),
                                ),
                        ),
                );
            }
            body = body.child(current);
            row.skill.tags.iter().map(|t| &t.id).collect::<HashSet<_>>()
        } else {
            body = body.child(self.scope(cx)).child(tagged(
                "tags-apply",
                Button::new("apply", t(c::applyManualTags))
                    .primary()
                    .disabled(busy || self.scope.is_empty() || self.chosen.is_empty())
                    .on_click(cx.listener(|p, _, w, cx| {
                        p.edit(
                            EditTags::Add(p.scope.clone(), p.chosen.iter().cloned().collect()),
                            w,
                            cx,
                        )
                    })),
            ));
            HashSet::new()
        };
        let name = self.search.read(cx).value().trim().to_owned();
        let needle = name.to_lowercase();
        body = body.child(tagged(
            "tag-search",
            ui::search_input("tag-query", &self.search),
        ));
        if !name.is_empty() && !lib.tags.iter().any(|t| t.name.to_lowercase() == needle) {
            body = body.child(tagged(
                "tag-create",
                Button::new("new-tag", t_with(c::cardTagCreate, &[("name", &name)]))
                    .disabled(busy || self.scope.is_empty())
                    .on_click(cx.listener(move |p, _, w, cx| {
                        p.edit(EditTags::Create(name.clone(), p.scope.clone()), w, cx)
                    })),
            ));
        }
        let choices: Vec<_> = lib
            .tags
            .iter()
            .filter(|tag| {
                tag.id != "uncategorized"
                    && !assigned.contains(&tag.id)
                    && tag.name.to_lowercase().contains(&needle)
            })
            .map(|tag| (tag.id.clone(), tag.name.clone()))
            .collect();
        let n = choices.len();
        if n == 0 {
            return body;
        }
        let h = size::NAV_ROW + spacing::SM;
        let list = ui::virtual_list(
            cx.entity(),
            "tag-options-list",
            ui::FixedRows::new(h).sizes(n),
            move |p, range, _, cx| {
                range
                    .map(|i| {
                        let (id, name) = &choices[i];
                        let mut button = Button::new(("tag", i), name.clone()).disabled(busy);
                        if p.chosen.contains(id) {
                            button = button.icon(IconName::Check);
                        }
                        let id = id.clone();
                        div()
                            .h(h)
                            .debug_selector(move || format!("tag-option-{i}"))
                            .child(button.on_click(cx.listener(move |p, _, w, cx| {
                                if p.card {
                                    p.edit(EditTags::Add(p.scope.clone(), vec![id.clone()]), w, cx);
                                } else {
                                    if !p.chosen.remove(&id) {
                                        p.chosen.insert(id.clone());
                                    }
                                    cx.notify();
                                }
                            })))
                    })
                    .collect()
            },
        )
        .track_scroll(&self.scroll)
        .size_full();
        body.child(div().h(h * n.min(6) as f32).child(list))
    }
    fn review(&self, cx: &Context<Self>) -> Div {
        if self.reviews.is_empty() {
            if self.locked.get() {
                return stack().child(t(keys::common::loading));
            }
            return stack()
                .debug_selector(|| "review-empty".into())
                .child(t(c::reviewEmpty));
        }
        let h = size::NAV_ROW * 5.;
        let n = self.reviews.len();
        let list = ui::virtual_list(
            cx.entity(),
            "review-list",
            ui::FixedRows::new(h).sizes(n),
            move |p, range, _, cx| range.map(|i| p.review_row(i, cx)).collect(),
        )
        .track_scroll(&self.scroll)
        .size_full();
        stack()
            .child(note(t(c::reviewApplyHint), cx))
            .child(div().h(h * n.min(3) as f32).child(list))
    }
    fn review_row(&self, i: usize, cx: &Context<Self>) -> Div {
        let r = &self.reviews[i];
        let mut row = stack().h(size::NAV_ROW * 5.).gap(spacing::SM).child(
            div().truncate().text_role(TextRole::Title).child(format!(
                "{}  ·  {}  {:.0}%",
                r.skill_name,
                r.tag.name,
                100. * r.confidence
            )),
        );
        if r.is_proposal {
            row = row.child(note(t(c::reviewProposalBadge), cx));
        }
        let mut actions = line().flex_wrap();
        for (j, (key, edit)) in [
            (
                c::reviewAccept,
                EditTags::Accept(r.skill_id.clone(), r.tag.id.clone()),
            ),
            (c::reviewSkip, EditTags::Skip(r.skill_id.clone())),
            (
                c::reviewChange,
                EditTags::Replace(r.skill_id.clone(), self.chosen.iter().cloned().collect()),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            actions = actions.child(
                div()
                    .debug_selector(move || format!("review-{i}-{j}"))
                    .child(
                        Button::new(("decision", i * 3 + j), t(key))
                            .disabled(
                                self.locked.get()
                                    || self.central.read(cx).mutating()
                                    || j == 2 && self.chosen.is_empty(),
                            )
                            .on_click(cx.listener(move |p, _, w, cx| p.edit(edit.clone(), w, cx))),
                    ),
            );
        }
        row.child(note(r.reason.clone(), cx).truncate())
            .child(actions)
    }
    fn ai_job_details(&self, m: &CentralModel, j: &Job, cx: &Context<Self>) -> Div {
        let mut details = stack().child(
            div().debug_selector(|| "ai-summary".into()).child(
                line()
                    .flex_wrap()
                    .child(count(c::aiTagSucceeded, j.succeeded))
                    .child(count(c::aiTagFailed, j.failed))
                    .child(count(c::aiTagLowConfidence, j.reviews)),
            ),
        );
        if m.tagging.rate_limited {
            details = details.child(t(c::aiTagRateLimitDetected));
        }
        if j.status == Status::Cancelled {
            details = details.child(t(c::aiTagCancelledSummary));
        }
        let n = m.tagging.items.len();
        if n > 0 {
            let rows = ui::virtual_list(
                cx.entity(),
                "ai-items",
                ui::FixedRows::new(size::NAV_ROW).sizes(n),
                |p, range, _, cx| {
                    use c::aiTagItemStatus as k;
                    let central = p.central.read(cx);
                    central
                        .tagging
                        .items
                        .iter()
                        .skip(range.start)
                        .take(range.len())
                        .map(|(id, status)| {
                            let label = match status {
                                Status::Idle => k::queued,
                                Status::Running | Status::Cancelling => k::running,
                                Status::Completed => k::succeeded,
                                Status::Cancelled => k::cancelled,
                                Status::Failed | Status::Partial => k::failed,
                            };
                            line().h(size::NAV_ROW).child(note(t(label), cx)).child(
                                div().flex_1().truncate().child(
                                    central
                                        .library()
                                        .and_then(|l| l.rows.iter().find(|r| r.skill.id == *id))
                                        .map(|r| r.skill.name.clone())
                                        .unwrap_or_else(|| id.clone()),
                                ),
                            )
                        })
                        .collect()
                },
            )
            .track_scroll(&self.scroll)
            .size_full();
            details = details.child(
                div()
                    .debug_selector(|| "ai-items".into())
                    .h(size::NAV_ROW * n.min(6) as f32)
                    .child(rows),
            );
        }
        details
    }
    fn ai(&self, cx: &Context<Self>) -> Div {
        let m = self.central.read(cx);
        let j = m.tasks().job(Family::Ai);
        let mut body = stack().child(self.scope(cx));
        // Render active AI job progress, cancel control, status summary, and item list
        // BEFORE checking `self.profile` so live monitoring/cancellation never depends on
        // profile readiness (whether unloaded, deferred while `mutating()`, or failed).
        if j.status.active() {
            body = body
                .child(tagged(
                    "ai-progress",
                    ui::ProgressBar::new("ai", j.ratio(), t(c::aiTagProgressTitle)),
                ))
                .child(tagged(
                    "cancel-ai",
                    Button::new("cancel-ai", t(keys::common::cancel))
                        .disabled(j.status != Status::Running || j.total == 0)
                        .on_click(cx.listener(|p, _, _, cx| {
                            p.central.update(cx, |m, cx| m.cancel_job(Family::Ai, cx))
                        })),
                ));
        }
        if j.status != Status::Idle {
            body = body.child(self.ai_job_details(m, j, cx));
        }
        let Some(profile) = self.profile.as_ref() else {
            if !j.status.active() && self.locked.get() {
                body = body.child(note(t(keys::common::loading), cx));
            }
            return body;
        };
        if !profile.configured {
            body = body.child(note(t(c::aiTaggingConfigureReason), cx));
        }
        if profile.concurrency > 1 || profile.interval < 4000 || !profile.stop {
            body = body
                .child(t(c::aiTagRateRiskTitle))
                .child(note(t(c::aiTagRateHint), cx));
            if profile.concurrency > 1 {
                body = body.child(note(
                    count(c::aiTagRateRiskConcurrency, profile.concurrency),
                    cx,
                ));
            }
            if profile.interval < 4000 {
                body = body.child(note(
                    t_with(
                        c::aiTagRateRiskInterval,
                        &[("interval", &profile.interval.to_string())],
                    ),
                    cx,
                ));
            }
            if !profile.stop {
                body = body.child(note(t(c::aiTagRateRiskStopOff), cx));
            }
        } else {
            body = body.child(note(t(c::aiTagRateProfileTitle), cx));
        }
        if !j.status.active() {
            body = body
                .child(note(count(c::aiPreview, self.scope.len()), cx))
                .child(tagged(
                    "suggest-tags",
                    Button::new("suggest", count(c::aiSuggestSelected, self.scope.len()))
                        .primary()
                        .disabled(
                            self.locked.get()
                                || m.mutating()
                                || self.scope.is_empty()
                                || !profile.configured,
                        )
                        .on_click(cx.listener(|p, _, w, cx| p.start_suggest(w, cx))),
                ));
        }
        body
    }
}
impl Render for Tags {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = stack();
        let tab_busy = self.locked.get() || self.central.read(cx).mutating();
        if !self.card {
            let mut tabs = line().flex_wrap();
            for (id, label, tab) in [
                ("tags-manual", c::categorizeTab::manual, Tab::Manual),
                ("tags-ai", c::categorizeTab::ai, Tab::Ai),
                ("tags-review", c::categorizeTab::review, Tab::Review),
            ] {
                let mut button = Button::new(id, t(label)).disabled(tab_busy);
                if self.tab == tab {
                    button = button.icon(IconName::Check);
                }
                tabs = tabs.child(tagged(
                    id,
                    button.on_click(cx.listener(move |p, _, w, cx| p.tab(tab, w, cx))),
                ));
            }
            body = body.child(tabs);
        }
        if let Some(lib) = self.central.read(cx).library() {
            let tab = match self.tab {
                Tab::Manual => self.manual(lib, cx),
                Tab::Ai => self.ai(cx),
                Tab::Review => self.review(cx),
            };
            body = body.child(
                div()
                    .id("tag-options")
                    .max_h(w.viewport_size().height - size::PAGE_HEADER * 3.)
                    .overflow_y_scroll()
                    .child(tab),
            );
        }
        body.children(
            self.error
                .clone()
                .map(|e| div().text_color(theme::tokens(cx).danger).child(e)),
        )
        .child(
            Button::new("close-tags", t(keys::common::close))
                .track_focus(&self.close)
                .disabled(self.locked.get())
                .on_click(|_, w, cx| ui::close_dialog(ID, w, cx)),
        )
    }
}
