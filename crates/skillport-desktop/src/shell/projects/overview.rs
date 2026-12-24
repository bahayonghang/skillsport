//! The list of all projects.
use super::*;
use crate::views::project_order::{sort_projects, ProjectSort};

impl Page {
    /// Sort and filter the projects off the UI thread.
    pub(super) fn list_projects(&mut self, debounce: bool, cx: &mut Context<Self>) {
        let projects = self.deps.model.read(cx).projects().to_vec();
        let q = self.search.read(cx).value().trim().to_lowercase();
        let timer = debounce.then(|| cx.background_executor().timer(SEARCH_DEBOUNCE));
        let work = cx.background_spawn(async move {
            if let Some(t) = timer {
                t.await;
            }
            let mut rows = sort_projects(&projects, ProjectSort::Name);
            if !q.is_empty() {
                rows.retain(|p| {
                    p.name.to_lowercase().contains(&q) || p.path.to_lowercase().contains(&q)
                });
            }
            rows
        });
        self.task = Some(cx.spawn(async move |this, cx| {
            let rows = work.await;
            this.update(cx, |p, cx| {
                p.rows = rows;
                if debounce {
                    p.scroll = ui::VirtualListScrollHandle::new();
                }
                p.task = None;
                cx.notify();
            })
            .ok();
        }));
    }

    fn project_row(&self, index: usize, cx: &Context<Self>) -> AnyElement {
        let p = &self.rows[index];
        let m = self.deps.model.read(cx);
        let scanning = m.is_scanning(&p.id);
        let id = p.id.clone();
        let pin = id.clone();
        let pinned = p.pinned;
        let count = if scanning {
            t(k::scanning)
        } else {
            t_with(
                k::platformSkillCount,
                &[("count", &p.skill_count.to_string())],
            )
        };
        let open = format!("projects-open-{id}");
        let toggle = format!("projects-pin-{pin}");
        row()
            .w_full()
            .h(size::LIST_ROW)
            .px(spacing::LG)
            .border_b_1()
            .border_color(theme::tokens(cx).divider)
            .child(
                div()
                    .debug_selector(move || open.clone())
                    .w(size::MENU_MIN_W)
                    .min_w_0()
                    .child(
                        Button::new(("open-project", index), p.name.clone())
                            .icon(IconName::Folder)
                            .full_width()
                            .ghost()
                            .on_click(cx.listener(move |page, _, _, cx| {
                                page.go(Route::Project(id.clone().into()), cx)
                            })),
                    ),
            )
            .child(div().flex_1().min_w_0().child(ui::with_tooltip(
                ("project-path", index),
                native(&p.path).into(),
                meta(native(&p.path), cx),
            )))
            .child(meta(count, cx).flex_shrink_0())
            .child(
                div()
                    .debug_selector(move || toggle.clone())
                    .w(size::LIST_ROW * 2.)
                    .child(
                        Button::new(
                            ("pin", index),
                            t(if pinned { k::menuUnpin } else { k::menuPin }),
                        )
                        .ghost()
                        .disabled(m.pinning(&pin))
                        .full_width()
                        .on_click(cx.listener(move |page, _, _, cx| {
                            page.deps
                                .model
                                .update(cx, |m, cx| m.set_pinned(&pin, !pinned, cx))
                        })),
                    ),
            )
            .into_any_element()
    }
    pub(super) fn overview(&mut self, cx: &Context<Self>) -> Div {
        let mut header = PageHeader::new("projects-title", t(k::title)).subtitle(t_with(
            k::foundSummary,
            &[("count", &self.rows.len().to_string())],
        ));
        if !self.deps.model.read(cx).projects().is_empty() {
            header = header.action(self.add_button(cx));
        }
        let root = div().size_full().flex().flex_col().child(header);
        let model = self.deps.model.read(cx);
        if model.projects().is_empty() {
            return root.child(
                EmptyState::new("projects-empty", t(k::emptyTitle))
                    .description(t(k::emptyHint))
                    .action(self.add_button(cx)),
            );
        }
        let root = root.child(row().px(spacing::PAGE).py(spacing::SM).child(
            div().w(size::DETAIL_ASIDE).child(
                ui::search_input("projects-query", &self.search).label(t(k::searchPlaceholder)),
            ),
        ));
        if self.rows.is_empty() {
            if self.task.is_some() {
                return root.child(ui::skeleton_rows("projects-search", 3, size::LIST_ROW));
            }
            return root.child(
                EmptyState::new(
                    "projects-no-results",
                    t_with(k::noMatch, &[("query", &self.search.read(cx).value())]),
                )
                .action(Button::new("clear", t(k::clearSearch)).on_click(
                    cx.listener(|p, _, w, cx| p.search.update(cx, |s, cx| s.set_value("", w, cx))),
                )),
            );
        }
        root.child(
            div().flex_1().min_h_0().child(
                ui::virtual_list(
                    cx.entity(),
                    "projects-list",
                    self.sizes.sizes(self.rows.len()),
                    |p, range, _, cx| range.map(|i| p.project_row(i, cx)).collect(),
                )
                .track_scroll(&self.scroll)
                .size_full(),
            ),
        )
    }
}
