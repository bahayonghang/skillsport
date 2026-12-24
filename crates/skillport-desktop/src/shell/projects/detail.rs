//! One project: the platform filter, the search and the skill cards.
use super::*;
use crate::ui::{CommandBar, FacetLeading, FacetPanel, FacetRow, FacetSectionTier, Glyph};
use crate::views::projects::{ALL, OTHER};

/// The one group of the filter panel.
const GROUPS: &[&str] = &["platforms"];

impl Page {
    pub(super) fn detail(&mut self, id: &SharedString, w: &Window, cx: &mut Context<Self>) -> Div {
        let model = self.deps.model.read(cx);
        let root = div().flex().flex_col().size_full();
        let Some(project) = model.projects().iter().find(|p| id == p.id.as_str()) else {
            return root.child(
                EmptyState::new("project-missing", t(k::noSelection)).action(
                    Button::new("back", t(k::title))
                        .icon(IconName::ArrowLeft)
                        .ghost()
                        .on_click(cx.listener(|p, _, _, cx| p.go(Route::Projects, cx))),
                ),
            );
        };
        let open = self.facet_panel.read(cx).is_open(w, cx);
        let root = root.child(self.header(project, open, cx));
        if let Some(e) = model.read_errors.get(id.as_ref()) {
            return root.child(
                EmptyState::new("project-read-error", i18n::format_backend_error(e))
                    .error(true)
                    .action(
                        Button::new("retry", t(keys::common::refresh))
                            .on_click(cx.listener(|p, _, _, cx| p.read_skills(cx))),
                    ),
            );
        }
        let Some(board) = &self.board else {
            return root.child(ui::skeleton_rows("project-loading", 5, size::LIST_ROW));
        };
        let empty = board.layout().installed.is_empty();
        let scanning = model.is_scanning(id);
        let results = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(self.command_bar(scanning, cx))
            .child(
                div()
                    .debug_selector(|| "project-results".into())
                    .flex_1()
                    .min_h_0()
                    .child(self.results(empty, scanning, cx)),
            );
        root.child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .children(open.then(|| self.facets(cx)))
                .child(results),
        )
    }

    fn command_bar(&self, scanning: bool, cx: &Context<Self>) -> impl IntoElement {
        let search = row()
            .w_full()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .debug_selector(|| "project-search".into())
                    .child(
                        ui::search_input("project-query", &self.query)
                            .label(t(keys::platform::searchPlaceholder)),
                    ),
            )
            .children(scanning.then(|| meta(t(k::scanning), cx).flex_shrink_0()));
        div()
            .flex_shrink_0()
            .border_b_1()
            .border_color(theme::tokens(cx).divider)
            .child(CommandBar::new("project-commands").leading(search))
    }

    /// The cards, or why there are none.
    fn results(&self, empty: bool, scanning: bool, cx: &Context<Self>) -> AnyElement {
        if self.task.is_some() || !self.list.read(cx).is_empty() {
            return self.list.clone().into_any_element();
        }
        if empty {
            let title = if scanning { k::scanning } else { k::noSkills };
            let state = EmptyState::new("project-empty", t(title)).description(t(k::noSkillsHint));
            return blank("project-empty", state);
        }
        let query = self.query.read(cx).value();
        if !query.trim().is_empty() {
            let title = t_with(keys::platform::noMatch, &[("query", query.trim())]);
            let state =
                EmptyState::new("project-no-match", title).action(
                    div()
                        .debug_selector(|| "project-clear-search".into())
                        .child(Button::new("clear-search", t(k::clearSearch)).on_click(
                            cx.listener(|p, _, w, cx| {
                                p.query.update(cx, |s, cx| s.set_value("", w, cx));
                                p.refresh(false, cx);
                            }),
                        )),
                );
            return blank("project-no-match", state);
        }
        let platform = self.facets.get(self.active).map(|facet| facet.name.clone());
        let platform = platform.unwrap_or_default();
        let state = EmptyState::new(
            "project-empty",
            t_with(k::noSkillsForCli, &[("cli", &platform)]),
        )
        .description(t(k::noSkillsHint))
        .action(
            Button::new("clear-filter", t(k::clearFilter))
                .on_click(cx.listener(|p, _, _, cx| p.filter(ALL.into(), cx))),
        );
        blank("project-empty", state)
    }

    fn filter(&mut self, platform: SharedString, cx: &mut Context<Self>) {
        if let Some(id) = self.id.clone() {
            self.platform.insert(id, platform);
            self.refresh(false, cx);
        }
    }

    fn facets(&self, cx: &Context<Self>) -> FacetPanel {
        let mut rows = vec![FacetPanelState::section_header(
            &self.facet_panel,
            GROUPS[0],
            t(k::platformsSection),
            FacetSectionTier::Group,
            "project-facet-section-platforms".into(),
            cx,
        )
        .into_any_element()];
        if !self.facet_panel.read(cx).is_collapsed(GROUPS[0]) {
            rows.extend(self.facets.iter().enumerate().map(|(index, facet)| {
                let id = facet.id.clone();
                let leading = match id.as_ref() {
                    ALL => FacetLeading::Glyph(Glyph::Layers),
                    OTHER => FacetLeading::Glyph(Glyph::Blocks),
                    _ => FacetLeading::Platform(id.clone()),
                };
                let tag = SharedString::from(format!("project-cli-{id}"));
                FacetRow::new(tag.clone(), facet.name.clone(), leading)
                    .automation_id(tag)
                    .count(Some(facet.count))
                    .active(index == self.active)
                    .on_click(cx.listener(move |p, _, _, cx| p.filter(id.clone(), cx)))
                    .into_any_element()
            }));
        }
        FacetPanelState::panel(
            &self.facet_panel,
            "project",
            GROUPS,
            [t(k::collapsePlatforms), t(k::expandPlatforms)],
            cx,
        )
        .section(rows)
    }
}

fn blank(tag: &'static str, state: EmptyState) -> AnyElement {
    div()
        .size_full()
        .debug_selector(move || tag.into())
        .child(state)
        .into_any_element()
}
