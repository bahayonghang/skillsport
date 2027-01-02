use super::*;

impl CentralPage {
    pub(in crate::shell::central) fn open_scan(
        &mut self,
        event: &crate::models::central::updates::Scanned,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.target != self.current_target || event.agent.is_empty() {
            return;
        }
        if ui::OverlayLayer::blocking(w, cx) {
            ui::Toast::info(t(u::scanBehindDialog)).push(w, cx);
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
    pub(in crate::shell::central) fn update_selected_count(&self, cx: &App) -> Option<usize> {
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
    pub(in crate::shell::central) fn confirm_updates(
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
    pub(in crate::shell::central) fn check_preview(
        &self,
        lib: &Library,
        cx: &App,
    ) -> (Opener, CheckPreview) {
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

    pub(in crate::shell::central) fn updates(
        &mut self,
        check: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
                this.result_view.invalidate_details();
                cx.notify();
            })
            .detach();
            cx.observe(&self.platforms, |_, _, cx| cx.notify()).detach();
            cx.observe_in(&self.target, w, |this, target, w, cx| {
                if target.read(cx).state().active().id != this.library.target {
                    this.session.close();
                    ui::close_dialog(retry::OVERWRITE, w, cx);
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
                    ui::close_dialog(retry::OVERWRITE, w, cx);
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
                platforms: self.platforms.clone(),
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
                retry: retry::State::default(),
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
