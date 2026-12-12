//! One Update Center for scoped checks, inventory and repository review.
use super::*;
use crate::i18n::keys::central::{updateCenter as u, updateCheckMode as mode};
use crate::models::central::updates::{Command, Report, Updated};
use crate::models::settings_data::{Load, SkillSourcesModel, UpdateCheckMode};
use crate::views::central::updates::{Draft, Opener, Review, Tab};
use gpui::{Div, WeakEntity};
use skillport_core::services::central_updates::inventory::{
    SkillRefreshMode, SkillRefreshScope, UnsupportedSkillReasonCode,
};
use std::{cell::Cell, rc::Rc};

mod approval;
mod cleanup;
mod edit;
mod inventory;
mod reset;

const SHEET: &str = "central-updates";
pub struct SettingsLink(pub &'static str);
impl EventEmitter<SettingsLink> for CentralPage {}

enum Open {
    Check,
    Load,
    Confirm(Vec<String>),
    Scan(Arc<Review>),
}
impl CentralPage {
    pub(super) fn open_scan(
        &self,
        event: &crate::models::central::updates::Scanned,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.target != self.current_target || event.agent.is_empty() {
            return;
        }
        let Some(lib) = self.library.as_ref().filter(|l| l.target == event.target) else {
            ui::Toast::error(t(keys::shell::operationFailed)).push(w, cx);
            return;
        };
        let opener = Opener {
            agents: vec![event.agent.clone()],
            ..Default::default()
        };
        self.open_center(lib.clone(), opener, Open::Scan(event.review.clone()), w, cx)
    }
    pub(super) fn update_selected_count(&self, cx: &App) -> Option<usize> {
        let selection = self.list.read(cx).selection();
        Some(
            self.library
                .as_ref()?
                .rows
                .iter()
                .filter(|r| r.has_update() && selection.is_selected(&r.skill.id))
                .count(),
        )
    }
    pub(super) fn confirm_updates(&self, ids: Vec<String>, w: &mut Window, cx: &mut Context<Self>) {
        let Some(library) = self.library.clone() else {
            return;
        };
        if ids.is_empty() {
            return;
        }
        let opener = Opener {
            skills: ids.clone(),
            ..Default::default()
        };
        self.open_center(library, opener, Open::Confirm(ids), w, cx);
    }
    pub(super) fn update_items(&self, cx: &Context<Self>) -> Vec<MenuItem> {
        let busy = self.central.read(cx).mutating() || self.projecting.is_some();
        let page = cx.weak_entity();
        let check = MenuItem::new("check-updates", t(c::checkUpdates), move |w, cx| {
            page.update(cx, |p, cx| p.updates(true, w, cx)).ok();
        })
        .disabled(busy || self.results.matches.is_empty());
        let page = cx.weak_entity();
        let center = MenuItem::new("update-center", t(u::openButton), move |w, cx| {
            page.update(cx, |p, cx| p.updates(false, w, cx)).ok();
        })
        .disabled(busy);
        vec![check, center]
    }
    fn updates(&self, check: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(lib) = self.library.clone() else {
            return;
        };
        if self.projecting.is_some() || self.target.read(cx).state().switching().is_some() {
            return;
        }
        let selected = self.list.read(cx).selected_keys();
        let filtered = !self.view.q.is_empty()
            || !self.view.tags.is_empty()
            || self.view.installed != Installed::All;
        let mut opener = Opener::default();
        for repo in &lib.repositories {
            let r = &repo.repository;
            if r.source_type == "github" && !r.is_unknown {
                opener.syncable.push(r.id.clone());
                if selected.is_empty() && !filtered && self.view.repo.as_ref() == Some(&r.id) {
                    opener.repositories.push(r.id.clone());
                }
            }
        }
        opener.skills = if selected.is_empty() {
            self.results
                .matches
                .iter()
                .map(|&i| lib.rows[i].skill.id.clone())
                .collect()
        } else {
            selected.iter().map(ToString::to_string).collect()
        };
        self.open_center(
            lib,
            opener,
            if check { Open::Check } else { Open::Load },
            w,
            cx,
        )
    }
    fn open_center(
        &self,
        library: Arc<Library>,
        opener: Opener,
        command: Open,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let check = matches!(command, Open::Check);
        let confirm = matches!(command, Open::Confirm(_));
        let Some(source) = self.central.read(cx).platform_settings(&library.target) else {
            return;
        };
        let preference = SkillSourcesModel::create(source, cx);
        let locked = Rc::new(Cell::new(false));
        let page = cx.weak_entity();
        let local = self.target.read(cx).state().active().kind == TargetKind::Local;
        let view = cx.new(|cx: &mut Context<Center>| {
            cx.observe_in(&self.target, w, |this, target, w, cx| {
                if target.read(cx).state().active().id != this.library.target {
                    this.locked.set(false);
                    ui::close_dialog(SHEET, w, cx);
                }
            })
            .detach();
            cx.observe(&self.central, |_, _, cx| cx.notify()).detach();
            cx.subscribe_in(&self.central, w, |this, _, event: &Updated, w, cx| {
                this.finish(event, w, cx)
            })
            .detach();
            cx.observe(&preference, |this, p, cx| {
                if this.check && p.read(cx).load().is_ready() {
                    let mode = if p.read(cx).mode() == UpdateCheckMode::Sync {
                        SkillRefreshMode::Sync
                    } else {
                        SkillRefreshMode::Regular
                    };
                    this.scope = this.opener.check(mode);
                }
                cx.notify()
            })
            .detach();
            let scope = match command {
                Open::Scan(_) => opener.request(opener.preferred(), SkillRefreshMode::Sync),
                Open::Load => opener.request(opener.preferred(), SkillRefreshMode::Regular),
                _ => opener.check(SkillRefreshMode::Regular),
            };
            let rename = ui::input_state(t(u::renameLabel), w, cx);
            cx.subscribe(&rename, |m, field, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    m.name_changed(field.read(cx).value().to_string(), cx)
                }
            })
            .detach();
            Center {
                reset: None,
                rename,
                queued: None,
                pane: Pane::List,
                focus: cx.focus_handle(),
                central: self.central.clone(),
                page,
                library,
                opener,
                scope,
                local,
                preference: preference.clone(),
                locked: locked.clone(),
                check,
                confirm,
                report: None,
                review: None,
                draft: None,
                tab: Tab::Updates,
                error: None,
                rows: ui::FixedRows::new(size::PAGE_HEADER),
            }
        });
        Dialog::sheet(
            SHEET,
            t(if confirm {
                c::updateConfirmTitle
            } else {
                u::title
            }),
        )
        .width(size::WINDOW_MIN_W.min(w.viewport_size().width))
        .body(view.clone())
        .lock_while(locked)
        .open(w, cx);
        match command {
            Open::Check => preference.update(cx, |m, cx| m.ensure_loaded(cx)),
            Open::Confirm(ids) => view.update(cx, |m, cx| m.run(Command::Confirm(ids), cx)),
            Open::Load => view.update(cx, |m, cx| m.run(Command::Load, cx)),
            Open::Scan(data) => view.update(cx, |m, cx| {
                m.present(data);
                cx.notify()
            }),
        }
    }
}

struct Center {
    reset: Option<reset::Preview>,
    queued: Option<Arc<Review>>,
    rename: Entity<InputState>,
    pane: Pane,
    confirm: bool,
    report: Option<Report>,
    focus: gpui::FocusHandle,
    central: Entity<CentralModel>,
    page: WeakEntity<CentralPage>,
    library: Arc<Library>,
    opener: Opener,
    scope: SkillRefreshScope,
    local: bool,
    preference: Entity<SkillSourcesModel>,
    locked: Rc<Cell<bool>>,
    check: bool,
    review: Option<Arc<Review>>,
    draft: Option<Draft>,
    tab: Tab,
    error: Option<SharedString>,
    rows: ui::FixedRows,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Pane {
    #[default]
    List,
    Apply,
    Force,
    Mirror,
    Cleanup,
    Clear,
    Edit(usize),
}

fn tagged(id: &'static str, element: impl IntoElement) -> Div {
    div().debug_selector(move || id.into()).child(element)
}
fn stack() -> Div {
    div()
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .gap(spacing::MD)
}
fn line() -> Div {
    div().flex().items_center().gap(spacing::SM).min_w_0()
}
fn note(label: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Meta)
        .text_color(theme::tokens(cx).muted)
        .child(label.into())
}
fn count(key: i18n::Key, n: usize) -> SharedString {
    t_with(key, &[("count", &n.to_string())])
}

impl Center {
    fn present(&mut self, r: Arc<Review>) {
        self.tab = r.preferred();
        self.draft = Some(Draft::new(&r, self.scope.agent_ids.as_deref(), self.local));
        self.review = Some(r);
    }
    fn proceed(&mut self, cx: &mut Context<Self>) {
        if let Some(review) = self.queued.take() {
            self.confirm = false;
            self.present(review);
            cx.notify();
        }
    }
    fn run(&mut self, command: Command, cx: &mut Context<Self>) {
        if self.locked.get() {
            return;
        }
        self.error = None;
        self.report = None;
        self.pane = Pane::List;
        let started = self.central.update(cx, |model, cx| {
            model.run_update(&self.library.target, self.scope.clone(), command, cx)
        });
        self.locked.set(started);
        if !started {
            self.error = Some(t(keys::shell::operationFailed))
        }
        cx.notify();
    }
    fn finish(&mut self, event: &Updated, w: &mut Window, cx: &mut Context<Self>) {
        if !self.locked.replace(false) {
            return;
        }
        self.focus.focus(w, cx);
        if let Ok(outcome) = &event.0 {
            if let Some(preview) = &outcome.reset {
                self.reset = Some(reset::Preview::new(preview.clone()));
                cx.notify();
                return;
            }
            if !outcome.before_sync.is_empty() {
                if let Ok(review) = &outcome.review {
                    self.queued = Some(review.clone());
                    self.confirm = true;
                    self.check = false;
                    self.run(Command::Confirm(outcome.before_sync.clone()), cx);
                    return;
                }
            }
            if let Some(report) = &outcome.report {
                self.reset = None;
                self.report = Some(report.clone());
                self.review = None;
                self.draft = None;
                self.page
                    .update(cx, |p, cx| {
                        p.platforms.update(cx, |model, cx| model.reload(cx))
                    })
                    .ok();
                if self.queued.is_some() {
                    self.proceed(cx);
                    return;
                }
            }
        }
        match event.0.as_ref().and_then(|outcome| outcome.review.as_ref()) {
            Ok(review) => {
                self.check = false;
                self.present(review.clone());
            }
            Err(e) => {
                let message = i18n::format_backend_error(e);
                ui::Toast::error(message.clone()).push(w, cx);
                self.error = Some(message)
            }
        }
        cx.notify()
    }
    fn settings(&self, id: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        ui::close_dialog(SHEET, w, cx);
        self.page.update(cx, |_, cx| cx.emit(SettingsLink(id))).ok();
    }
    fn scope_label(&self) -> SharedString {
        if self.scope.mode == Some(SkillRefreshMode::Sync) {
            count(
                c::checkUpdatesAllRepositories,
                self.scope
                    .repository_ids
                    .as_ref()
                    .unwrap_or(&self.opener.syncable)
                    .len(),
            )
        } else {
            count(c::checkUpdatesCurrentResults, self.opener.skills.len())
        }
    }
    fn check_form(&self, cx: &Context<Self>) -> Div {
        let sync = self.scope.mode == Some(SkillRefreshMode::Sync);
        let available = !self.opener.syncable.is_empty();
        let ready = self.preference.read(cx).load().is_ready();
        let mut body = stack()
            .child(div().text_role(TextRole::Title).child(t(mode::title)))
            .child(self.scope_label());
        for (id, label, desc, value) in [
            (
                "update-mode-regular",
                mode::regular::title,
                mode::regular::description,
                SkillRefreshMode::Regular,
            ),
            (
                "update-mode-sync",
                mode::sync::title,
                if available {
                    mode::sync::description
                } else {
                    mode::sync::disabledNoRepository
                },
                SkillRefreshMode::Sync,
            ),
        ] {
            let mut choice = Button::new(id, t(label))
                .disabled(!ready || value == SkillRefreshMode::Sync && !available)
                .on_click(cx.listener(move |m, _, _, cx| {
                    m.scope = m.opener.check(value);
                    cx.notify()
                }));
            if self.scope.mode == Some(value) {
                choice = choice.icon(IconName::Check)
            }
            body = body.child(
                stack()
                    .child(div().debug_selector(move || id.into()).child(choice))
                    .child(note(t(desc), cx)),
            );
        }
        if sync {
            body = body.child(note(t(mode::sync::scope), cx))
        }
        if sync && ready {
            let ids = self
                .scope
                .repository_ids
                .clone()
                .unwrap_or_else(|| self.opener.syncable.clone());
            body = body.child(
                Button::new("preview-repository", t(c::repositorySyncTitle)).on_click(
                    cx.listener(move |m, _, _, cx| m.run(Command::Repository(ids.clone()), cx)),
                ),
            );
            body = body.child(note(t(c::repositorySyncLargeDialogDesc), cx));
        }
        if let Load::Failed(e) = self.preference.read(cx).load() {
            body = body.child(i18n::format_backend_error(e)).child(
                Button::new("retry-mode", t(keys::common::retry)).on_click(
                    cx.listener(|m, _, _, cx| m.preference.update(cx, |s, cx| s.reload(cx))),
                ),
            );
        }
        body.child(note(t(mode::note), cx)).child(
            line()
                .justify_between()
                .child(
                    Button::new(
                        "update-default",
                        t(keys::settings::centralUpdateCheckModeTitle),
                    )
                    .ghost()
                    .on_click(
                        cx.listener(|m, _, w, cx| m.settings("central-update-check-mode", w, cx)),
                    ),
                )
                .child(
                    div().debug_selector(|| "update-check".into()).child(
                        Button::new("update-check", t(mode::confirm))
                            .primary()
                            .disabled(!ready)
                            .on_click(cx.listener(|m, _, _, cx| m.run(Command::Refresh, cx))),
                    ),
                ),
        )
    }
    fn progress(&self, cx: &Context<Self>) -> Div {
        use mode::progress as p;
        let mut body = stack().child(self.scope_label());
        use crate::models::central::progress::{Family, Status};
        let task = self.central.read(cx).tasks().job(Family::Update);
        if task.status.active() {
            return body
                .child(t(u::applyingChanges))
                .child(ui::ProgressBar::new(
                    "applying",
                    task.ratio(),
                    t(u::applyingChanges),
                ))
                .child(t_with(
                    c::aiTagCompleted,
                    &[
                        ("completed", &task.completed.to_string()),
                        ("total", &task.total.to_string()),
                    ],
                ))
                .child(
                    Button::new("update-stop", t(u::cancelExecution))
                        .disabled(task.status != Status::Running)
                        .on_click(cx.listener(|m, _, _, cx| {
                            m.central
                                .update(cx, |model, cx| model.cancel_job(Family::Update, cx))
                        })),
                );
        }
        if let Some(current) = self.central.read(cx).tasks().inventory() {
            if current.total > 0 {
                let args = [
                    ("completed", current.completed.to_string()),
                    ("total", current.total.to_string()),
                ];
                let args = args.each_ref().map(|(k, v)| (*k, v.as_str()));
                body = body
                    .child(t_with(p::checking, &args))
                    .child(ui::ProgressBar::new(
                        "inventory-progress",
                        current.completed as f32 / current.total as f32,
                        t_with(p::aria, &args),
                    ));
            } else {
                body = body.child(t(p::preparing))
            }
            if current.finalizing {
                body = body.child(t(p::finalizing))
            } else if !current.active.is_empty() {
                body = body
                    .child(note(t(p::activeRepositories), cx))
                    .children(current.active.values().cloned())
            }
        } else {
            body = body.child(t(u::refreshing))
        }
        body
    }
}
impl Render for Center {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = if self.locked.get() {
            self.progress(cx)
        } else if self.reset.is_some() {
            self.reset_form(cx)
        } else if self.check {
            self.check_form(cx)
        } else {
            self.inventory(cx)
        };
        let mut root = stack().id("center").track_focus(&self.focus);
        if let Some(r) = &self.report {
            let message = t_with(
                if r.cancelled {
                    u::applyCancelled
                } else if !r.failures.is_empty() {
                    u::applyPartialFailure
                } else {
                    u::applySuccess
                },
                &[
                    ("succeeded", &r.succeeded.to_string()),
                    ("count", &r.succeeded.to_string()),
                    ("failed", &r.failures.len().to_string()),
                ],
            );
            root = root.child(
                line()
                    .debug_selector(|| "update-result".into())
                    .child(message)
                    .child(note(count(u::progress::skipped, r.skipped), cx)),
            );
            for (label, code) in r.failures.iter().take(8) {
                let message = code
                    .as_deref()
                    .map(|code| {
                        i18n::format_backend_error(&skillport_core::ipc_error::IpcError::from(
                            format!("{code}:"),
                        ))
                    })
                    .unwrap_or_else(|| t(keys::shell::operationFailed));
                root = root.child(div().text_color(theme::tokens(cx).danger).child(t_with(
                    u::failureToast,
                    &[("identifier", label), ("error", &message)],
                )));
            }
        }
        root.children(
            self.error
                .clone()
                .map(|s| div().text_color(theme::tokens(cx).danger).child(s)),
        )
        .child(content)
    }
}
