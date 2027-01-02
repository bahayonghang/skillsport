//! One centered Update Center dialog for scoped checks, inventory review,
//! explicit update confirmations, and Platform cleanup scans.
use super::*;
use crate::i18n::keys::central::{updateCenter as u, updateCheckMode as mode};
use crate::models::central::updates::{Command, Kind as UpdateKind, QueuedSync, Report, Updated};
use crate::models::settings_data::{Load, SkillSourcesModel, UpdateCheckMode};
use crate::views::central::updates::{CheckPreview, Draft, Opener, Review, Tab};
use background::Origin;
use frame::BodyFrame;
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
mod frame;
mod holders;
mod identity;
mod inventory;
mod list;
mod open;
mod presentation;
mod progress;
mod reset;
mod retry;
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

    fn accept(&self, report: &Report, target: &str, epoch: u64, retry: bool) -> Report {
        if retry {
            self.references
                .borrow_mut()
                .retain(|r| r.is_current(target, epoch));
        } else {
            self.revoke();
        }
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
    platforms: Entity<PlatformModel>,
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
    retry: retry::State,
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
            Command::Apply(_) | Command::RetryWrites(_) | Command::Reread => self.queued.clone(),
            _ => None,
        };
        let retry = matches!(command, Command::RetryWrites(_));
        let started = self.central.update(cx, |model, cx| {
            model.run_update(&self.library.target, self.scope.clone(), command, queue, cx)
        });
        self.pending = started.then(|| request(self.central.read(cx).update_request()));
        self.retry.running = started && retry;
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
                self.accept_write_report(report);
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
                    // 回读期间可展开详情；解锁后重试和占用按钮会改变行高。
                    self.result_view.invalidate_details();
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
    pub(super) fn agent_label(&self, agent_id: &str, cx: &App) -> SharedString {
        identity::agent_display_name(&self.platforms, agent_id, cx)
    }
    pub(super) fn skill_label(&self, skill_id: &str) -> SharedString {
        identity::skill_display_name(&self.library, skill_id)
    }
}
