//! One skill's figures. It opens above the tabs, from a ranked row or a recent
//! call, and gives the focus back to it.

use super::*;
use skillport_core::{ipc_error::IpcResult, services::usage::aggregate::SkillUsageDetail};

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
            self.detail_from = self.page_scroll.offset();
        }
        // A page that is scrolled down would open it out of sight.
        self.page_scroll.set_offset(Default::default());
        self.recent_origin = recent;
        self.model.update(cx, |m, cx| m.detail(skill, cx));
        self.close.focus(w, cx);
    }

    fn close_detail(&mut self, skill: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.close_detail(cx));
        self.page_scroll.set_offset(self.detail_from);
        let recent = self.recent_origin.take();
        if let Some(call) = recent.and_then(|key| self.recent_focus.get(&key)) {
            call.focus(w, cx);
        } else if self.tab == Tab::Unused {
            self.unused.focus.focus(w, cx);
        } else {
            self.focus_ranked(skill, w, cx);
        }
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
            .on_click(cx.listener(move |p, _, w, cx| p.close_detail(&name, w, cx)));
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

    fn breakdown(&self, d: &SkillUsageDetail, cx: &Context<Self>) -> Div {
        let metric = d
            .static_token_estimate
            .map(|n| n.to_string())
            .unwrap_or_else(|| "—".into());
        let mut info = row().flex_1().flex_wrap().child(muted(
            format!("{} · {}", t(k::detail::staticEstimate), metric),
            cx,
        ));
        if let Some(id) = &d.resolved_skill_id {
            info = info.child(self.open_button(id, &d.skill, "detail-open".into(), cx))
        }
        let mut projects = stack()
            .flex_1()
            .child(info)
            .child(heading(t(k::detail::projects)));
        let n = d.by_project.len();
        if n > 0 {
            let h = size::LIST_ROW;
            let list = ui::virtual_list(
                cx.entity(),
                "usage-projects",
                ui::FixedRows::new(h).sizes(n),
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
                                        item.count,
                                        t(k::callsShort),
                                        item.sessions,
                                        t(k::sessionsShort)
                                    ),
                                    cx,
                                ))
                        })
                        .collect()
                },
            )
            .size_full();
            projects = projects.child(
                div()
                    .debug_selector(|| "usage-projects".into())
                    .h(h * n.min(3) as f32)
                    .child(list),
            )
        }
        let activity = stack()
            .child(heading(t(k::detail::activity)))
            .child(self.compact.draw(true, cx));
        if self.width >= size::DETAIL_SPLIT {
            row().gap(spacing::XL).child(activity).child(projects)
        } else {
            stack().child(activity).child(projects)
        }
    }
}
