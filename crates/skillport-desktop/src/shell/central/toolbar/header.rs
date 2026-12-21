//! Central Skills top-right `PageHeader` ordering and measured-width
//! progressive degradation (SkillPort 2.2 UI-02).

use gpui::Pixels;

use super::super::*;
use super::{icon_menu, menu, secondary_add_menu};
use crate::ui::skill_card::presentation_toggle;
use crate::ui::{semantic_icons, ButtonVariant, Icon};

/// Measured-width progressive degradation tiers for the Central header action strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HeaderTier {
    /// Wide: all 7 controls with full labels.
    Full,
    /// Medium-narrow: short labels on Add Skill / Update Center / Check updates,
    /// More collapses to an ellipsis icon, all 7 controls stay directly visible.
    Short,
    /// Tighter: secondary buttons (Add Skill, Update Center) collapse to icons + tooltips,
    /// Check updates keeps sole Primary style with short count label.
    SecondaryIcons,
    /// Extreme narrow (e.g. 760 px with expanded sidebar): secondary controls overflow
    /// into More; keeps [Facets toggle] + [Check updates Primary short label] + [More].
    Overflow,
    /// Ultra-tight fallback (e.g. 760 px @ 150% font scale): same overflow into More,
    /// Check updates collapses to a Primary icon button with full dynamic scope tooltip.
    OverflowCompact,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct HeaderWidths {
    pub full: Pixels,
    pub short: Pixels,
    pub secondary_icons: Pixels,
    pub overflow: Pixels,
}

pub(super) fn select_header_tier(available: Pixels, widths: HeaderWidths) -> HeaderTier {
    if widths.full <= available {
        HeaderTier::Full
    } else if widths.short <= available {
        HeaderTier::Short
    } else if widths.secondary_icons <= available {
        HeaderTier::SecondaryIcons
    } else if widths.overflow <= available {
        HeaderTier::Overflow
    } else {
        HeaderTier::OverflowCompact
    }
}

impl CentralPage {
    pub(in crate::shell::central) fn header(&self, open: bool, cx: &Context<Self>) -> PageHeader {
        let mut header = PageHeader::new("central-header", t(keys::sidebar::centralSkills));
        let Some(library) = &self.library else {
            return header.action(
                div().debug_selector(|| "central-refresh".into()).child(
                    IconButton::new(
                        "central-refresh",
                        IconName::RefreshCw,
                        t(keys::common::refresh),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.command(CentralCommand::Refresh, window, cx)
                    })),
                ),
            );
        };

        let selected = self.list.read(cx).selection().len();
        let count = self.results.matches.len();
        header = if selected > 0 {
            let label = t_with(c::selectedCount, &[("count", &selected.to_string())]);
            header.stacked_subtitle(format!("{label} / {count}"))
        } else {
            header.subtitle(format!("{count} / {} · {}", library.rows.len(), t(c::path)))
        };

        let resolved = self.resolve_check_scope(library, cx);
        let check_full = resolved.label.full_text();
        let check_short = resolved.label.short_text();
        let check_disabled = resolved.check_disabled;
        let center_disabled = resolved.center_disabled;

        let toggle = if open {
            (IconName::PanelLeftClose, v::sidebarCollapse)
        } else {
            (IconName::PanelLeftOpen, v::sidebarExpand)
        };
        let add_full = t(c::addSkillLauncher::label);
        let add_short = t(c::actions::addSkillShort);
        let center_full = t(c::updateCenter::openButton);
        let center_short = t(c::actions::updateCenterShort);
        let more_label = self.more_label(cx);
        let presentation = self.view.presentation;
        let list_label = t(keys::skillCard::list);
        let grid_label = t(keys::skillCard::grid);

        let add_items = self.add_menu_items(cx);
        let more_items = self.more_items(cx);
        let overflow_items = self.overflow_menu_items(presentation, center_disabled, cx);
        let page = cx.weak_entity();
        let cards = self.list.clone();

        header.responsive_actions(move |available, window, cx| {
            let mw = |text: &SharedString| PageHeader::measure_text_width(text, window, cx);
            let icon_w = size::CONTROL_H;
            let gap = spacing::SM;
            let btn_chrome = spacing::MD * 2.0 + size::ICON + spacing::SM + spacing::XS;
            let menu_icon_chrome = btn_chrome + size::ICON + spacing::SM;
            let menu_text_chrome = spacing::MD * 2.0 + size::ICON + spacing::SM + spacing::XS;
            let presentation_w =
                spacing::XS * 4.0 + spacing::MD * 4.0 + mw(&list_label) + mw(&grid_label);
            let widths = HeaderWidths {
                full: icon_w
                    + presentation_w
                    + (menu_icon_chrome + mw(&add_full))
                    + (btn_chrome + mw(&center_full))
                    + (btn_chrome + mw(&check_full))
                    + icon_w
                    + (menu_text_chrome + mw(&more_label))
                    + gap * 6.0,
                short: icon_w
                    + presentation_w
                    + (menu_icon_chrome + mw(&add_short))
                    + (btn_chrome + mw(&center_short))
                    + (btn_chrome + mw(&check_short))
                    + icon_w
                    + icon_w
                    + gap * 6.0,
                secondary_icons: icon_w
                    + presentation_w
                    + icon_w
                    + icon_w
                    + (btn_chrome + mw(&check_short))
                    + icon_w
                    + icon_w
                    + gap * 6.0,
                overflow: icon_w + (btn_chrome + mw(&check_short)) + icon_w + gap * 2.0,
            };
            let tier =
                available.map_or(HeaderTier::Full, |avail| select_header_tier(avail, widths));

            let page_toggle = page.clone();
            let facets_toggle = div()
                .debug_selector(|| "central-facets-toggle".into())
                .child(
                    IconButton::new("central-toggle", toggle.0, t(toggle.1))
                        .expanded(open)
                        .on_click(move |_, _, cx| {
                            page_toggle
                                .update(cx, |this, cx| {
                                    this.facets_open = Some(!open);
                                    cx.notify();
                                })
                                .ok();
                        }),
                )
                .into_any_element();

            let check_cta =
                header_check_cta(tier, check_full, check_short, check_disabled, page.clone());

            if matches!(tier, HeaderTier::Overflow | HeaderTier::OverflowCompact) {
                let mut combined = more_items;
                combined.extend(overflow_items);
                let more = div()
                    .debug_selector(|| "central-more".into())
                    .child(icon_menu("central-more", more_label, combined))
                    .into_any_element();
                return vec![facets_toggle, check_cta, more];
            }

            let view_switch = div()
                .debug_selector(|| "central-presentation".into())
                .child(presentation_toggle(
                    "central-presentation",
                    presentation,
                    move |p, _, cx| cards.update(cx, |list, cx| list.set_presentation(p, cx)),
                ))
                .into_any_element();

            let add_control = header_add_control(tier, add_full, add_short, add_items);
            let center_control = header_center_control(
                tier,
                center_full,
                center_short,
                center_disabled,
                page.clone(),
            );
            let refresh = div()
                .debug_selector(|| "central-refresh".into())
                .child(
                    IconButton::new(
                        "central-refresh",
                        IconName::RefreshCw,
                        t(keys::common::refresh),
                    )
                    .on_click(move |_, window, cx| {
                        page.update(cx, |this, cx| {
                            this.command(CentralCommand::Refresh, window, cx)
                        })
                        .ok();
                    }),
                )
                .into_any_element();
            let more = div()
                .debug_selector(|| "central-more".into())
                .child(if tier == HeaderTier::Full {
                    menu("central-more", more_label, more_items).into_any_element()
                } else {
                    icon_menu("central-more", more_label, more_items).into_any_element()
                })
                .into_any_element();

            vec![
                facets_toggle,
                view_switch,
                add_control,
                center_control,
                check_cta,
                refresh,
                more,
            ]
        })
    }

    fn add_menu_items(&self, cx: &Context<Self>) -> Vec<MenuItem> {
        use c::addSkillLauncher as add;
        let intents = self.intents.clone();
        let page = cx.weak_entity();
        let local = self.target.read(cx).state().active().kind == TargetKind::Local;
        vec![
            MenuItem::new("add-github", t(add::github), move |_, cx| {
                intents.update(cx, |i, cx| i.open_launcher(cx))
            }),
            MenuItem::new("add-zip", t(add::localZip), move |w, cx| {
                page.update(cx, |p, cx| {
                    p.transfer(
                        manage::transfer::Flow::Zip(None),
                        c::localArchiveWizard::title,
                        w,
                        cx,
                    )
                })
                .ok();
            })
            .disabled(!local || self.central.read(cx).mutating())
            .detail(t(if local {
                add::localZipDesc
            } else {
                add::localZipRemoteDisabled
            })),
        ]
    }

    fn more_label(&self, cx: &Context<Self>) -> SharedString {
        let active = self
            .central
            .read(cx)
            .tasks()
            .jobs()
            .filter(|(_, j)| j.status.active())
            .count();
        if active > 0 {
            t_with(c::taskCenterRunningChip, &[("count", &active.to_string())])
        } else {
            t(c::toolbarMore)
        }
    }

    fn more_items(&self, cx: &Context<Self>) -> Vec<MenuItem> {
        let page = cx.weak_entity();
        let tasks = MenuItem::new("task-center", t(c::taskCenterMenuItem), move |w, cx| {
            page.update(cx, |this, cx| this.tasks(w, cx)).ok();
        });
        let page = cx.weak_entity();
        let location = MenuItem::new(
            "location",
            t(c::storeLocation::changeButton),
            move |w, cx| {
                page.update(cx, |p, cx| {
                    p.transfer(
                        manage::transfer::Flow::Location(None),
                        c::storeLocation::title,
                        w,
                        cx,
                    )
                })
                .ok();
            },
        )
        .disabled(
            self.target.read(cx).state().active().kind != TargetKind::Local
                || self.central.read(cx).mutating(),
        );
        let page = cx.weak_entity();
        let bundle = MenuItem::new("portability", t(c::portabilityOpen), move |w, cx| {
            page.update(cx, |p, cx| p.portability(w, cx)).ok();
        })
        .disabled(self.central.read(cx).mutating());
        let page = cx.weak_entity();
        let tags = MenuItem::new("categories", t(c::bulkBarOpenCategorize), move |w, cx| {
            page.update(cx, |p, cx| p.categorize(None, w, cx)).ok();
        });
        let page = cx.weak_entity();
        let clear = MenuItem::new("clear-library", t(c::clearAll::menuItem), move |w, cx| {
            page.update(cx, |this, cx| this.preview_clear(w, cx)).ok();
        })
        .danger(true)
        .disabled(self.central.read(cx).mutating());
        vec![tasks, location, bundle, tags, clear]
    }

    fn overflow_menu_items(
        &self,
        presentation: Presentation,
        center_disabled: bool,
        cx: &Context<Self>,
    ) -> Vec<MenuItem> {
        let mut items = Vec::new();
        let next_presentation = match presentation {
            Presentation::List => Presentation::Grid,
            Presentation::Grid => Presentation::List,
        };
        let view_key = match next_presentation {
            Presentation::List => c::actions::switchToList,
            Presentation::Grid => c::actions::switchToGrid,
        };
        let cards = self.list.clone();
        items.push(MenuItem::new(
            "overflow-presentation",
            t(view_key),
            move |_, cx| {
                cards.update(cx, |list, cx| list.set_presentation(next_presentation, cx));
            },
        ));
        items.extend(self.add_menu_items(cx));
        let page_center = cx.weak_entity();
        items.push(
            MenuItem::new(
                "overflow-update-center",
                t(c::updateCenter::openButton),
                move |w, cx| {
                    page_center.update(cx, |p, cx| p.updates(false, w, cx)).ok();
                },
            )
            .disabled(center_disabled),
        );
        let page_refresh = cx.weak_entity();
        items.push(
            MenuItem::new(
                "overflow-refresh",
                t(keys::common::refresh),
                move |w, cx| {
                    page_refresh
                        .update(cx, |p, cx| p.command(CentralCommand::Refresh, w, cx))
                        .ok();
                },
            )
            .icon(IconName::RefreshCw),
        );
        items
    }
}

fn header_check_cta(
    tier: HeaderTier,
    full: SharedString,
    short: SharedString,
    disabled: bool,
    page: gpui::WeakEntity<CentralPage>,
) -> AnyElement {
    let on_click = move |_: &gpui::ClickEvent, w: &mut Window, cx: &mut App| {
        page.update(cx, |this, cx| this.updates(true, w, cx)).ok();
    };
    let control = match tier {
        HeaderTier::OverflowCompact => PageHeader::glyph_icon_button(
            "central-check-updates",
            semantic_icons::CHECK_UPDATES,
            full,
        )
        .variant(ButtonVariant::Primary)
        .disabled(disabled)
        .on_click(on_click)
        .into_any_element(),
        HeaderTier::Full => Button::new("central-check-updates", full)
            .primary()
            .leading(Icon::new(semantic_icons::CHECK_UPDATES).size(size::ICON))
            .disabled(disabled)
            .on_click(on_click)
            .into_any_element(),
        HeaderTier::Short | HeaderTier::SecondaryIcons | HeaderTier::Overflow => ui::with_tooltip(
            "central-check-updates-tip",
            full.clone(),
            Button::new("central-check-updates", short)
                .primary()
                .leading(Icon::new(semantic_icons::CHECK_UPDATES).size(size::ICON))
                .accessible_name(full)
                .disabled(disabled)
                .on_click(on_click),
        )
        .into_any_element(),
    };
    div()
        .debug_selector(|| "central-check-updates".into())
        .child(control)
        .into_any_element()
}

fn header_add_control(
    tier: HeaderTier,
    full: SharedString,
    short: SharedString,
    items: Vec<MenuItem>,
) -> AnyElement {
    let control = match tier {
        HeaderTier::Full => {
            secondary_add_menu("central-add", full.clone(), full, items).into_any_element()
        }
        HeaderTier::Short => ui::with_tooltip(
            "central-add-tip",
            full.clone(),
            secondary_add_menu("central-add", short, full, items),
        )
        .into_any_element(),
        _ => Menu::new(
            "central-add",
            IconButton::new("central-add-trigger", IconName::Plus, full.clone())
                .variant(ButtonVariant::Secondary),
            items,
        )
        .label(full)
        .into_any_element(),
    };
    div()
        .debug_selector(|| "central-add".into())
        .child(control)
        .into_any_element()
}

fn header_center_control(
    tier: HeaderTier,
    full: SharedString,
    short: SharedString,
    disabled: bool,
    page: gpui::WeakEntity<CentralPage>,
) -> AnyElement {
    let on_click = move |_: &gpui::ClickEvent, w: &mut Window, cx: &mut App| {
        page.update(cx, |this, cx| this.updates(false, w, cx)).ok();
    };
    let control = match tier {
        HeaderTier::Full => Button::new("central-update-center", full)
            .leading(Icon::new(semantic_icons::UPDATE_CENTER).size(size::ICON))
            .disabled(disabled)
            .on_click(on_click)
            .into_any_element(),
        HeaderTier::Short => ui::with_tooltip(
            "central-update-center-tip",
            full.clone(),
            Button::new("central-update-center", short)
                .leading(Icon::new(semantic_icons::UPDATE_CENTER).size(size::ICON))
                .accessible_name(full)
                .disabled(disabled)
                .on_click(on_click),
        )
        .into_any_element(),
        _ => PageHeader::glyph_icon_button(
            "central-update-center",
            semantic_icons::UPDATE_CENTER,
            full,
        )
        .variant(ButtonVariant::Secondary)
        .disabled(disabled)
        .on_click(on_click)
        .into_any_element(),
    };
    div()
        .debug_selector(|| "central-update-center".into())
        .child(control)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::{select_header_tier, HeaderTier, HeaderWidths};

    fn sample_widths() -> HeaderWidths {
        HeaderWidths {
            full: px(680.),
            short: px(550.),
            secondary_icons: px(410.),
            overflow: px(190.),
        }
    }

    #[test]
    fn central_header_tiers_degrade_monotonically_by_measured_width() {
        let w = sample_widths();
        assert_eq!(select_header_tier(px(720.), w), HeaderTier::Full);
        assert_eq!(select_header_tier(px(680.), w), HeaderTier::Full);
        assert_eq!(select_header_tier(px(679.), w), HeaderTier::Short);
        assert_eq!(select_header_tier(px(550.), w), HeaderTier::Short);
        assert_eq!(select_header_tier(px(549.), w), HeaderTier::SecondaryIcons);
        assert_eq!(select_header_tier(px(410.), w), HeaderTier::SecondaryIcons);
        assert_eq!(select_header_tier(px(409.), w), HeaderTier::Overflow);
        assert_eq!(select_header_tier(px(190.), w), HeaderTier::Overflow);
        assert_eq!(select_header_tier(px(189.), w), HeaderTier::OverflowCompact);
        assert_eq!(select_header_tier(px(0.), w), HeaderTier::OverflowCompact);
    }

    #[test]
    fn long_repository_name_forces_short_tier_while_preserving_direct_access() {
        // A very long repository name inflates `full` width above 1024/1200 budgets,
        // while `short` stays compact ("Check (N)" / "Check (1 repo)").
        let long_repo_widths = HeaderWidths {
            full: px(1120.),
            short: px(555.),
            secondary_icons: px(415.),
            overflow: px(195.),
        };
        assert_eq!(
            select_header_tier(px(740.), long_repo_widths),
            HeaderTier::Short
        );
        assert_eq!(
            select_header_tier(px(580.), long_repo_widths),
            HeaderTier::Short
        );
        assert_eq!(
            select_header_tier(px(480.), long_repo_widths),
            HeaderTier::SecondaryIcons
        );
        assert_eq!(
            select_header_tier(px(280.), long_repo_widths),
            HeaderTier::Overflow
        );
    }
}
