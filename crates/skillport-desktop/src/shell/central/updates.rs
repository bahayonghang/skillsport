//! One centered Update Center dialog for scoped checks, inventory review,
//! explicit update confirmations, and Platform cleanup scans.
use super::*;
use crate::i18n::keys::central::{updateCenter as u, updateCheckMode as mode};
use crate::models::central::updates::{Command, Kind as UpdateKind, QueuedSync, Report, Updated};
use crate::models::settings_data::{Load, SkillSourcesModel, UpdateCheckMode};
use crate::views::central::updates::{CheckPreview, Draft, Opener, Review, Tab};
use background::Origin;
use gpui::{prelude::FluentBuilder, Div, FocusHandle, Pixels, WeakEntity};
#[cfg(test)]
use presentation::Pending;
use presentation::{Phase, Request, Runtime};
use skillport_core::services::central_updates::inventory::{
    MirrorPlan, SkillRefreshMode, SkillRefreshScope, SkillRefreshScopeKind,
    UnsupportedSkillReasonCode, WriteReference,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

mod approval;
pub(in crate::shell::central) mod background;
mod check_form;
mod checking;
mod chips;
mod cleanup;
mod edit;
mod footer;
mod holders;
mod inventory;
mod list;
mod presentation;
mod progress;
mod reset;
mod tabs;

const DIALOG: &str = "central-updates";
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
        &mut self,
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
    pub(super) fn confirm_updates(
        &mut self,
        ids: Vec<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
    pub(super) fn check_preview(&self, lib: &Library, cx: &App) -> (Opener, CheckPreview) {
        let default_mode = match self.preferences.read(cx).sources.read(cx).mode() {
            UpdateCheckMode::Sync => SkillRefreshMode::Sync,
            UpdateCheckMode::Regular => SkillRefreshMode::Regular,
        };
        let selected = self.list.read(cx).selection().len();
        let has_non_repo_filter = !self.view.q.is_empty()
            || !self.view.tags.is_empty()
            || self.view.installed != Installed::All;
        let opener = Opener::for_view(
            selected > 0,
            has_non_repo_filter,
            self.view.repo.as_deref(),
            lib.repositories.iter().map(|item| {
                let r = &item.repository;
                (
                    r.id.as_str(),
                    r.name.as_str(),
                    r.source_type == "github" && !r.is_unknown,
                )
            }),
        );
        let busy = self.central.read(cx).mutating()
            || self.projecting.is_some()
            || self.target.read(cx).state().switching().is_some();
        let count = if selected > 0 {
            selected
        } else {
            self.results.matches.len()
        };
        let preview = opener.preview(default_mode, count, busy);
        (opener, preview)
    }

    pub(super) fn updates(&mut self, check: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(lib) = self.library.clone() else {
            return;
        };
        let (mut opener, preview) = self.check_preview(&lib, cx);
        if preview.center_disabled || (check && preview.check_disabled) {
            return;
        }
        // With no projection pending these indices and the library belong to
        // the same generation. Selection order also deduplicates grouped rows.
        opener.skills = if opener.selected {
            self.list
                .read(cx)
                .selected_keys()
                .iter()
                .map(ToString::to_string)
                .collect()
        } else {
            self.results
                .matches
                .iter()
                .map(|&i| lib.rows[i].skill.id.clone())
                .collect()
        };
        let command = if check { Open::Check } else { Open::Load };
        self.open_center(lib, opener, command, w, cx)
    }
    fn open_center(
        &mut self,
        library: Arc<Library>,
        opener: Opener,
        command: Open,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (opener, scope, origin) = self.background.open(&library.target, &command, opener);
        let check = matches!(command, Open::Check);
        let confirm = matches!(command, Open::Confirm(_));
        let dismiss_on_backdrop = !confirm;
        let preference = self.preferences.read(cx).sources.clone();
        let locked = Rc::new(Cell::new(false));
        let session = Rc::new(Session::default());
        let holders = cx.new(|_| crate::models::central::updates::holders::Holders::default());
        let epoch = self.central.read(cx).target_epoch();
        let height = Rc::new(Cell::new(size::UPDATE_DIALOG_COMPACT_H));
        let page = cx.weak_entity();
        let local = self.target.read(cx).state().active().kind == TargetKind::Local;
        let view = cx.new(|cx: &mut Context<Center>| {
            cx.observe(&holders, |this, _, cx| {
                this.inline_rows = None;
                cx.notify();
            })
            .detach();
            cx.observe_in(&self.target, w, |this, target, w, cx| {
                if target.read(cx).state().active().id != this.library.target {
                    this.session.close();
                    this.locked.set(false);
                    ui::close_dialog(DIALOG, w, cx);
                }
            })
            .detach();
            cx.observe_in(&self.central, w, |this, model, w, cx| {
                if model.read(cx).mutating() {
                    this.clear_holders(cx);
                }
                if model.read(cx).target_epoch() != this.epoch && !this.session.closed.get() {
                    this.session.close();
                    this.locked.set(false);
                    ui::close_dialog(DIALOG, w, cx);
                }
                cx.notify();
            })
            .detach();
            cx.subscribe_in(&self.central, w, |this, _, event: &Updated, w, cx| {
                this.transition(Change::Finished(event), w, cx)
            })
            .detach();
            cx.observe(&preference, |this, p, cx| {
                if this.check
                    && p.read(cx).load().is_ready()
                    && !this.manual_mode_selected
                    && !this.mode_initialized
                {
                    let mode = if p.read(cx).mode() == UpdateCheckMode::Sync {
                        SkillRefreshMode::Sync
                    } else {
                        SkillRefreshMode::Regular
                    };
                    this.scope = this.opener.check(mode);
                    this.mode_initialized = true;
                }
                cx.notify()
            })
            .detach();
            let rename = ui::input_state(t(u::renameLabel), w, cx);
            cx.subscribe(&rename, |m, field, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    m.name_changed(field.read(cx).value().to_string(), cx)
                }
            })
            .detach();
            let tab_focus = Tab::ALL
                .into_iter()
                .map(|tab| (tab, cx.focus_handle()))
                .collect();
            let check_mode_focus = [cx.focus_handle(), cx.focus_handle()];
            Center {
                holders: holders.clone(),
                reset: None,
                mirror: None,
                rename,
                queued: None,
                pane: Pane::List,
                focus: cx.focus_handle(),
                tab_focus,
                check_mode_focus,
                central: self.central.clone(),
                page,
                library,
                opener,
                scope,
                local,
                preference: preference.clone(),
                mode_initialized: false,
                manual_mode_selected: false,
                session: session.clone(),
                epoch,
                pending: None,
                phase: Runtime {
                    check,
                    ..Default::default()
                }
                .phase(),
                height: height.clone(),
                expanded: false,
                locked: locked.clone(),
                check,
                confirm,
                report: None,
                readback: false,
                review: None,
                origin,
                draft: None,
                tab: Tab::Updates,
                opening_tab: Tab::Updates,
                error: None,
                rows: ui::FixedRows::new(size::UPDATE_INVENTORY_ROW_H),
                failure_rows: None,
                check_rows: ui::FixedRows::new(size::UPDATE_PROGRESS_ROW_H),
                scroll: ui::VirtualListScrollHandle::new(),
                review_scroll: ui::VirtualListScrollHandle::new(),
                errors_scroll: ui::VirtualListScrollHandle::new(),
                result_view: progress::ResultView::new(cx),
                inline_rows: None,
                check_scroll: ui::VirtualListScrollHandle::new(),
            }
        });
        let page = cx.weak_entity();
        let mut dialog = Dialog::new(
            DIALOG,
            t(if confirm {
                c::updateConfirmTitle
            } else {
                u::title
            }),
        )
        .fixed_height()
        .width(size::UPDATE_DIALOG_W)
        .height_from(height)
        .body(view.clone())
        .on_close(move |_, cx| {
            holders.update(cx, |model, cx| model.clear(cx));
            session.close();
            // The page or this view may be the one closing the dialog.
            let page = page.clone();
            cx.defer(move |cx| {
                page.update(cx, |page, _| page.background.dialog_closed())
                    .ok();
            });
        })
        .lock_while(locked);
        if dismiss_on_backdrop {
            dialog = dialog.dismiss_on_backdrop();
        }
        dialog.open(w, cx);
        match command {
            Open::Check => {
                preference.update(cx, |m, cx| m.ensure_loaded(cx));
                let ready = preference.read(cx).load().is_ready();
                let mode = if preference.read(cx).mode() == UpdateCheckMode::Sync {
                    SkillRefreshMode::Sync
                } else {
                    SkillRefreshMode::Regular
                };
                view.update(cx, |m, cx| {
                    if ready {
                        m.scope = m.opener.check(mode);
                        m.mode_initialized = true;
                    }
                    cx.notify()
                });
            }
            Open::Confirm(ids) => view.update(cx, |m, cx| m.run(Command::Confirm(ids), w, cx)),
            Open::Load => view.update(cx, |m, cx| m.run(Command::Load, w, cx)),
            Open::Scan(data) => view.update(cx, |m, cx| m.transition(Change::Scan(data), w, cx)),
        }
    }
}

enum Change<'a> {
    Scan(Arc<Review>),
    Start(Command),
    Finished(&'a Updated),
    Continue,
    CancelReset,
}

#[derive(Default)]
struct Session {
    closed: Cell<bool>,
    references: RefCell<Vec<WriteReference>>,
}

impl Session {
    fn revoke(&self) {
        for reference in self.references.borrow_mut().drain(..) {
            reference.revoke();
        }
    }

    fn close(&self) {
        self.closed.set(true);
        self.revoke();
    }

    fn accept(&self, report: &Report, target: &str, epoch: u64) -> Report {
        self.revoke();
        let mut report = report.clone();
        for item in &mut report.batch_failures {
            item.reference = None;
        }
        let mut references = self.references.borrow_mut();
        for item in &mut report.failures {
            if let Some(reference) = &item.reference {
                if reference.is_current(target, epoch) && report.kind == Some(reference.kind()) {
                    references.push(reference.clone());
                } else {
                    item.reference = None;
                }
            }
        }
        report
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.revoke();
    }
}

struct Center {
    holders: Entity<crate::models::central::updates::holders::Holders>,
    reset: Option<reset::Preview>,
    mirror: Option<Arc<MirrorPlan>>,
    queued: Option<Arc<QueuedSync>>,
    session: Rc<Session>,
    epoch: u64,
    rename: Entity<InputState>,
    pane: Pane,
    confirm: bool,
    report: Option<Report>,
    readback: bool,
    focus: FocusHandle,
    tab_focus: HashMap<Tab, FocusHandle>,
    check_mode_focus: [FocusHandle; 2],
    central: Entity<CentralModel>,
    page: WeakEntity<CentralPage>,
    library: Arc<Library>,
    opener: Opener,
    scope: SkillRefreshScope,
    local: bool,
    preference: Entity<SkillSourcesModel>,
    mode_initialized: bool,
    manual_mode_selected: bool,
    /// Presentation phase and origin of a successful result are independent.
    pending: Option<Request>,
    phase: Phase,
    /// Unclamped height shared with the overlay layer.
    height: Rc<Cell<Pixels>>,
    expanded: bool,
    locked: Rc<Cell<bool>>,
    check: bool,
    review: Option<Arc<Review>>,
    origin: Origin,
    draft: Option<Draft>,
    tab: Tab,
    /// 保留清单时，检查失败或取消预览要回到入场档位，而不是当前标签的档位。
    opening_tab: Tab,
    error: Option<SharedString>,
    rows: ui::FixedRows,
    failure_rows: Option<inventory::FailureRows>,
    check_rows: ui::FixedRows,
    scroll: ui::VirtualListScrollHandle,
    review_scroll: ui::VirtualListScrollHandle,
    errors_scroll: ui::VirtualListScrollHandle,
    result_view: progress::ResultView,
    inline_rows: Option<inventory::InlineRows>,
    check_scroll: ui::VirtualListScrollHandle,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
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

/// Two-band body content for the fixed-height Update Center dialog:
/// fixed top strips and a flexible middle region. The pinned bottom action bar
/// is derived centrally from runtime state in `footer.rs`.
pub(super) struct BodyFrame {
    pub(super) top: Vec<gpui::AnyElement>,
    pub(super) middle: gpui::AnyElement,
}

impl BodyFrame {
    pub(super) fn scrollable(content: impl IntoElement) -> Self {
        Self {
            top: Vec::new(),
            middle: div()
                .id("center-scroll")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .px(spacing::XL)
                .py(spacing::MD)
                .child(content)
                .into_any_element(),
        }
    }
}

impl Center {
    fn readback_pending(&self) -> bool {
        self.readback
    }
    pub(super) fn is_locked(&self) -> bool {
        self.locked.get() || self.readback_pending() || self.session.closed.get()
    }
    fn set_locked(&self, locked: bool, w: &mut Window, cx: &mut App) {
        self.locked.set(locked);
        ui::notify_modal(w, cx);
    }
    fn reset_inventory_scroll(&mut self) {
        self.scroll.set_offset(Default::default());
        self.scroll = ui::VirtualListScrollHandle::new();
    }
    pub(super) fn select_tab(
        &mut self,
        tab: Tab,
        move_focus: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_locked() {
            return;
        }
        if self.tab != tab {
            self.clear_holders(cx);
            self.tab = tab;
            self.reset_inventory_scroll();
        }
        if move_focus {
            if let Some(handle) = self.tab_focus.get(&tab) {
                handle.focus(w, cx);
            }
        }
        cx.notify();
    }
    pub(super) fn select_check_mode(
        &mut self,
        value: SkillRefreshMode,
        move_focus: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.manual_mode_selected = true;
        self.mode_initialized = true;
        self.scope = self.opener.check(value);
        if move_focus {
            let idx = usize::from(value == SkillRefreshMode::Sync);
            self.check_mode_focus[idx].focus(w, cx);
        }
        cx.notify();
    }
    fn show_pane(&mut self, pane: Pane, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_locked() && pane != Pane::List {
            return;
        }
        if pane != Pane::List {
            self.clear_holders(cx);
            self.expanded = false;
        }
        if pane != Pane::Mirror {
            self.mirror = None;
        }
        self.pane = pane;
        self.focus.focus(window, cx);
        cx.notify();
    }
    fn run(&mut self, command: Command, w: &mut Window, cx: &mut Context<Self>) {
        self.transition(Change::Start(command), w, cx);
    }

    /// Publish only the final state, even if a completion starts a confirmation
    /// or resumes a queued review. Local pane, tab and selection edits stay local.
    fn transition(&mut self, change: Change<'_>, w: &mut Window, cx: &mut Context<Self>) {
        if self.session.closed.get() || self.epoch != self.central.read(cx).target_epoch() {
            return;
        }
        match change {
            Change::Finished(event) => {
                let Some(request) = self.pending else {
                    return;
                };
                let model = self.central.read(cx);
                if model.update_request() != event.request
                    || model.update_kind().is_some_and(|kind| kind != &event.kind)
                    || !request.accepts(event)
                {
                    return;
                }
                self.pending = None;
                self.finish(event, request.origin, w, cx);
            }
            _ if self.locked.get() || self.pending.is_some() => return,
            Change::Start(Command::Reread) if self.readback_pending() => {
                self.start(Command::Reread, w, cx);
            }
            _ if self.readback_pending() => return,
            Change::Start(Command::Reread) => return,
            Change::Scan(data) => {
                let tab = [Tab::Duplicates, Tab::Leftovers]
                    .into_iter()
                    .find(|&tab| data.count(tab) != 0);
                self.present(data, Origin::Stored, tab);
            }
            Change::Start(command) => self.start(command, w, cx),
            Change::Continue => self.proceed(w, cx),
            Change::CancelReset => {
                self.reset = None;
                self.error = None;
                self.focus.focus(w, cx);
            }
        }
        self.phase = Runtime {
            pending: self
                .pending
                .filter(|_| !self.readback_pending())
                .map(|request| request.phase),
            reset_rows: self.reset.as_ref().map(reset::Preview::preview_count),
            check: self.check,
            terminal_summary: !self.readback_pending()
                && self.queued.is_none()
                && (self.confirm || !self.opener.agents.is_empty())
                && self.report.is_some()
                && self.review.is_some(),
            review_rows: self.review.as_ref().map(|r| r.count(self.opening_tab)),
            confirm: self.confirm,
        }
        .phase();
        let last = self.height.get();
        let height = self.phase.height(last);
        if height != last {
            self.height.set(height);
            ui::notify_modal(w, cx);
        }
        cx.notify();
    }

    fn present(&mut self, r: Arc<Review>, origin: Origin, retained: Option<Tab>) {
        self.origin = origin;
        self.reset_inventory_scroll();
        self.tab = if self.confirm {
            Tab::Updates
        } else {
            r.opening_tab(retained)
        };
        self.opening_tab = self.tab;
        self.failure_rows = None;
        self.draft = Some(Draft::new(&r, self.scope.agent_ids.as_deref(), self.local));
        self.review = Some(r);
    }
    fn proceed(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(queue) = self.queued.take() {
            self.confirm = false;
            self.pane = Pane::List;
            self.present(queue.review.clone(), Origin::Stored, None);
            self.focus.focus(w, cx);
        }
    }
    fn start(&mut self, command: Command, w: &mut Window, cx: &mut Context<Self>) {
        self.clear_holders(cx);
        let command = match (command, self.queued.as_ref()) {
            (Command::Load, Some(queue)) => Command::Confirm(queue.updates.clone()),
            (Command::Load, None) => {
                self.review = None;
                self.draft = None;
                Command::Load
            }
            (command, _) => command,
        };
        if !self.readback_pending() {
            self.error = None;
            self.expanded = false;
            self.review_scroll = ui::VirtualListScrollHandle::new();
            self.errors_scroll = ui::VirtualListScrollHandle::new();
        }
        let protect = !matches!(
            command,
            Command::Refresh
                | Command::Retry(..)
                | Command::Load
                | Command::Reread
                | Command::PreviewReset
                | Command::PreviewMirror
        );
        self.pane = Pane::List;
        self.mirror = None;
        let origin = self.origin.on_success(&command, &self.scope);
        let request = Request::for_command(&command, origin);
        let queue = match command {
            Command::Apply(_) | Command::Reread => self.queued.clone(),
            _ => None,
        };
        let started = self.central.update(cx, |model, cx| {
            model.run_update(&self.library.target, self.scope.clone(), command, queue, cx)
        });
        self.pending = started.then(|| request(self.central.read(cx).update_request()));
        self.set_locked(started && protect, w, cx);
        if started && origin == Origin::Check {
            self.check_scroll = ui::VirtualListScrollHandle::new();
            self.page
                .update(cx, |page, _| {
                    page.background
                        .started(&self.library.target, &self.opener, &self.scope);
                })
                .ok();
        }
        if started {
            self.focus.focus(w, cx);
        } else {
            self.error = Some(t(keys::shell::operationFailed))
        }
    }
    fn finish(&mut self, event: &Updated, origin: Origin, w: &mut Window, cx: &mut Context<Self>) {
        self.set_locked(false, w, cx);
        self.focus.focus(w, cx);
        if let Ok(outcome) = &event.result {
            if let Some(plan) = &outcome.mirror {
                self.mirror = Some(plan.clone());
                self.show_pane(Pane::Mirror, w, cx);
                return;
            }
            if let Some(preview) = &outcome.reset {
                self.reset = Some(reset::Preview::new(preview.clone()));
                return;
            }
            if !outcome.before_sync.is_empty() {
                if let Ok(review) = &outcome.review {
                    self.queued = Some(Arc::new(QueuedSync {
                        review: review.clone(),
                        updates: outcome.before_sync.clone(),
                        repositories: self
                            .scope
                            .repository_ids
                            .clone()
                            .unwrap_or_else(|| self.opener.syncable.clone()),
                        library: self.library.clone(),
                    }));
                    self.confirm = true;
                    self.check = false;
                    self.start(Command::Confirm(outcome.before_sync.clone()), w, cx);
                    return;
                }
            }
            if let Some(report) = &outcome.report {
                self.reset = None;
                self.report = Some(
                    self.session
                        .accept(report, &self.library.target, self.epoch),
                );
                self.readback = true;
                self.page
                    .update(cx, |p, cx| {
                        p.platforms.update(cx, |model, cx| model.reload(cx))
                    })
                    .ok();
            }
        }
        let review = event
            .result
            .as_ref()
            .and_then(|outcome| outcome.review.as_ref());
        match review {
            Ok(review) => {
                self.check = false;
                self.error = None;
                let before = if std::mem::take(&mut self.readback) {
                    if let Some(queue) = self.queued.take() {
                        self.confirm = false;
                        if queue.matches(review) {
                            self.present(review.clone(), Origin::Stored, None);
                        } else {
                            self.review = None;
                            self.draft = None;
                            self.check = true;
                            self.error = Some(t(u::recheckRequired));
                        }
                        return;
                    }
                    self.review.take().zip(self.draft.take())
                } else {
                    None
                };
                self.present(review.clone(), origin, before.is_some().then_some(self.tab));
                // Otherwise the next Apply would also include what was left out.
                if let (Some((before, old)), Some(draft)) = (before, &mut self.draft) {
                    draft.keep_choices(review, &before, old);
                }
            }
            Err(e) => {
                let message = if self.readback_pending() {
                    t(u::reloadRequired)
                } else {
                    i18n::format_backend_error(e)
                };
                ui::Toast::error(message.clone()).push(w, cx);
                self.error = Some(message)
            }
        }
    }
    fn settings(&self, id: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        if self.is_locked() {
            return;
        }
        ui::close_dialog(DIALOG, w, cx);
        self.page.update(cx, |_, cx| cx.emit(SettingsLink(id))).ok();
    }
    fn scope_label(&self) -> SharedString {
        self.opener
            .describe(&self.scope, |id| self.repo_label(Some(id)).to_string())
            .full_text()
    }
}
impl Render for Center {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut top: Vec<gpui::AnyElement> = Vec::new();
        let show_report =
            self.phase.shows_report() && self.pane == Pane::List && self.report.is_some();
        if show_report {
            top.push(self.result_summary(cx).into_any_element());
        }
        if let Some(err) = self.error.clone() {
            top.push(
                div()
                    .when(self.check && self.report.is_some(), |element| {
                        element.debug_selector(|| "update-recheck-required".into())
                    })
                    .text_role(TextRole::Meta)
                    .text_color(theme::tokens(cx).danger)
                    .child(err)
                    .into_any_element(),
            );
        }
        let frame = match self.phase {
            Phase::Waiting(_) => self
                .checking_frame(cx)
                .unwrap_or_else(|| BodyFrame::scrollable(self.progress(cx))),
            Phase::Reset(_) => BodyFrame::scrollable(self.reset_form(cx)),
            Phase::Check => BodyFrame::scrollable(self.check_form(window, cx)),
            Phase::Unavailable if !self.readback_pending() => BodyFrame::scrollable(tagged(
                "load",
                Button::new("load", t(keys::common::retry))
                    .disabled(self.is_locked())
                    .on_click(cx.listener(|m, _, w, cx| m.run(Command::Load, w, cx))),
            )),
            Phase::Summary | Phase::Unavailable => BodyFrame {
                top: Vec::new(),
                middle: div().flex_1().min_h_0().into_any_element(),
            },
            Phase::Inventory(_) | Phase::Confirm(_) => self.inventory_frame(window, cx),
        };
        top.extend(frame.top);
        let middle = if show_report && self.expanded {
            self.result_errors(window, cx).into_any_element()
        } else {
            frame.middle
        };
        // Scrolls only when the strips and the smallest list no longer fit together.
        let mut body = div()
            .id("center-body")
            .debug_selector(|| "center-body".into())
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .min_h_0()
            .track_scroll(self.result_view.body_scroll(self.expanded))
            .overflow_y_scroll();
        if !top.is_empty() {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .w_full()
                    .min_w_0()
                    .px(spacing::XL)
                    .pt(spacing::XS)
                    .pb(spacing::SM)
                    .gap(spacing::SM)
                    .children(top),
            );
        }
        div()
            .id("center")
            .size_full()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .track_focus(&self.focus)
            .child(body.child(middle))
            .children(self.footer(cx))
    }
}
