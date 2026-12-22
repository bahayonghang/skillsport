//! The shared lifecycle for Central actions. The dialog owns the preview,
//! the Central entity owns writes and survives a route or target change.
use super::*;
use crate::models::central::management::{Change, Finished, Report};
use crate::ui::skill_card::PlatformCard;
use crate::ui::{Checkbox, TextInput, Toast};
use crate::views::central::actions::{Delete, Install, Uninstall};
use crate::views::platform::Batch;
use gpui::{Div, FocusHandle};
use skillport_core::services::central_skills::BatchDeleteCentralSkillPreviewResult;
use std::{cell::Cell, rc::Rc};

mod clear;
mod delete;
mod install;
mod tags;
mod tasks;
pub(super) mod transfer;

const WINDOW: &str = "central-manage";

impl CentralPage {
    pub(super) fn bulk(&self, cx: &Context<Self>) -> Div {
        let selected = self.list.read(cx).selection().len();
        let button = |tag: &'static str, label: SharedString, action| {
            div().debug_selector(move || tag.into()).child(
                Button::new(tag, label)
                    .disabled(self.projecting.is_some() || self.central.read(cx).mutating())
                    .on_click(
                        cx.listener(move |this, _, w, cx| this.open_manage(action, None, w, cx)),
                    ),
            )
        };
        line()
            .flex_wrap()
            .px(spacing::PAGE)
            .py(spacing::XS)
            .flex_shrink_0()
            .child(button(
                "central-bulk-install",
                count(c::batchInstallSelected, selected),
                CentralAction::InstallTo,
            ))
            .child(button(
                "central-bulk-uninstall",
                t(c::uninstallFromPlatforms),
                CentralAction::UninstallFromPlatforms,
            ))
            .child(button(
                "central-bulk-tags",
                t(c::bulkBarOpenCategorize),
                CentralAction::Tags,
            ))
            .child(button(
                "central-bulk-delete",
                count(c::batchDeleteSelected, selected),
                CentralAction::Delete,
            ))
            .children(
                self.update_selected_count(cx)
                    .filter(|count| *count > 0)
                    .map(|n| {
                        button(
                            "central-bulk-update",
                            count(c::updateSelected, n),
                            CentralAction::Update,
                        )
                    }),
            )
            .child(
                Button::new("clear-selection", t(c::clearSelection))
                    .ghost()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.list.update(cx, |list, cx| list.clear_selection(cx))
                    })),
            )
    }

    pub(in crate::shell) fn setup_import(
        &self,
        ids: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(library) = self.central.read(cx).library().cloned() else {
            return;
        };
        let state = self.target.read(cx).state();
        if state.switching().is_some()
            || library.target != state.active().id
            || self.central.read(cx).mutating()
        {
            return;
        }
        let ids: HashSet<_> = ids.into_iter().collect();
        let rows: Vec<_> = library
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| ids.contains(&r.skill.id).then_some(i))
            .collect();
        if rows.is_empty() {
            return;
        }
        Open {
            target: self.target.clone(),
            central: self.central.clone(),
            platforms: self.platforms.clone(),
            title: t(c::batchInstallTitle),
            form: Form::Install(Install::new(state.active())),
            library,
            rows,
            selection: None,
            source: None,
        }
        .show(window, cx);
    }

    pub(in crate::shell) fn install_member(
        &mut self,
        key: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active = self.target.read(cx).state().active();
        if self.library.as_ref().is_some_and(|lib| {
            lib.target == active.id && lib.rows.iter().any(|row| row.skill.id == key.as_ref())
        }) && self.projecting.is_none()
            && !self.central.read(cx).mutating()
        {
            self.open_manage(CentralAction::InstallTo, Some(key), window, cx);
        } else {
            Toast::error(t(keys::shell::operationFailed)).push(window, cx);
        }
    }

    pub(super) fn open_manage(
        &mut self,
        action: CentralAction,
        key: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bulk = key.is_none();
        if action == CentralAction::Tags {
            self.categorize(key, window, cx);
            return;
        }
        let ids = key
            .map(|k| vec![k])
            .unwrap_or_else(|| self.list.read(cx).selected_keys());
        let Some(library) = self.library.clone() else {
            return;
        };
        if ids.is_empty()
            || self.projecting.is_some()
            || self.central.read(cx).mutating()
            || self.target.read(cx).state().switching().is_some()
        {
            return;
        }
        let selected: HashSet<_> = ids.iter().map(|id| id.as_ref()).collect();
        let rows: Vec<_> = library
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| selected.contains(r.skill.id.as_str()).then_some(i))
            .collect();
        if rows.len() != ids.len() {
            return;
        }
        let target = self.target.read(cx).state().active();
        if action == CentralAction::Update {
            self.confirm_updates(
                rows.into_iter()
                    .filter(|&i| library.rows[i].has_update())
                    .map(|i| library.rows[i].skill.id.clone())
                    .collect(),
                window,
                cx,
            );
            return;
        }
        let (title, form) = match action {
            CentralAction::Delete => (
                if rows.len() == 1 {
                    t_with(
                        c::deleteSkillLabel,
                        &[("name", &library.rows[rows[0]].skill.name)],
                    )
                } else {
                    count(c::batchDeleteTitle, rows.len())
                },
                Form::Delete(Delete::default(), None),
            ),
            CentralAction::UninstallFromPlatforms => (
                t(c::batchUninstallTitle),
                Form::Uninstall(Uninstall::new(rows.iter().map(|&i| &library.rows[i].skill))),
            ),
            CentralAction::InstallTo => {
                let title = if rows.len() == 1 {
                    t_with(
                        keys::installDialog::title,
                        &[("name", &library.rows[rows[0]].skill.name)],
                    )
                } else {
                    t(c::batchInstallTitle)
                };
                (title, Form::Install(Install::new(target)))
            }
            _ => return,
        };
        Open {
            target: self.target.clone(),
            central: self.central.clone(),
            platforms: self.platforms.clone(),
            title,
            form,
            library,
            rows,
            selection: bulk.then(|| self.list.clone()),
            source: None,
        }
        .show(window, cx);
    }
}

pub(in crate::shell) struct PlatformSource {
    pub remove: bool,
    pub batch: Batch,
    pub selection: Option<Entity<CardList<PlatformCard>>>,
    pub label: SharedString,
}

struct Open {
    central: Entity<CentralModel>,
    platforms: Entity<PlatformModel>,
    target: Entity<TargetModel>,
    title: SharedString,
    form: Form,
    library: Arc<Library>,
    rows: Vec<usize>,
    selection: Option<Entity<CardList<CentralCard>>>,
    source: Option<PlatformSource>,
}

impl PlatformSource {
    pub fn open(
        self,
        central: Entity<CentralModel>,
        platforms: Entity<PlatformModel>,
        target: Entity<TargetModel>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let active = target.read(cx).state().active();
        let Some(library) = central
            .read(cx)
            .library()
            .filter(|lib| lib.target == active.id)
            .cloned()
        else {
            Toast::error(t(keys::shell::operationFailed)).push(window, cx);
            return;
        };
        let ids = self.batch.ids();
        let rows: Vec<_> = library
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| (ids.len() == 1 && r.skill.id == ids[0]).then_some(i))
            .collect();
        let (title, form) = if self.remove {
            (
                count(
                    keys::platform::batchDeleteDialogTitle,
                    self.batch.rows().len(),
                ),
                Form::RemovePlatform,
            )
        } else if self.selection.is_some() {
            (
                t(keys::platform::transferDialogTitle),
                Form::Install(Install::new(active)),
            )
        } else {
            let Some(&i) = rows.first() else {
                Toast::error(t_with(
                    c::installError,
                    &[("error", &t(keys::platform::notFound))],
                ))
                .push(window, cx);
                return;
            };
            (
                t_with(
                    keys::installDialog::title,
                    &[("name", &library.rows[i].skill.name)],
                ),
                Form::Install(Install::new(active)),
            )
        };
        Open {
            central,
            platforms,
            target,
            title,
            form,
            library,
            rows,
            selection: None,
            source: Some(self),
        }
        .show(window, cx);
    }
}

impl Open {
    fn show(self, window: &mut Window, cx: &mut App) {
        let target = self.target.read(cx).state().active();
        let Self {
            title,
            form,
            library,
            rows,
            selection,
            source,
            ..
        } = self;
        let cancel = cx.focus_handle().tab_stop(true);
        let locked = Rc::new(Cell::new(false));
        let input = ui::input_state(
            t(if target.kind == TargetKind::Local {
                c::batchInstallProjectPathPlaceholder
            } else {
                c::batchInstallRemoteProjectPathPlaceholder
            }),
            window,
            cx,
        );
        let body = cx.new(|cx: &mut Context<Manage>| {
            cx.observe_in(&self.target, window, |m, target, window, cx| {
                if target.read(cx).state().active().id != m.library.target {
                    m.locked.set(false);
                    crate::shell::settings::close_platform_drawer(window, cx);
                    ui::close_dialog(WINDOW, window, cx);
                }
            })
            .detach();
            cx.observe(&self.platforms, |m, _, cx| {
                m.refresh(cx);
                cx.notify()
            })
            .detach();
            cx.subscribe(&input, |_, _, _: &InputEvent, cx| cx.notify())
                .detach();
            cx.subscribe_in(&self.central, window, |m, _, event: &Finished, w, cx| {
                m.finish(event, w, cx)
            })
            .detach();
            let mut dialog = Manage {
                library,
                removal_sizes: ui::FixedRows::new(size::LIST_ROW),
                removal_scroll: ui::VirtualListScrollHandle::new(),
                rows,
                form,
                selection,
                source,
                central: self.central.clone(),
                platforms: self.platforms.clone(),
                input,
                cancel: cancel.clone(),
                locked: locked.clone(),
                error: None,
                report: None,
                preview: None,
            };
            dialog.refresh(cx);
            if let (Some(source), Form::Install(form)) = (&dialog.source, &mut dialog.form) {
                form.exclude_source(source.batch.agent());
            }
            if matches!(dialog.form, Form::Delete(..)) {
                dialog.preview_delete(window, cx);
            }
            dialog
        });
        Dialog::new(WINDOW, title)
            .width(crate::theme::tokens::palette::PALETTE_W)
            .body(body)
            .lock_while(locked)
            .open(window, cx);
        cancel.focus(window, cx);
    }
}

enum Form {
    RemovePlatform,
    Install(Install),
    Uninstall(Uninstall),
    Delete(Delete, Option<BatchDeleteCentralSkillPreviewResult>),
}

struct Manage {
    source: Option<PlatformSource>,
    removal_sizes: ui::FixedRows,
    removal_scroll: ui::VirtualListScrollHandle,
    library: Arc<Library>,
    rows: Vec<usize>,
    selection: Option<Entity<CardList<CentralCard>>>,
    form: Form,
    central: Entity<CentralModel>,
    platforms: Entity<PlatformModel>,
    input: Entity<InputState>,
    cancel: FocusHandle,
    locked: Rc<Cell<bool>>,
    error: Option<SharedString>,
    report: Option<Report>,
    preview: Option<Task<()>>,
}

fn line() -> Div {
    div().flex().items_center().gap(spacing::SM)
}
fn stack() -> Div {
    div().flex().flex_col().w_full().gap(spacing::MD)
}
fn note(label: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_color(theme::tokens(cx).muted)
        .text_role(TextRole::Meta)
        .child(label.into())
}
fn count(key: i18n::Key, value: usize) -> SharedString {
    t_with(key, &[("count", &value.to_string())])
}

impl Manage {
    fn refresh(&mut self, cx: &App) {
        if let Form::Install(form) = &mut self.form {
            let m = self.platforms.read(cx);
            let single = (self.rows.len() == 1).then(|| &self.library.rows[self.rows[0]].skill);
            form.refresh(m.agents(), m.visibility(), single);
        }
    }

    fn ids(&self) -> Vec<String> {
        if let Some(source) = &self.source {
            return source.batch.ids();
        }
        self.rows
            .iter()
            .map(|&i| self.library.rows[i].skill.id.clone())
            .collect()
    }

    fn submit(&mut self, change: Change, cx: &mut Context<Self>) {
        if self.locked.get() {
            return;
        }
        self.error = None;
        self.report = None;
        let source = self.source.as_ref().map(|s| s.batch.clone());
        let started = self.central.update(cx, |m, cx| {
            m.change_checked(change, &self.library.target, source, cx)
        });
        self.locked.set(started);
        if !started {
            self.error = Some(t(keys::shell::operationFailed));
        }
        cx.notify();
    }

    fn finish(&mut self, event: &Finished, w: &mut Window, cx: &mut Context<Self>) {
        if !self.locked.replace(false) {
            return;
        }
        match &event.result {
            Err(e) => {
                let message = i18n::format_backend_error(e);
                Toast::error(message.clone()).push(w, cx);
                self.error = Some(message);
            }
            Ok(report) => {
                if let Some(source) = &self.source {
                    if let Some(list) = &source.selection {
                        let failed: HashSet<_> =
                            report.failed.iter().map(|(id, _, _)| id).collect();
                        let keep: Vec<_> = source
                            .batch
                            .rows()
                            .iter()
                            .filter(|row| {
                                failed.contains(if source.remove { &row.row_id } else { &row.id })
                            })
                            .map(|row| SharedString::from(row.row_id.clone()))
                            .collect();
                        list.update(cx, |list, cx| list.retain_selection(&keep, cx));
                    }
                }
                if let Some(list) = &self.selection {
                    let mut failed: Vec<_> = report
                        .failed
                        .iter()
                        .map(|(id, _, _)| SharedString::from(id.clone()))
                        .collect();
                    if let Form::Delete(_, Some(preview)) = &self.form {
                        failed.extend(
                            preview
                                .failed
                                .iter()
                                .map(|r| SharedString::from(r.skill_id.clone())),
                        );
                    }
                    list.update(cx, |l, cx| l.retain_selection(&failed, cx));
                }
                let message = match &self.form {
                    Form::RemovePlatform if report.failed.is_empty() => {
                        count(keys::platform::batchDeleteSuccess, report.succeeded)
                    }
                    Form::RemovePlatform => t_with(
                        keys::platform::batchDeletePartial,
                        &[
                            ("succeeded", &report.succeeded.to_string()),
                            ("failed", &report.failed.len().to_string()),
                        ],
                    ),
                    Form::Delete(_, _) => {
                        if report.failed.is_empty() {
                            count(c::batchDeleteSuccess, report.succeeded)
                        } else {
                            t_with(
                                c::batchDeletePartialError,
                                &[
                                    ("succeeded", &report.succeeded.to_string()),
                                    ("failed", &report.failed.len().to_string()),
                                ],
                            )
                        }
                    }
                    Form::Uninstall(_) => t_with(
                        if report.failed.is_empty() {
                            c::batchUninstallSuccess
                        } else {
                            c::batchUninstallPartial
                        },
                        &[
                            ("succeeded", &report.succeeded.to_string()),
                            ("skipped", &report.skipped.to_string()),
                            ("failed", &report.failed.len().to_string()),
                        ],
                    ),
                    Form::Install(_) => t_with(
                        if report.failed.is_empty() {
                            c::batchInstallSkippedToast
                        } else {
                            c::batchInstallPartialToast
                        },
                        &[
                            ("succeededCount", &report.succeeded.to_string()),
                            ("skippedCount", &report.skipped.to_string()),
                            ("failedCount", &report.failed.len().to_string()),
                        ],
                    ),
                };
                if report.failed.is_empty() {
                    ui::close_dialog(WINDOW, w, cx);
                    Toast::success(message).push(w, cx);
                    return;
                }
                self.report = Some(report.clone());
                self.error = Some(message);
                self.cancel.focus(w, cx);
            }
        }
        cx.notify();
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.locked.get();
        let close = Button::new("central-cancel", t(keys::common::cancel))
            .track_focus(&self.cancel)
            .disabled(busy)
            .on_click(|_, w, cx| ui::close_dialog(WINDOW, w, cx));
        let confirm = match &self.form {
            Form::RemovePlatform => Button::new(
                "remove-platform",
                count(
                    keys::platform::batchDeleteConfirm,
                    self.source.as_ref().map_or(0, |s| s.batch.rows().len()),
                ),
            )
            .destructive()
            .disabled(self.report.is_some())
            .on_click(cx.listener(|this, _, _, cx| this.submit(Change::RemovePlatform, cx))),
            Form::Delete(_, preview) => Button::new("delete", t(c::confirmBatchDelete))
                .destructive()
                .disabled(
                    preview.as_ref().is_none_or(|p| p.previews.is_empty()) || self.report.is_some(),
                )
                .on_click(cx.listener(|this, _, _, cx| this.delete(false, cx))),
            Form::Uninstall(plan) => {
                Button::new("uninstall", count(c::confirmBatchUninstall, plan.count()))
                    .destructive()
                    .disabled(plan.count() == 0 || self.report.is_some())
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Form::Uninstall(plan) = &this.form {
                            this.submit(Change::Uninstall(plan.clone()), cx)
                        }
                    }))
            }
            Form::Install(form) => {
                let selected = form.selected().count();
                Button::new(
                    "install",
                    t_with(
                        c::batchInstallConfirm,
                        &[
                            ("skillCount", &self.ids().len().to_string()),
                            ("platformCount", &selected.to_string()),
                        ],
                    ),
                )
                .primary()
                .disabled(selected == 0)
                .on_click(cx.listener(|this, _, _, cx| this.install(cx)))
            }
        };
        line()
            .justify_end()
            .flex_wrap()
            .child(close)
            .children(self.force_button(cx))
            .child(
                div()
                    .debug_selector(|| "central-confirm".into())
                    .child(confirm.loading(busy)),
            )
    }
}

impl Manage {
    fn removal_row(&self, i: usize, cx: &App) -> Div {
        let source = self.source.as_ref().expect("platform operation");
        let row = &source.batch.rows()[i];
        div()
            .debug_selector(move || format!("platform-removal-{i}"))
            .min_w_0()
            .flex()
            .flex_col()
            .child(div().truncate().child(row.name.clone()))
            .child(ui::with_tooltip(
                ("platform-path", i),
                row.dir_path.clone().into(),
                note(row.dir_path.clone(), cx).truncate(),
            ))
    }
}

impl Render for Manage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut content = match &self.form {
            Form::RemovePlatform => {
                let source = self.source.as_ref().expect("platform operation");
                let rows = source.batch.rows();
                stack()
                    .child(t_with(
                        keys::platform::batchDeleteDialogDesc,
                        &[
                            ("count", &rows.len().to_string()),
                            ("platform", &source.label),
                        ],
                    ))
                    .child(note(t(keys::platform::batchDeleteDialogWarning), cx))
                    .child(
                        div().h(size::LIST_ROW * rows.len().min(5) as f32).child(
                            ui::virtual_list(
                                cx.entity(),
                                "platform-removals",
                                self.removal_sizes.sizes(rows.len()),
                                |dialog, range, _, cx| {
                                    range.map(|i| dialog.removal_row(i, cx)).collect()
                                },
                            )
                            .track_scroll(&self.removal_scroll)
                            .size_full(),
                        ),
                    )
            }
            Form::Install(form) => self.render_install(form, cx),
            Form::Delete(form, preview) => self.render_delete(form, preview.as_ref(), cx),
            Form::Uninstall(plan) => self.render_uninstall(plan, cx),
        };
        if let Some(error) = self.error.clone() {
            content = content.child(div().text_color(theme::tokens(cx).danger).child(error));
        }
        if let Some(report) = &self.report {
            for (skill, agent, e) in report.failed.iter().take(10) {
                let skill = self
                    .source
                    .as_ref()
                    .filter(|s| s.remove)
                    .and_then(|s| s.batch.rows().iter().find(|r| r.row_id == *skill))
                    .map_or(skill, |r| &r.id);
                content = content.child(note(
                    format!("{skill}  {agent}  {}", i18n::format_backend_error(e)),
                    cx,
                ));
            }
        }
        stack()
            .child(
                div()
                    .id("central-choices")
                    .overflow_y_scroll()
                    .max_h(window.viewport_size().height - size::PAGE_HEADER * 3.0 - spacing::XXL)
                    .child(content),
            )
            .child(self.footer(cx))
    }
}
