use super::*;
use skillport_core::{ipc_error::IpcResult, services::usage::aggregate::SkillUsageDetail};

impl Page {
    pub(super) fn reorder(&mut self) {
        self.rank = self
            .snapshot
            .as_ref()
            .map(|p| view::ranking(&p.overview.top_skills, self.filter, self.sort))
            .unwrap_or_default();
        self.active = 0;
        self.scroll = VirtualListScrollHandle::new();
    }

    fn move_to(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.active = i;
        self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        self.rank_focus.focus(w, cx);
        cx.notify()
    }
    fn select_rank(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = &self.snapshot else { return };
        let skill = page.overview.top_skills[self.rank[i]].skill.clone();
        self.active = i;
        self.recent_origin = None;
        self.model.update(cx, |m, cx| m.detail(skill, cx));
        self.close.focus(w, cx);
    }

    fn tab(&mut self, backwards: bool, w: &mut Window, cx: &mut Context<Self>) {
        let on_open = self.rank_open.is_focused(w);
        let Some(page) = &self.snapshot else { return };
        let can_open = |i: usize| {
            page.overview.top_skills[self.rank[i]]
                .resolved_skill_id
                .is_some()
        };
        if self.rank.is_empty() {
            if backwards {
                w.focus_prev(cx)
            } else {
                w.focus_next(cx)
            }
            return;
        }
        let (index, open) = match (backwards, on_open) {
            (true, true) => (self.active, false),
            (true, false) if self.active > 0 => (self.active - 1, can_open(self.active - 1)),
            (false, false) if can_open(self.active) => (self.active, true),
            (false, _) if self.active + 1 < self.rank.len() => (self.active + 1, false),
            _ => {
                if backwards {
                    w.focus_prev(cx)
                } else {
                    w.focus_next(cx)
                }
                return;
            }
        };
        cx.stop_propagation();
        self.move_to(index, w, cx);
        if open {
            self.rank_open.focus(w, cx)
        }
    }
    fn rank_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.rank.is_empty()
            || event.keystroke.modifiers.modified()
            || self.rank_open.is_focused(w)
        {
            return;
        }
        let last = self.rank.len() - 1;
        let next = match event.keystroke.key.as_str() {
            "up" => self.active.saturating_sub(1),
            "down" => (self.active + 1).min(last),
            "home" => 0,
            "end" => last,
            "enter" | "space" => {
                cx.stop_propagation();
                self.select_rank(self.active, w, cx);
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        self.move_to(next, w, cx)
    }

    pub(super) fn table(&mut self, page: &UsagePageSnapshot, cx: &Context<Self>) -> Div {
        let total = page.overview.top_skills.len();
        let count = self.rank.len();
        let tally = if self.filter == Filter::All {
            t_count(k::rankingCount, count, &[])
        } else {
            t_count(k::rankingFiltered, count, &[("total", &total.to_string())])
        };
        let caption = row()
            .flex_wrap()
            .child(heading(t(k::panels::topSkills)))
            .child(muted(tally, cx));
        let view = cx.entity();
        let filters = Segmented::new("usage-matches", t(k::matchFilter::label))
            .items([
                t(k::matchFilter::all),
                t(k::matchFilter::installed),
                t(k::matchFilter::unlinked),
            ])
            .selected(self.filter as usize)
            .on_change(move |i, _, cx| {
                view.update(cx, |p, cx| {
                    p.filter = [Filter::All, Filter::Installed, Filter::Unlinked][i];
                    p.reorder();
                    cx.notify()
                })
            });
        let view = cx.entity();
        let sort = Segmented::new("usage-sort", t(k::sort::label))
            .items([t(k::sort::count), t(k::sort::recent), t(k::sort::name)])
            .selected(self.sort as usize)
            .on_change(move |i, _, cx| {
                view.update(cx, |p, cx| {
                    p.sort = [Sort::Count, Sort::Recent, Sort::Name][i];
                    p.reorder();
                    cx.notify()
                })
            });
        let mut panel = card(cx)
            .debug_selector(move || format!("usage-size-{count}"))
            .child(caption)
            .child(row().flex_wrap().child(filters).child(sort));
        let mut group = div()
            .id("usage-ranking")
            .debug_selector(|| "usage-ranking".into())
            .role(Role::List)
            .aria_label(t(k::panels::topSkills))
            .track_focus(&self.rank_focus)
            .key_context(RANKING)
            .on_action(cx.listener(|p, _: &NextTab, w, cx| p.tab(false, w, cx)))
            .on_action(cx.listener(|p, _: &PrevTab, w, cx| p.tab(true, w, cx)))
            .on_key_down(cx.listener(Self::rank_key));
        if count == 0 {
            let (title, hint) = if total == 0 {
                (k::empty::title, k::empty::noData)
            } else {
                (k::empty::filteredTitle, k::empty::filteredHint)
            };
            return panel
                .child(group.child(stack().child(heading(t(title))).child(muted(t(hint), cx))));
        }
        let h = (TextRole::Body.scaled_size() * 3. + spacing::LG).max(size::LIST_ROW);
        if self.fixed.height() != h {
            self.fixed = ui::FixedRows::new(h)
        }
        let list = ui::virtual_list(
            cx.entity(),
            "usage-ranking-list",
            self.fixed.sizes(count),
            move |p, range, w, cx| range.map(|i| p.rank_row(i, h, w, cx)).collect(),
        )
        .track_scroll(&self.scroll);
        group = group.h(h * count.min(7) as f32).child(list);
        panel = panel.child(group);
        panel
    }

    fn rank_row(&self, i: usize, h: Pixels, w: &Window, cx: &Context<Self>) -> Div {
        let page = self.snapshot.as_ref().unwrap();
        let r = &page.overview.top_skills[self.rank[i]];
        let tokens = theme::tokens(cx);
        let estimate = r
            .static_token_estimate
            .map(|v| v.to_string())
            .unwrap_or_else(|| "—".into());
        let label = format!(
            "{} {} · {} {} · {} {} · {} {}",
            r.projects,
            t(k::projectsShort),
            r.sessions,
            t(k::sessionsShort),
            t(k::columns::estimate),
            estimate,
            t(k::columns::lastUsed),
            time(r.last_used_ms)
        );
        let tip = r
            .static_byte_count
            .map(|n| t_with(k::staticEstimateTooltip, &[("bytes", &n.to_string())]))
            .unwrap_or_else(|| t(k::staticEstimateUnavailable));
        let text = stack()
            .gap_0()
            .flex_1()
            .child(
                row()
                    .child(div().flex_1().truncate().child(r.skill.clone()))
                    .child(status(r.match_status, cx)),
            )
            .child(muted(label, cx).truncate());
        let mut root = row()
            .id(("usage-rank", i))
            .debug_selector(move || format!("usage-rank-{i}"))
            .role(Role::Button)
            .aria_label(format!("{} {} {}", r.skill, r.count, t(k::callsShort)))
            .h(h)
            .w_full()
            .px(spacing::SM)
            .rounded(radius::CONTROL)
            .cursor_pointer()
            .hover(move |s| s.bg(tokens.hover))
            .child(muted((i + 1).to_string(), cx).w(size::CONTROL_H))
            .child(text)
            .child(
                row()
                    .justify_end()
                    .w(spacing::XXL * 2.)
                    .child(div().text_role(TextRole::Title).child(r.count.to_string()))
                    .child(muted(t(k::callsShort), cx)),
            )
            .on_click(cx.listener(move |p, _, w, cx| p.select_rank(i, w, cx)));
        if self.active == i && self.rank_focus.is_focused(w) {
            root = root.shadow(ui::ring(tokens.accent))
        }
        let mut line = row()
            .debug_selector(move || format!("usage-rank-line-{i}"))
            .h(h)
            .border_b_1()
            .border_color(tokens.divider)
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .child(ui::with_tooltip(("usage-tip", i), tip, root)),
            );
        if let Some(id) = r.resolved_skill_id.as_deref() {
            let key = SkillKey::central(id);
            let button = IconButton::new(
                ("usage-open-rank", i),
                IconName::ArrowRight,
                t_with(k::openSkillNamed, &[("skill", &r.skill)]),
            )
            .tab_stop(false)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(key.clone())));
            let button = if self.active == i {
                button.track_focus(&self.rank_open)
            } else {
                button
            };
            line = line.child(
                div()
                    .debug_selector(move || format!("usage-open-{i}"))
                    .child(button),
            )
        } else {
            line = line.child(div().w(size::CONTROL_H))
        }
        line
    }
    pub(super) fn details(
        &self,
        skill: &str,
        data: Option<&IpcResult<Arc<SkillUsageDetail>>>,
        cx: &Context<Self>,
    ) -> Div {
        let name = skill.to_owned();
        let close = IconButton::new("usage-detail-close", IconName::Close, t(k::closeDetail))
            .track_focus(&self.close)
            .on_click(cx.listener(move |p, _, w, cx| {
                p.model.update(cx, |m, cx| m.close_detail(cx));
                if let Some(handle) = p
                    .recent_origin
                    .take()
                    .and_then(|key| p.recent_focus.get(&key))
                {
                    handle.focus(w, cx);
                    return;
                }
                let i = p.snapshot.as_ref().and_then(|page| {
                    p.rank
                        .iter()
                        .position(|&i| page.overview.top_skills[i].skill == name)
                });
                if let Some(i) = i {
                    p.move_to(i, w, cx)
                } else {
                    p.rank_focus.focus(w, cx)
                }
            }));
        let title = row()
            .child(heading(t(k::panels::detail)))
            .child(div().flex_1().truncate().child(skill.to_owned()))
            .child(div().debug_selector(|| "usage-close".into()).child(close));
        let body = card(cx).child(title);
        match data {
            None => body.child(Skeleton::new(size::ACTIVITY_PLOT_H)),
            Some(Err(e)) => body.child(
                div()
                    .text_color(theme::tokens(cx).danger)
                    .child(format_backend_error(e)),
            ),
            Some(Ok(d)) => body
                .child(self.breakdown(d, cx))
                .debug_selector(|| "usage-detail-ready".into())
                .child(
                    row()
                        .flex_wrap()
                        .child(status(d.match_status, cx))
                        .child(format!(
                            "{} {} · {} {}",
                            d.count,
                            t(k::callsShort),
                            d.sessions,
                            t(k::sessionsShort)
                        ))
                        .child(muted(
                            format!(
                                "{} {} · {} {}",
                                t(k::detail::firstUsed),
                                time(d.first_used_ms),
                                t(k::detail::lastUsed),
                                time(d.last_used_ms)
                            ),
                            cx,
                        )),
                ),
        }
    }
}
