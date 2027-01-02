//! Aligned virtualized table for the Skill Audit workbench (SA-04).
//!
//! Renders sortable headers, virtualized rows via `ui::virtual_list` +
//! `ui::FixedRows`, visibility/mount badges, collapsed-column flat tooltips,
//! and keyboard row navigation (`up`/`down`/`home`/`end`/`enter`).

use gpui::{
    div, ClickEvent, Context, Div, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Pixels, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement as _, Styled, Window,
};
use skillport_core::services::skill_audit::{AuditIssueKind, SkillAuditReport, SkillVisibility};

use super::{
    card,
    columns::{
        cell_frame, fitted_columns, mount_badge_label, mount_badge_tone, row_height, row_tooltip,
        unused_label, write_block_reason_label, Col, COLUMNS,
    },
    cover, muted, row, rows_area, stack, token_est_label, visibility_label, visibility_tone, Page,
};
use crate::{
    i18n::{keys::skillAudit as k, keys::skillUsage as ku, t, t_with},
    models::skill_audit::is_item_writable,
    theme::{
        self,
        tokens::{radius, skill_audit as geo, spacing},
        typography::{fonts, FontScale, TextRole, TypographyExt as _},
    },
    ui::{self, Badge, Checkbox, EmptyState, Icon, IconName, Toast, Tone},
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
            let clearance = self.dock_clearance(cx);
            if self.fixed.height() != h {
                self.fixed = ui::FixedRows::new(h);
            }
            let shown_for_rows = shown.clone();
            let list = ui::virtual_list(
                cx.entity(),
                "audit-virtual-list",
                self.fixed.sizes_with_clearance(count, clearance),
                move |page, range, window, cx| {
                    range
                        .map(|i| {
                            if i < count {
                                page.table_row(&shown_for_rows, scale, i, h, window, cx)
                            } else {
                                div().w_full().h(clearance)
                            }
                        })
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
                if spec.id == Col::Select {
                    let (has_writable, all_checked) = self.visible_writable_summary(cx);
                    let page_entity = cx.entity();
                    let cb = Checkbox::new("audit-select-all-cb", all_checked)
                        .accessible_name(t(k::staging::selectAll))
                        .disabled(!has_writable)
                        .tab_stop(false)
                        .stop_propagation()
                        .on_change(move |checked, window, cx| {
                            page_entity.update(cx, |page, cx| {
                                let rows = page.rows.clone();
                                page.model.update(cx, |m, cx| {
                                    if checked {
                                        m.select_all_visible_writable(&rows, cx);
                                    } else {
                                        m.unstage_visible(&rows, cx);
                                    }
                                });
                                page.sync_toast_offset(window, cx);
                            });
                        });
                    return cell.justify_center().child(cb).into_any_element();
                }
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
        let is_staged = self.model.read(cx).is_mount_staged(&item.mount_key);
        let writable = is_item_writable(item);
        let show_inline_badges = !shown.contains(&Col::Visibility) || !shown.contains(&Col::Mount);
        let show_agent_sub = self.filter.agent_id.is_none();

        let cells = COLUMNS
            .iter()
            .filter(|spec| shown.contains(&spec.id))
            .map(|spec| {
                let inner = match spec.id {
                    Col::Select => {
                        let cb_aria = if writable {
                            t_with(k::staging::selectRow, &[("name", item.name.as_str())])
                        } else {
                            let reason = write_block_reason_label(item);
                            t_with(
                                k::staging::disabledRow,
                                &[("name", item.name.as_str()), ("reason", reason.as_ref())],
                            )
                        };
                        let mut cb = Checkbox::new(("audit-row-cb", i), is_staged)
                            .accessible_name(cb_aria)
                            .disabled(!writable)
                            .tab_stop(false)
                            .stop_propagation();
                        if writable {
                            cb = cb.on_click_event(cx.listener(move |page, event, w, cx| {
                                page.on_row_checkbox_click(i, event, w, cx);
                            }));
                        }
                        let box_wrap = div()
                            .debug_selector(move || format!("audit-row-check-{i}"))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(cb);
                        let wrapped_cb = if writable {
                            box_wrap
                        } else {
                            let reason = write_block_reason_label(item);
                            div().child(ui::with_tooltip(
                                ("audit-row-check-tip", i),
                                reason,
                                box_wrap,
                            ))
                        };
                        return cell_frame(spec, scale).justify_center().child(wrapped_cb);
                    }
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
            .on_click(cx.listener(move |page, event: &ClickEvent, w, cx| {
                if event.modifiers().shift {
                    page.stage_range_to_row(i, w, cx);
                } else {
                    page.select_row(i, true, w, cx);
                }
            }))
            .children(cells);

        if is_selected {
            // Use `accent_wash` rather than `selection` inside `card_bg` so dark
            // Mica `muted` cells remain >= 4.5:1 (`tests/contrast.rs`).
            line = line.bg(tokens.accent_wash);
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

    fn visible_writable_summary(&self, cx: &Context<Self>) -> (bool, bool) {
        let Some(report) = &self.snapshot else {
            return (false, false);
        };
        let model = self.model.read(cx);
        let mut any_writable = false;
        let mut all_staged = true;
        for &idx in &self.rows {
            let item = &report.skills[idx];
            if is_item_writable(item) {
                any_writable = true;
                if !model.is_mount_staged(&item.mount_key) {
                    all_staged = false;
                }
            }
        }
        (any_writable, any_writable && all_staged)
    }

    fn on_row_checkbox_click(
        &mut self,
        row_idx: usize,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.modifiers().shift {
            self.stage_range_to_row(row_idx, window, cx);
        } else {
            self.toggle_stage_row(row_idx, window, cx);
        }
    }

    fn toggle_stage_row(&mut self, row_idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&skill_idx) = self.rows.get(row_idx) else {
            return;
        };
        let Some(report) = &self.snapshot else {
            return;
        };
        let item = &report.skills[skill_idx];
        let mk = item.mount_key.clone();
        let dk = item.display_key.clone();
        let writable = is_item_writable(item);
        let reason = (!writable).then(|| write_block_reason_label(item));
        self.select_row(row_idx, false, window, cx);
        if writable {
            self.model
                .update(cx, |m, cx| m.toggle_stage_mount(&mk, Some(dk), cx));
            self.sync_toast_offset(window, cx);
        } else if let Some(reason) = reason {
            Toast::info(t_with(
                k::staging::disabledToast,
                &[("reason", reason.as_ref())],
            ))
            .push(window, cx);
        }
    }

    fn stage_range_to_row(&mut self, row_idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let fallback = self.active_row;
        let rows = self.rows.clone();
        self.model.update(cx, |m, cx| {
            m.stage_range_visible(&rows, fallback, row_idx, cx)
        });
        self.select_row(row_idx, false, window, cx);
        self.sync_toast_offset(window, cx);
    }

    fn table_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.rows.is_empty() || !self.list_focus.is_focused(window) {
            return;
        }
        let m = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        let current = self.active_row.unwrap_or(0);
        let last = self.rows.len() - 1;
        let plain = !m.modified();
        let shift_only = m.shift && !m.control && !m.alt && !m.platform && !m.function;

        match key {
            "up" if plain || shift_only => {
                cx.stop_propagation();
                let next = current.saturating_sub(1);
                if shift_only {
                    self.stage_range_to_row(next, window, cx);
                } else {
                    self.select_row(next, false, window, cx);
                }
                self.list_scroll
                    .scroll_to_item(next, ScrollStrategy::Nearest);
            }
            "down" if plain || shift_only => {
                cx.stop_propagation();
                let next = (current + 1).min(last);
                if shift_only {
                    self.stage_range_to_row(next, window, cx);
                } else {
                    self.select_row(next, false, window, cx);
                }
                self.list_scroll
                    .scroll_to_item(next, ScrollStrategy::Nearest);
            }
            "home" if plain || shift_only => {
                cx.stop_propagation();
                if shift_only {
                    self.stage_range_to_row(0, window, cx);
                } else {
                    self.select_row(0, false, window, cx);
                }
                self.list_scroll.scroll_to_item(0, ScrollStrategy::Nearest);
            }
            "end" if plain || shift_only => {
                cx.stop_propagation();
                if shift_only {
                    self.stage_range_to_row(last, window, cx);
                } else {
                    self.select_row(last, false, window, cx);
                }
                self.list_scroll
                    .scroll_to_item(last, ScrollStrategy::Nearest);
            }
            "space" if shift_only => {
                cx.stop_propagation();
                self.stage_range_to_row(current, window, cx);
            }
            "space" if plain => {
                cx.stop_propagation();
                self.toggle_stage_row(current, window, cx);
            }
            "a" if m.secondary(cx) && !m.shift && !m.alt => {
                cx.stop_propagation();
                let rows = self.rows.clone();
                self.model
                    .update(cx, |model, cx| model.select_all_visible_writable(&rows, cx));
                self.sync_toast_offset(window, cx);
            }
            "escape" if plain => {
                if self.model.read(cx).staged_count() > 0 {
                    cx.stop_propagation();
                    self.model.update(cx, |model, cx| model.clear_staged(cx));
                    self.dock_measured = Pixels::ZERO;
                    self.sync_toast_offset(window, cx);
                }
            }
            "enter" if plain => {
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
