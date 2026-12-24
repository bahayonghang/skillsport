//! The header of a project. Its commands move into “More” when it is narrow;
//! installing from Central always stays.
use super::*;
use crate::i18n::{keys::central as c, t_count};
use crate::ui::{ButtonVariant, Glyph, Menu, MenuItem};
use gpui::Pixels;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tier {
    Full,
    /// Only the filter toggle, installing and “More”.
    Overflow,
    /// The same with installing as an icon.
    Compact,
}

fn tier(available: Option<Pixels>, full: Pixels, overflow: Pixels) -> Tier {
    match available {
        Some(width) if overflow > width => Tier::Compact,
        Some(width) if full > width => Tier::Overflow,
        _ => Tier::Full,
    }
}

impl Page {
    pub(super) fn header(
        &self,
        project: &ProjectDto,
        open: bool,
        cx: &Context<Self>,
    ) -> PageHeader {
        let mut header = PageHeader::new("project-name", project.name.clone());
        let path = native(&project.path);
        header = match &self.board {
            Some(board) => {
                let skills = t_count(k::headerSkills, board.layout().installed.len(), &[]);
                let locations = t_count(k::headerLocations, board.location_count(), &[]);
                header
                    .stacked_subtitle(format!("{skills} · {locations}"))
                    .path(path)
            }
            None => header.stacked_subtitle(path),
        };
        let model = self.deps.model.read(cx);
        let scanning = model.is_scanning(&project.id);
        let locked = model.writing(&project.id) || scanning;
        let cannot_install = locked || self.board.is_none();
        let presentation = self.list.read(cx).presentation();
        let install = t(k::installFromCentral);
        let views = [t(keys::skillCard::list), t(keys::skillCard::grid)];
        let menu = self.menu_items(project, locked, model.writing(&project.id), cx);
        let folded = self.folded_items(presentation, locked, cx);
        let panel = self.facet_panel.clone();
        let list = self.list.clone();
        let page = cx.weak_entity();

        header.responsive_actions(move |available, window, cx| {
            let text = |text: &SharedString| PageHeader::measure_text_width(text, window, cx);
            let icon = size::CONTROL_H;
            let button = spacing::MD * 2.0 + spacing::XS + text(&install);
            let switch = spacing::XS * 4.0 + spacing::MD * 4.0 + text(&views[0]) + text(&views[1]);
            let full = icon * 4.0 + switch + button + spacing::SM * 5.0;
            let tier = tier(available, full, icon * 2.0 + button + spacing::SM * 2.0);

            let toggle = if open {
                (IconName::PanelLeftClose, c::v2::sidebarCollapse)
            } else {
                (IconName::PanelLeftOpen, c::v2::sidebarExpand)
            };
            let facets = tagged(
                "project-facets-toggle",
                IconButton::new("project-toggle", toggle.0, t(toggle.1))
                    .expanded(open)
                    .on_click(move |_, window, cx| {
                        panel.update(cx, |panel, cx| panel.toggle_open(window, cx))
                    }),
            );
            let act = {
                let page = page.clone();
                move |act: fn(&mut Page, &mut Window, &mut Context<Page>)| {
                    let page = page.clone();
                    move |_: &gpui::ClickEvent, w: &mut Window, cx: &mut App| {
                        page.update(cx, |page, cx| act(page, w, cx)).ok();
                    }
                }
            };
            let install = tagged(
                "project-install",
                if tier == Tier::Compact {
                    PageHeader::glyph_icon_button("install", Glyph::Download, install)
                        .variant(ButtonVariant::Primary)
                        .disabled(cannot_install)
                        .on_click(act(Page::install))
                        .into_any_element()
                } else {
                    Button::new("install", install)
                        .primary()
                        .disabled(cannot_install)
                        .on_click(act(Page::install))
                        .into_any_element()
                },
            );
            let mut items = menu;
            if tier != Tier::Full {
                items.splice(0..0, folded);
            }
            let label = t(keys::shell::moreActions);
            let more = tagged(
                "project-more",
                Menu::new(
                    "project-more",
                    IconButton::new("project-more-trigger", IconName::Ellipsis, label.clone()),
                    items,
                )
                .label(label),
            );
            if tier != Tier::Full {
                return vec![facets, install, more];
            }
            let back = tagged(
                "project-back",
                IconButton::new("back", IconName::ArrowLeft, t(k::title))
                    .on_click(act(|page, _, cx| page.go(Route::Projects, cx))),
            );
            let view = tagged(
                "project-presentation",
                presentation_toggle("project-presentation", presentation, move |mode, _, cx| {
                    list.update(cx, |l, cx| l.set_presentation(mode, cx))
                }),
            );
            let scan = if scanning { k::scanning } else { k::rescan };
            let rescan = tagged(
                "project-rescan",
                IconButton::new("rescan", IconName::RefreshCw, t(scan))
                    .disabled(locked)
                    .on_click(act(Page::rescan)),
            );
            vec![back, facets, view, rescan, install, more]
        })
    }

    fn rescan(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = &self.id {
            self.deps.model.update(cx, |m, cx| m.rescan(id, cx));
        }
    }

    /// The header commands that “More” takes over.
    fn folded_items(
        &self,
        presentation: Presentation,
        locked: bool,
        cx: &Context<Self>,
    ) -> Vec<MenuItem> {
        let (next, label) = match presentation {
            Presentation::List => (Presentation::Grid, c::actions::switchToGrid),
            Presentation::Grid => (Presentation::List, c::actions::switchToList),
        };
        let list = self.list.clone();
        let (back, scan) = (cx.weak_entity(), cx.weak_entity());
        vec![
            MenuItem::new("back", t(k::title), move |_, cx| {
                back.update(cx, |page, cx| page.go(Route::Projects, cx))
                    .ok();
            })
            .icon(IconName::ArrowLeft),
            MenuItem::new("rescan", t(k::rescan), move |w, cx| {
                scan.update(cx, |page, cx| page.rescan(w, cx)).ok();
            })
            .icon(IconName::RefreshCw)
            .disabled(locked),
            MenuItem::new("presentation", t(label), move |_, cx| {
                list.update(cx, |list, cx| list.set_presentation(next, cx))
            }),
        ]
    }
}

fn tagged(tag: &'static str, control: impl IntoElement) -> AnyElement {
    div()
        .debug_selector(move || tag.into())
        .child(control)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{tier, Tier};
    use gpui::px;

    #[test]
    fn commands_fold_before_installing_loses_its_name() {
        let at = |width| tier(Some(px(width)), px(500.), px(220.));
        assert_eq!(tier(None, px(500.), px(220.)), Tier::Full);
        assert_eq!(at(500.), Tier::Full);
        assert_eq!(at(499.), Tier::Overflow);
        assert_eq!(at(220.), Tier::Overflow);
        assert_eq!(at(219.), Tier::Compact);
    }
}
