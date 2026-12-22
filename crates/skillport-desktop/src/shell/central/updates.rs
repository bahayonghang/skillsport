//! One centered Update Center dialog for scoped checks, inventory review,
//! explicit update confirmations, and Platform cleanup scans.
use super::*;
use crate::i18n::keys::central::{updateCenter as u, updateCheckMode as mode};
use crate::models::central::updates::{Command, Report, Updated};
use crate::models::settings_data::{Load, SkillSourcesModel, UpdateCheckMode};
use crate::views::central::updates::{
    resolve_check_scope, CheckRepo, CheckScopeInput, Draft, Opener, ResolvedCheckScope, Review, Tab,
};
use footer::{Frame, Pending};
use gpui::{Div, FocusHandle, Pixels, WeakEntity};
use skillport_core::services::central_updates::inventory::{
    MirrorPlan, SkillRefreshMode, SkillRefreshScope, SkillRefreshScopeKind,
    UnsupportedSkillReasonCode,
};
use std::{cell::Cell, rc::Rc};

mod approval;
pub(in crate::shell::central) mod background;
mod check_form;
mod checking;
mod chips;
mod cleanup;
mod edit;
mod footer;
mod inventory;
mod list;
mod progress;
mod reset;
mod tabs;

const DIALOG: &str = "central-updates";
pub struct SettingsLink(pub &'static str);
impl EventEmitter<SettingsLink> for CentralPage {}

enum Open {
    Check,
    /// `Some` reads the result of a check that ended in the background.
    Load(Option<Box<background::Checked>>),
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
    pub(super) fn resolve_check_scope(&self, lib: &Library, cx: &App) -> ResolvedCheckScope {
        let default_mode = match self.preferences.read(cx).sources.read(cx).mode() {
            UpdateCheckMode::Sync => SkillRefreshMode::Sync,
            UpdateCheckMode::Regular => SkillRefreshMode::Regular,
        };
        let selected_skills: Vec<String> = self
            .list
            .read(cx)
            .selected_keys()
            .iter()
            .map(ToString::to_string)
            .collect();
        let matched_skills: Vec<String> = self
            .results
            .matches
            .iter()
            .filter_map(|&i| lib.rows.get(i).map(|row| row.skill.id.clone()))
            .collect();
        let has_non_repo_filter = !self.view.q.is_empty()
            || !self.view.tags.is_empty()
            || self.view.installed != Installed::All;
        let repositories: Vec<CheckRepo> = lib
            .repositories
            .iter()
            .map(|item| {
                let r = &item.repository;
                CheckRepo {
                    id: r.id.clone(),
                    name: r.name.clone(),
                    syncable: r.source_type == "github" && !r.is_unknown,
                }
            })
            .collect();
        resolve_check_scope(&CheckScopeInput {
            default_mode,
            selected_skills: &selected_skills,
            matched_skills: &matched_skills,
            has_non_repo_filter,
            selected_repo: self.view.repo.as_deref(),
            repositories: &repositories,
            mutating: self.central.read(cx).mutating(),
            projecting: self.projecting.is_some(),
            target_switching: self.target.read(cx).state().switching().is_some(),
        })
    }
    pub(super) fn updates(&mut self, check: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(lib) = self.library.clone() else {
            return;
        };
        let resolved = self.resolve_check_scope(&lib, cx);
        if resolved.center_disabled || (check && resolved.check_disabled) {
            return;
        }
        let (opener, command) = if check {
            (resolved.opener, Open::Check)
        } else {
            match self.background.take_ready(&lib.target) {
                Some(checked) => (checked.opener.clone(), Open::Load(Some(Box::new(checked)))),
                None => (resolved.opener, Open::Load(None)),
            }
        };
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
        // A finished platform scan can replace the dialog of a running check.
        self.background.dialog_closed();
        let check = matches!(command, Open::Check);
        let confirm = matches!(command, Open::Confirm(_));
        let dismiss_on_backdrop = !confirm;
        let preference = self.preferences.read(cx).sources.clone();
        let locked = Rc::new(Cell::new(false));
        let frame = Frame::Compact;
        let height = Rc::new(Cell::new(frame.height()));
        let page = cx.weak_entity();
        let local = self.target.read(cx).state().active().kind == TargetKind::Local;
        let view = cx.new(|cx: &mut Context<Center>| {
            cx.observe_in(&self.target, w, |this, target, w, cx| {
                if target.read(cx).state().active().id != this.library.target {
                    this.locked.set(false);
                    ui::close_dialog(DIALOG, w, cx);
                }
            })
            .detach();
            cx.observe(&self.central, |_, _, cx| cx.notify()).detach();
            cx.subscribe_in(&self.central, w, |this, _, event: &Updated, w, cx| {
                this.finish(event, w, cx);
                this.sync_frame(w, cx)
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
            let mut checked = None;
            let scope = match &command {
                Open::Load(Some(result)) => {
                    checked = result
                        .untouched
                        .then(|| background::stored_in(&result.scope));
                    result.scope.clone()
                }
                Open::Scan(_) => opener.request(opener.preferred(), SkillRefreshMode::Sync),
                Open::Load(None) => opener.request(opener.preferred(), SkillRefreshMode::Regular),
                _ => opener.check(SkillRefreshMode::Regular),
            };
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
                pending: None,
                frame,
                height: height.clone(),
                expanded: false,
                retry: Vec::new(),
                locked: locked.clone(),
                check,
                confirm,
                report: None,
                review: None,
                from_check: false,
                checked,
                draft: None,
                tab: Tab::Updates,
                error: None,
                rows: ui::FixedRows::new(size::UPDATE_INVENTORY_ROW_H),
                aux_rows: ui::FixedRows::new(size::UPDATE_AUX_ROW_H),
                check_rows: ui::FixedRows::new(size::UPDATE_PROGRESS_ROW_H),
                scroll: ui::VirtualListScrollHandle::new(),
                review_scroll: ui::VirtualListScrollHandle::new(),
                errors_scroll: ui::VirtualListScrollHandle::new(),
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
        .step_back()
        .width(size::UPDATE_DIALOG_W)
        .height_from(height)
        .body(view.clone())
        .on_close(move |_, cx| {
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
            Open::Load(_) => view.update(cx, |m, cx| m.run(Command::Load, w, cx)),
            Open::Scan(data) => view.update(cx, |m, cx| {
                m.present(data, false);
                m.sync_frame(w, cx);
                cx.notify()
            }),
        }
    }
}

struct Center {
    reset: Option<reset::Preview>,
    mirror: Option<Arc<MirrorPlan>>,
    queued: Option<Arc<Review>>,
    rename: Entity<InputState>,
    pane: Pane,
    confirm: bool,
    report: Option<Report>,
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
    /// The command whose result the dialog waits for.
    pending: Option<Pending>,
    frame: Frame,
    /// Dialog height shared with the overlay layer; follows `frame`.
    height: Rc<Cell<Pixels>>,
    expanded: bool,
    retry: Vec<String>,
    locked: Rc<Cell<bool>>,
    check: bool,
    review: Option<Arc<Review>>,
    /// `review` is the result of a check that succeeded, not just a stored inventory.
    from_check: bool,
    /// The stored inventory that the first load reads when it is the untouched
    /// result of a check that ended in the background.
    checked: Option<(SkillRefreshScopeKind, Option<SkillRefreshMode>)>,
    draft: Option<Draft>,
    tab: Tab,
    error: Option<SharedString>,
    rows: ui::FixedRows,
    aux_rows: ui::FixedRows,
    check_rows: ui::FixedRows,
    scroll: ui::VirtualListScrollHandle,
    review_scroll: ui::VirtualListScrollHandle,
    errors_scroll: ui::VirtualListScrollHandle,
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
    pub(super) fn is_locked(&self) -> bool {
        self.locked.get()
    }
    pub(super) fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub(super) fn is_terminal_summary(&self) -> bool {
        (self.confirm || !self.opener.agents.is_empty())
            && self.report.is_some()
            && self.review.is_some()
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
        if self.tab != tab {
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
            self.expanded = false;
        }
        if pane != Pane::Mirror {
            self.mirror = None;
        }
        self.pane = pane;
        self.focus.focus(window, cx);
        cx.notify();
    }
    fn present(&mut self, r: Arc<Review>, from_check: bool) {
        self.from_check = from_check;
        self.reset_inventory_scroll();
        self.tab = r.preferred();
        self.draft = Some(Draft::new(&r, self.scope.agent_ids.as_deref(), self.local));
        self.review = Some(r);
    }
    fn proceed(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.is_locked() {
            return;
        }
        if let Some(review) = self.queued.take() {
            self.confirm = false;
            self.pane = Pane::List;
            // Updates found by the same check may have been skipped or failed.
            self.present(review, false);
            self.sync_frame(w, cx);
            self.focus.focus(w, cx);
            cx.notify();
        }
    }
    fn run(&mut self, command: Command, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy() || self.is_locked() {
            return;
        }
        self.error = None;
        self.report = None;
        self.expanded = false;
        self.review_scroll = ui::VirtualListScrollHandle::new();
        self.errors_scroll = ui::VirtualListScrollHandle::new();
        self.retry = if let Command::Retry(ids, _) = &command {
            ids.clone()
        } else {
            Vec::new()
        };
        let protect = !matches!(
            command,
            Command::Refresh
                | Command::Retry(..)
                | Command::Load
                | Command::PreviewReset
                | Command::PreviewMirror
        );
        self.pane = Pane::List;
        self.mirror = None;
        let pending = Pending::of(&command);
        let is_check = matches!(command, Command::Refresh | Command::Retry(..));
        let started = self.central.update(cx, |model, cx| {
            model.run_update(&self.library.target, self.scope.clone(), command, cx)
        });
        self.pending = started.then_some(pending);
        self.set_locked(started && protect, w, cx);
        if started && is_check {
            self.check_scroll = ui::VirtualListScrollHandle::new();
            let check = background::Checked {
                target: self.library.target.clone(),
                opener: self.opener.clone(),
                scope: self.scope.clone(),
                untouched: true,
            };
            self.page
                .update(cx, |page, _| page.background.started(check))
                .ok();
        }
        if started {
            self.focus.focus(w, cx);
        } else {
            self.error = Some(t(keys::shell::operationFailed))
        }
        self.sync_frame(w, cx);
        cx.notify();
    }
    fn finish(&mut self, event: &Updated, w: &mut Window, cx: &mut Context<Self>) {
        self.set_locked(false, w, cx);
        let Some(finished) = self.pending.take() else {
            return;
        };
        self.focus.focus(w, cx);
        let mut before = None;
        if let Ok(outcome) = &event.result {
            if let Some(plan) = &outcome.mirror {
                self.mirror = Some(plan.clone());
                self.show_pane(Pane::Mirror, w, cx);
                return;
            }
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
                    self.run(Command::Confirm(outcome.before_sync.clone()), w, cx);
                    return;
                }
            }
            if let Some(report) = &outcome.report {
                self.reset = None;
                self.report = Some(report.clone());
                before = self.review.take().zip(self.draft.take());
                self.page
                    .update(cx, |p, cx| {
                        p.platforms.update(cx, |model, cx| model.reload(cx))
                    })
                    .ok();
                if self.queued.is_some() {
                    self.proceed(w, cx);
                    return;
                }
            }
        }
        let review = event
            .result
            .as_ref()
            .and_then(|outcome| outcome.review.as_ref());
        match review {
            Ok(review) => {
                self.check = false;
                if !self.retry.is_empty() {
                    background::retry_toast(&self.retry, review).push(w, cx)
                }
                let checked = self.checked.take() == Some(background::stored_in(&self.scope));
                let from_check = match finished {
                    Pending::Check => true,
                    Pending::Preview => checked,
                    Pending::Write => false,
                };
                self.present(review.clone(), from_check);
                // Otherwise the next Apply would also include what was left out.
                if let (Some((before, old)), Some(draft)) = (before, &mut self.draft) {
                    draft.keep_choices(review, &before, old);
                }
            }
            Err(e) => {
                let message = if self.report.is_some() {
                    self.confirm = false;
                    t(u::reloadRequired)
                } else {
                    i18n::format_backend_error(e)
                };
                ui::Toast::error(message.clone()).push(w, cx);
                self.error = Some(message)
            }
        }
        cx.notify()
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
        if self.report.is_some()
            && !self.busy()
            && self.reset.is_none()
            && !self.check
            && self.pane == Pane::List
        {
            top.push(self.result_summary(cx).into_any_element());
        }
        if let Some(err) = self.error.clone() {
            top.push(
                div()
                    .text_role(TextRole::Meta)
                    .text_color(theme::tokens(cx).danger)
                    .child(err)
                    .into_any_element(),
            );
        }
        let frame = if self.busy() {
            self.checking_frame(cx)
                .unwrap_or_else(|| BodyFrame::scrollable(self.progress(cx)))
        } else if self.reset.is_some() {
            BodyFrame::scrollable(self.reset_form(cx))
        } else if self.check {
            BodyFrame::scrollable(self.check_form(window, cx))
        } else {
            self.inventory_frame(window, cx)
        };
        top.extend(frame.top);
        let middle = if self.report_has_expanded_errors() {
            self.result_errors(cx).into_any_element()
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
