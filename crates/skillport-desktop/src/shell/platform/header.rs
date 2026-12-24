//! The page header: no primary action, and the controls fold by measured width.

use super::*;
use crate::ui::skill_card::{presentation_toggle, Presentation};
use crate::ui::{Glyph, Icon};
use gpui::Pixels;

/// How far the header has folded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tier {
    /// Every control, with `Clean up` as text.
    Full,
    /// `Clean up` as an icon.
    Icons,
    /// The facet toggle and one menu with everything else.
    Overflow,
}

fn tier(available: Pixels, full: Pixels, icons: Pixels) -> Tier {
    if full <= available {
        Tier::Full
    } else if icons <= available {
        Tier::Icons
    } else {
        Tier::Overflow
    }
}

impl PlatformPage {
    pub(super) fn refresh(&self, cx: &mut Context<Self>) {
        let target = self.catalog.read(cx).target.clone();
        self.deps
            .platforms
            .update(cx, |m, cx| m.rescan_for(Some(target), cx));
    }

    pub(super) fn header(&self, open: bool, cx: &Context<Self>) -> PageHeader {
        let subtitle = if self.id.as_ref() == UNIVERSAL_TARGET_ID {
            format!(
                "{} · {}",
                t(keys::platformTargets::universalScope),
                self.agent.global_skills_dir
            )
        } else {
            self.agent.global_skills_dir.clone()
        };
        let busy = self.busy(cx);
        let scanning = self.catalog.read(cx).scanning.is_some();
        let cleanup = self.cleanup_items(cx);
        let presentation = self.list.read(cx).presentation();
        let list = self.list.clone();
        let facet_panel = self.deps.facet_panel.clone();
        let page = cx.weak_entity();
        PageHeader::new("platform-header", self.title())
            .subtitle(subtitle)
            .responsive_actions(move |available, window, cx| {
                let label = t(p::cleanup);
                let text = |text: &SharedString| PageHeader::measure_text_width(text, window, cx);
                let views = [t(keys::skillCard::list), t(keys::skillCard::grid)];
                let icons = size::CONTROL_H * 3.0
                    + spacing::XS * 4.0
                    + spacing::MD * 4.0
                    + views.iter().map(text).fold(Pixels::ZERO, |a, b| a + b)
                    + spacing::SM * 3.0;
                let cleanup_w =
                    (spacing::MD + size::ICON + spacing::SM) * 2.0 + spacing::XS + text(&label);
                let full = icons - size::CONTROL_H + cleanup_w;
                let tier = available.map_or(Tier::Full, |width| tier(width, full, icons));

                let (glyph, toggle) = if open {
                    (IconName::PanelLeftClose, keys::central::v2::sidebarCollapse)
                } else {
                    (IconName::PanelLeftOpen, keys::central::v2::sidebarExpand)
                };
                let facets = tagged(
                    "platform-facets-toggle",
                    IconButton::new("platform-facets-toggle", glyph, t(toggle))
                        .expanded(open)
                        .on_click(move |_, window, cx| {
                            facet_panel.update(cx, |panel, cx| panel.toggle_open(window, cx))
                        }),
                );
                if tier == Tier::Overflow {
                    let mut items = vec![view_item(presentation, list)];
                    items.extend(cleanup);
                    items.push(
                        MenuItem::new(
                            "overflow-refresh",
                            t(keys::common::refresh),
                            move |_, cx| {
                                page.update(cx, |page, cx| page.refresh(cx)).ok();
                            },
                        )
                        .icon(IconName::RefreshCw)
                        .disabled(busy),
                    );
                    let label = t(keys::central::toolbarMore);
                    let trigger =
                        IconButton::new("platform-more-trigger", IconName::Ellipsis, label.clone())
                            .loading(scanning);
                    let more = Menu::new("platform-more", trigger, items).label(label);
                    return vec![facets, tagged("platform-more", more)];
                }

                let view = presentation_toggle(
                    "platform-presentation",
                    presentation,
                    move |choice, _, cx| {
                        list.update(cx, |list, cx| list.set_presentation(choice, cx))
                    },
                );
                let refresh = IconButton::new(
                    "platform-refresh",
                    IconName::RefreshCw,
                    t(keys::common::refresh),
                )
                .disabled(busy)
                .on_click(move |_, _, cx| {
                    page.update(cx, |page, cx| page.refresh(cx)).ok();
                });
                vec![
                    facets,
                    tagged("platform-presentation", view),
                    tagged(
                        "platform-cleanup",
                        cleanup_menu(tier, scanning, label, cleanup),
                    ),
                    tagged("platform-refresh", refresh),
                ]
            })
    }
}

fn tagged(tag: &'static str, control: impl IntoElement) -> AnyElement {
    div()
        .debug_selector(move || tag.into())
        .child(control)
        .into_any_element()
}

/// Choose the other layout.
fn view_item(current: Presentation, list: Entity<CardList<PlatformCard>>) -> MenuItem {
    use keys::central::actions as a;
    let (next, label) = match current {
        Presentation::List => (Presentation::Grid, a::switchToGrid),
        Presentation::Grid => (Presentation::List, a::switchToList),
    };
    MenuItem::new("overflow-presentation", t(label), move |_, cx| {
        list.update(cx, |list, cx| list.set_presentation(next, cx))
    })
}

fn cleanup_menu(
    tier: Tier,
    scanning: bool,
    label: SharedString,
    items: Vec<MenuItem>,
) -> AnyElement {
    const ID: &str = "platform-cleanup";
    const TRIGGER: &str = "platform-cleanup-trigger";
    if tier == Tier::Full {
        let trigger = Button::new(TRIGGER, label.clone())
            .leading(Icon::new(Glyph::BrushCleaning).size(size::ICON))
            .trailing_icon(IconName::ChevronDown)
            .loading(scanning);
        Menu::new(ID, trigger, items)
            .label(label)
            .into_any_element()
    } else if scanning {
        let trigger = IconButton::new(TRIGGER, IconName::Ellipsis, label.clone()).loading(true);
        Menu::new(ID, trigger, items)
            .label(label)
            .into_any_element()
    } else {
        let trigger = PageHeader::glyph_icon_button(TRIGGER, Glyph::BrushCleaning, label.clone());
        Menu::new(ID, trigger, items)
            .label(label)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{tier, Tier};
    use gpui::px;

    #[test]
    fn the_header_folds_when_the_next_width_no_longer_fits() {
        let at = |available| tier(px(available), px(400.), px(320.));
        assert_eq!(at(400.), Tier::Full);
        assert_eq!(at(399.), Tier::Icons);
        assert_eq!(at(320.), Tier::Icons);
        assert_eq!(at(319.), Tier::Overflow);
    }
}
