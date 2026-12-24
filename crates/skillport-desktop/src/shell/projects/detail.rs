//! One project: the platform filter, the search and the skill cards.
use super::*;
use crate::ui::{CommandBar, FacetLeading, FacetPanel, FacetRow, FacetSectionTier, Glyph};
use crate::views::projects::{Blank, ALL, OTHER};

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
        if self.board.is_none() {
            return root.child(ui::skeleton_rows("project-loading", 5, size::LIST_ROW));
        }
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
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(self.results(scanning, cx))
                    .children(self.bulk_dock(cx)),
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
    fn results(&self, scanning: bool, cx: &Context<Self>) -> AnyElement {
        match self.blank {
            None => self.list.clone().into_any_element(),
            Some(Blank::NoSkills) => {
                let title = if scanning { k::scanning } else { k::noSkills };
                let state = EmptyState::new("project-empty", t(title))
                    .description(t(k::groups::centralEmpty))
                    .action(
                        div()
                            .debug_selector(|| "project-open-central".into())
                            .child(
                                Button::new("open-central", t(k::groups::openCentral))
                                    .on_click(cx.listener(|p, _, _, cx| p.go(Route::Central, cx))),
                            ),
                    );
                blank("project-empty", state)
            }
            Some(Blank::NoMatch) => {
                let query = self.query.read(cx).value();
                let title = t_with(keys::platform::noMatch, &[("query", query.trim())]);
                let clear = Button::new("clear-search", t(k::clearSearch)).on_click(cx.listener(
                    |p, _, w, cx| {
                        p.query.update(cx, |s, cx| s.set_value("", w, cx));
                        p.refresh(false, cx);
                    },
                ));
                let clear = div()
                    .debug_selector(|| "project-clear-search".into())
                    .child(clear);
                let state = EmptyState::new("project-no-match", title).action(clear);
                blank("project-no-match", state)
            }
        }
    }

    pub(super) fn filter(&mut self, platform: SharedString, cx: &mut Context<Self>) {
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
