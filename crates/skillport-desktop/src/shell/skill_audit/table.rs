//! Aligned virtualized table for the Skill Audit workbench (SA-04).
//!
//! Renders sortable headers, virtualized rows via `ui::virtual_list` +
//! `ui::FixedRows`, visibility/mount badges, collapsed-column flat tooltips,
//! and keyboard row navigation (`up`/`down`/`home`/`end`/`enter`).

use gpui::{
    div, Context, Div, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Pixels, Role, ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled, Window,
};
use skillport_core::services::skill_audit::{AuditIssueKind, SkillAuditReport, SkillVisibility};

use super::{
    card,
    columns::{
        cell_frame, fitted_columns, mount_badge_label, mount_badge_tone, row_height, row_tooltip,
        unused_label, Col, COLUMNS,
    },
    cover, muted, row, rows_area, stack, token_est_label, visibility_label, visibility_tone, Page,
};
use crate::{
    i18n::{keys::skillAudit as k, keys::skillUsage as ku, t, t_with},
    theme::{
        self,
        tokens::{radius, skill_audit as geo, spacing},
        typography::{fonts, FontScale, TextRole, TypographyExt as _},
    },
    ui::{self, Badge, EmptyState, Icon, IconName, Tone},
    views::skill_audit::{
        format::{format_bytes, format_count},
        inline_row_badges, primary_mount_badge, Direction, MountBadge,
    },
};

impl Page {
    pub(super) fn table_loading_card(&self, window: &Window, cx: &Context<Self>) -> Div {
        let count = (window.viewport_size().height / row_height()).ceil() as usize;
        card(cx)
            .debug_selector(|| "audit-list-card".into())
            .flex_1()
            .child(rows_area().overflow_hidden().child(cover(ui::skeleton_rows(
                "audit-table-skeleton",
                count,
                row_height(),
            ))))
    }

    pub(super) fn table_card(
        &mut self,
        report: &SkillAuditReport,
        _window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let scale = fonts().scale;
        let shown = fitted_columns(self.list_w(), scale);
        let header = self.table_header(&shown, scale, cx);
        let content = stack().flex_1().gap_0().child(header);

        let body = if self.rows.is_empty() {
            rows_area()
                .child(
                    cover(
                        EmptyState::new("audit-filtered-empty", t(k::empty::filteredTitle))
                            .description(t(k::empty::filteredDescription)),
                    )
                    .flex()
                    .flex_col()
                    .justify_center(),
                )
                .into_any_element()
        } else {
            let count = self.rows.len();
            let h = row_height();
            if self.fixed.height() != h {
                self.fixed = ui::FixedRows::new(h);
            }
            let shown_for_rows = shown.clone();
            let list = ui::virtual_list(
                cx.entity(),
                "audit-virtual-list",
                self.fixed.sizes(count),
                move |page, range, window, cx| {
                    range
                        .map(|i| page.table_row(&shown_for_rows, scale, i, h, window, cx))
                        .collect()
                },
            )
            .track_scroll(&self.list_scroll);

            rows_area()
                .id("audit-table")
                .debug_selector(|| "audit-table".into())
                .role(Role::List)
                .aria_label(t(k::title))
                .track_focus(&self.list_focus)
                .on_key_down(cx.listener(Self::table_key_down))
                .child(cover(list))
                .into_any_element()
        };

        let _ = report;
        card(cx)
            .debug_selector(|| "audit-list-card".into())
            .flex_1()
            .child(content.child(body))
    }

    fn table_header(&self, shown: &[Col], scale: FontScale, cx: &Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let order = self.order;
        let titles = COLUMNS
            .iter()
            .filter(|spec| shown.contains(&spec.id))
            .map(|spec| {
                let tag = format!("audit-table-head-{}", spec.tag);
                let selector = tag.clone();
                let title = t(spec.title);
                let cell = cell_frame(spec, scale).debug_selector(move || selector.clone());
                let Some(sort_key) = spec.sort else {
                    return cell.child(title).into_any_element();
                };
                let sorted = (order.key == sort_key).then_some(order.direction);
                let aria = match sorted {
                    None => title.clone(),
                    Some(Direction::Ascending) => {
                        t_with(ku::sorted::ascending, &[("column", title.as_ref())])
                    }
                    Some(Direction::Descending) => {
                        t_with(ku::sorted::descending, &[("column", title.as_ref())])
                    }
                };
                let arrow = sorted.map(|dir| {
                    Icon::new(match dir {
                        Direction::Ascending => IconName::ArrowUp,
                        Direction::Descending => IconName::ArrowDown,
                    })
                    .size(geo::ARROW)
                    .flex_shrink_0()
                });
                let (before, after) = if spec.end {
                    (arrow, None)
                } else {
                    (None, arrow)
                };
                let mut btn = cell
                    .id(SharedString::from(tag))
                    .role(Role::Button)
                    .aria_label(aria)
                    .focusable()
                    .tab_stop(true)
                    .gap(spacing::XS)
                    .rounded(radius::CONTROL)
                    .hover(move |s| s.bg(tokens.hover))
                    .focus_visible(move |s| s.shadow(ui::ring(tokens.accent)))
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.order = page.order.click(sort_key);
                        page.reproject(cx);
                    }));
                if sorted.is_some() {
                    btn = btn.text_color(tokens.ink).semibold();
                }
                btn.children(before)
                    .child(title)
                    .children(after)
                    .into_any_element()
            });

        row()
            .gap_0()
            .h(geo::HEAD_H)
            .flex_shrink_0()
            .border_b_1()
            .border_color(tokens.divider)
            .text_role(TextRole::Meta)
            .text_color(tokens.muted)
            .children(titles)
    }

    fn table_row(
        &self,
        shown: &[Col],
        scale: FontScale,
        i: usize,
        h: Pixels,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let Some(report) = &self.snapshot else {
            return div();
        };
        let Some(&skill_idx) = self.rows.get(i) else {
            return div();
        };
        let item = &report.skills[skill_idx];
        let tokens = theme::tokens(cx);
        let is_selected = self.selected_key.as_deref() == Some(item.display_key.as_str());
        let is_active = self.active_row.unwrap_or(0) == i;
        let show_inline_badges = !shown.contains(&Col::Visibility) || !shown.contains(&Col::Mount);
        let show_agent_sub = self.filter.agent_id.is_none();

        let cells = COLUMNS
            .iter()
            .filter(|spec| shown.contains(&spec.id))
            .map(|spec| {
                let inner = match spec.id {
                    Col::Name => {
                        let (vis_opt, mount_list) = inline_row_badges(item);
                        let mut name_row = row().gap(spacing::XS).flex_1().min_w_0().child(
                            div()
                                .truncate()
                                .min_w_0()
                                .when_selected_semibold(is_selected)
                                .child(item.name.clone()),
                        );
                        if show_agent_sub {
                            name_row = name_row.child(muted(item.agent_label.clone(), cx));
                        }
                        if show_inline_badges {
                            if let Some(vis) = vis_opt {
                                name_row = name_row.child(
                                    Badge::new(visibility_label(vis)).tone(visibility_tone(vis)),
                                );
                            }
                            if let Some(&first_mount) = mount_list.first() {
                                name_row = name_row.child(
                                    Badge::new(mount_badge_label(first_mount))
                                        .tone(mount_badge_tone(first_mount)),
                                );
                            }
                        }
                        name_row
                    }
                    Col::Visibility => {
                        let label = visibility_label(item.visibility);
                        if item.visibility == SkillVisibility::Automatic {
                            muted(label, cx)
                        } else {
                            div()
                                .debug_selector(move || format!("audit-row-vis-{i}"))
                                .child(Badge::new(label).tone(visibility_tone(item.visibility)))
                        }
                    }
                    Col::Mount => {
                        let mb = primary_mount_badge(item);
                        let label = mount_badge_label(mb);
                        if matches!(mb, MountBadge::Symlink | MountBadge::Copy) {
                            muted(label, cx)
                        } else {
                            div()
                                .debug_selector(move || format!("audit-row-mount-{i}"))
                                .child(Badge::new(label).tone(mount_badge_tone(mb)))
                        }
                    }
                    Col::Catalog => {
                        let text = if item.effective_catalog_tokens == 0 {
                            "0".into()
                        } else {
                            t_with(
                                k::tokenCompact,
                                &[("count", &format_count(item.effective_catalog_tokens))],
                            )
                        };
                        let color = if item.effective_catalog_tokens == 0 {
                            tokens.muted
                        } else {
                            tokens.ink
                        };
                        div().semibold().text_color(color).child(text)
                    }
                    Col::Body => {
                        let text = match item.body_tokens {
                            Some(n) => t_with(k::tokenCompact, &[("count", &format_count(n))]),
                            None => t(k::unused::unavailable),
                        };
                        muted(text, cx)
                    }
                    Col::Disk => muted(format_bytes(item.disk_bytes), cx),
                    Col::Unused => muted(unused_label(item), cx),
                    Col::Issues => {
                        let count = item.issues.len();
                        if count == 0 {
                            muted("0", cx)
                        } else {
                            let tone = if item.issues.iter().any(|kind| {
                                matches!(
                                    kind,
                                    AuditIssueKind::BrokenOrLeftover | AuditIssueKind::HeavyCatalog
                                )
                            }) {
                                Tone::Danger
                            } else {
                                Tone::Warning
                            };
                            div().child(Badge::count(count).tone(tone))
                        }
                    }
                };
                cell_frame(spec, scale).child(inner)
            });

        let aria = format!(
            "{} · {} · {}",
            item.name,
            token_est_label(item.effective_catalog_tokens),
            format_bytes(item.disk_bytes)
        );
        let mut line = row()
            .id(("audit-row", i))
            .debug_selector(move || format!("audit-row-{i}"))
            .role(Role::Button)
            .aria_label(aria)
            .aria_position_in_set(i + 1)
            .aria_size_of_set(self.rows.len())
            .gap_0()
            .size_full()
            .rounded(radius::CONTROL)
            .hover(move |s| s.bg(tokens.hover))
            .on_click(cx.listener(move |page, _, w, cx| {
                page.select_row(i, true, w, cx);
            }))
            .children(cells);

        if is_selected {
            line = line.bg(tokens.selection);
        }
        if is_active {
            line = line.aria_active_descendant();
            if self.list_focus.is_focused(window) {
                line = line.shadow(ui::ring(tokens.accent));
            }
        }

        let tip = row_tooltip(item, shown);
        let wrapped = ui::with_tooltip(("audit-row-tip", i), tip, line).size_full();

        row()
            .gap_0()
            .h(h)
            .border_b_1()
            .border_color(tokens.divider)
            .child(wrapped)
    }

    fn table_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.rows.is_empty() || event.keystroke.modifiers.modified() {
            return;
        }
        let current = self.active_row.unwrap_or(0);
        let last = self.rows.len() - 1;
        match event.keystroke.key.as_str() {
            "up" => {
                cx.stop_propagation();
                let next = current.saturating_sub(1);
                self.list_scroll
                    .scroll_to_item(next, ScrollStrategy::Nearest);
                self.select_row(next, false, window, cx);
            }
            "down" => {
                cx.stop_propagation();
                let next = (current + 1).min(last);
                self.list_scroll
                    .scroll_to_item(next, ScrollStrategy::Nearest);
                self.select_row(next, false, window, cx);
            }
            "home" => {
                cx.stop_propagation();
                self.list_scroll.scroll_to_item(0, ScrollStrategy::Nearest);
                self.select_row(0, false, window, cx);
            }
            "end" => {
                cx.stop_propagation();
                self.list_scroll
                    .scroll_to_item(last, ScrollStrategy::Nearest);
                self.select_row(last, false, window, cx);
            }
            "enter" => {
                cx.stop_propagation();
                self.select_row(current, true, window, cx);
            }
            _ => {}
        }
    }
}

trait SelectedWeight: Styled + Sized {
    fn when_selected_semibold(self, selected: bool) -> Self {
        if selected {
            self.semibold()
        } else {
            self
        }
    }
}

impl<T: Styled> SelectedWeight for T {}
