//! One skill's figures. They take the column beside the list for as long as
//! they are open, and give the focus back to the ranked row or the recent call
//! they were opened from.

use super::*;
use skillport_core::{ipc_error::IpcResult, services::usage::aggregate::SkillUsageDetail};

/// Projects in sight where the detail has more to show than room.
const MIN_PROJECTS: usize = 3;

/// A figure and what it is.
fn fact(id: &'static str, label: SharedString, value: SharedString, cx: &App) -> Stateful<Div> {
    row()
        .id(id)
        .debug_selector(move || id.into())
        .role(Role::Label)
        .aria_value(format!("{label} {value}"))
        .flex_wrap()
        .justify_between()
        .child(muted(label, cx))
        .child(div().text_role(TextRole::Meta).max_w_full().child(value))
}

impl Page {
    /// `recent` is the call it was opened from, `None` for a ranked row.
    pub(super) fn open_detail(
        &mut self,
        skill: String,
        recent: Option<u64>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.model.read(cx).detail.is_none() {
            self.detail_from = None;
        }
        if !self.split() {
            // Above the tabs, where a page that is scrolled down would leave
            // it out of sight.
            let at = self.page_scroll.offset();
            self.detail_from.get_or_insert(at);
            self.page_scroll.set_offset(Default::default());
        }
        self.recent_origin = recent;
        self.projects = VirtualListScrollHandle::new();
        self.model.update(cx, |m, cx| m.detail(skill, cx));
        self.close.focus(w, cx);
    }

    fn close_detail(&mut self, skill: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.close_detail(cx));
        let split = self.split();
        if let Some(at) = self.detail_from.take().filter(|_| !split) {
            self.page_scroll.set_offset(at);
        }
        let recent = self.recent_origin.take();
        if let Some(call) = recent.and_then(|key| self.recent_focus.get(&key)) {
            call.focus(w, cx);
        } else if self.tab == Tab::Unused {
            self.unused.focus.focus(w, cx);
        } else {
            self.focus_ranked(skill, w, cx);
        }
    }

    /// The card of the open detail; `None` for `data` while it is being read.
    /// In the column it is as tall as that and scrolls inside, so that the list
    /// next to it keeps its height.
    pub(super) fn details(
        &self,
        skill: &str,
        data: Option<&IpcResult<Arc<SkillUsageDetail>>>,
        cx: &Context<Self>,
    ) -> Div {
        let name = skill.to_owned();
        let close = IconButton::new("usage-detail-close", IconName::Close, t(k::closeDetail))
            .track_focus(&self.close)
            .on_click(cx.listener(move |p, _, w, cx| p.close_detail(&name, w, cx)));
        let open = data
            .and_then(|data| data.as_ref().ok()?.resolved_skill_id.as_deref())
            .map(|id| self.open_button(id, skill, "detail-open".into(), cx));
        let title = row()
            .child(div().flex_1().child(heading(t(k::panels::detail))))
            .children(open)
            .child(div().debug_selector(|| "usage-close".into()).child(close));
        let skill = SharedString::from(skill.to_owned());
        let name = spoken("usage-detail-skill", Role::Label, skill.clone()).truncate();
        let name = ui::with_tooltip("usage-detail-tip", skill.clone(), name).flex_shrink_0();

        let width = self.aside_w() - card_edges();
        let body = stack().gap(spacing::MD);
        let body = match data {
            None => body.child(Skeleton::new(chart::compact_height(width))),
            Some(Err(e)) => body.child(
                spoken("usage-detail-failed", Role::Alert, format_backend_error(e))
                    .text_color(theme::tokens(cx).danger),
            ),
            Some(Ok(data)) => self.figures_of(data, width, body, cx),
        };
        let panel = card(cx)
            .debug_selector(|| "usage-detail".into())
            .child(title)
            .child(name);
        if !self.split() {
            return panel.child(body);
        }
        let scroll = div()
            // Another skill's figures start at their beginning.
            .id(SharedString::from(format!("usage-detail-{skill}")))
            .debug_selector(|| "usage-detail-body".into())
            .absolute()
            .size_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .child(body.min_h_full().flex_shrink_0());
        panel
            .flex_1()
            .child(div().relative().flex_1().child(scroll))
    }

    fn figures_of(
        &self,
        d: &SkillUsageDetail,
        width: Pixels,
        body: Div,
        cx: &Context<Self>,
    ) -> Div {
        let calls = format!(
            "{} {} · {} {}",
            view::grouped(d.count),
            t(k::callsShort),
            view::grouped(d.sessions),
            t(k::sessionsShort)
        );
        let estimate = d.static_token_estimate.map_or_else(
            || t(k::unavailable),
            |n| t_with(k::tokenEstimate, &[("count", &view::grouped(n))]),
        );
        let note = d.static_token_estimate.map(|_| {
            spoken(
                "usage-detail-note",
                Role::Label,
                t(k::staticEstimateTooltip),
            )
            .text_role(TextRole::Meta)
            .text_color(theme::tokens(cx).muted)
        });
        let facts = stack()
            .gap(spacing::XS)
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .child(status(d.match_status, cx))
                    .child(
                        spoken("usage-detail-calls", Role::Label, calls.into())
                            .text_role(TextRole::Meta),
                    ),
            )
            .child(fact(
                "usage-detail-first",
                t(k::detail::firstUsed),
                time(d.first_used_ms).into(),
                cx,
            ))
            .child(fact(
                "usage-detail-last",
                t(k::detail::lastUsed),
                time(d.last_used_ms).into(),
                cx,
            ))
            .child(fact(
                "usage-detail-estimate",
                t(k::detail::staticEstimate),
                estimate,
                cx,
            ))
            .children(note);
        let activity = stack()
            .child(heading(t(k::detail::activity)))
            .child(self.compact.draw(true, width, cx));
        body.debug_selector(|| "usage-detail-ready".into())
            .child(facts.flex_shrink_0())
            .child(activity.flex_shrink_0())
            .child(self.projects_of(d, cx))
    }

    fn projects_of(&self, d: &SkillUsageDetail, cx: &Context<Self>) -> Div {
        let projects = stack().flex_1().child(heading(t(k::detail::projects)));
        let count = d.by_project.len();
        if count == 0 {
            return projects;
        }
        let h = size::LIST_ROW;
        let list = ui::virtual_list(
            cx.entity(),
            "usage-projects",
            ui::FixedRows::new(h).sizes(count),
            move |p, range, _, cx| {
                let Some((_, Some(Ok(data)))) = &p.model.read(cx).detail else {
                    return vec![];
                };
                data.by_project[range.clone()]
                    .iter()
                    .zip(range)
                    .map(|(item, i)| {
                        row()
                            .debug_selector(move || format!("usage-project-{i}"))
                            .h(h)
                            .child(
                                div()
                                    .truncate()
                                    .flex_1()
                                    .child(view::project_name(&item.project).to_owned()),
                            )
                            .child(muted(
                                format!(
                                    "{} {} · {} {}",
                                    view::grouped(item.count),
                                    t(k::callsShort),
                                    view::grouped(item.sessions),
                                    t(k::sessionsShort)
                                ),
                                cx,
                            ))
                    })
                    .collect()
            },
        )
        .track_scroll(&self.projects);
        projects.child(
            div()
                .debug_selector(|| "usage-projects".into())
                .relative()
                .flex_1()
                .min_h(h * count.min(MIN_PROJECTS) as f32)
                .child(cover(list)),
        )
    }
}
