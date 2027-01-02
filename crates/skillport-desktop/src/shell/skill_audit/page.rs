//! Page-level views for the Skill Audit workbench: header, Local-only guard,
//! loading skeleton, error + retry, empty state, ready split layout, and Render.

use std::sync::Arc;

use gpui::{
    div, Context, Div, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Window,
};
use skillport_core::services::skill_audit::SkillAuditReport;

use super::{row, stack, Page};
use crate::{
    i18n::{keys::skillAudit as k, t, t_with},
    models::skill_audit::{is_target_local, LoadState},
    theme::{
        self,
        tokens::spacing,
        typography::{TextRole, TypographyExt as _},
    },
    ui::{Button, EmptyState, IconName, PageHeader},
    views::skill_audit::format::format_timestamp,
};

impl Page {
    fn header(&self, local: bool, cx: &Context<Self>) -> PageHeader {
        let model = self.model.read(cx);
        let subtitle = if !local {
            t(k::localOnly::title)
        } else if model.is_refreshing() {
            t(k::scanning)
        } else if let Some(report) = &self.snapshot {
            t_with(
                k::lastScanned,
                &[("time", &format_timestamp(report.generated_at_ms))],
            )
        } else {
            t(k::neverScanned)
        };
        let mut header = PageHeader::new("audit-header", t(k::title)).subtitle(subtitle);
        for secondary in self.header_secondary_actions(local, cx) {
            header = header.action(secondary);
        }
        if local {
            header = header.action(
                div().debug_selector(|| "audit-refresh".into()).child(
                    Button::new("audit-refresh", t(k::reaudit))
                        .primary()
                        .icon(IconName::RefreshCw)
                        .loading(model.is_refreshing())
                        .disabled(model.is_refreshing())
                        .on_click(cx.listener(|page, _, _, cx| {
                            page.model.update(cx, |m, cx| m.scan(cx));
                        })),
                ),
            );
        }
        header
    }

    fn local_only_view(&self, cx: &Context<Self>) -> Div {
        let switch_btn = div().debug_selector(|| "audit-switch-local".into()).child(
            Button::new("audit-switch-local", t(k::localOnly::switchToLocal))
                .primary()
                .on_click(cx.listener(|page, _, _, cx| {
                    page.target.update(cx, |m, cx| m.switch("local", cx));
                })),
        );
        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .p(spacing::PAGE)
            .debug_selector(|| "audit-local-only".into())
            .child(
                EmptyState::new("audit-local-only-state", t(k::localOnly::title))
                    .description(t(k::localOnly::description))
                    .action(switch_btn),
            )
    }

    fn error_view(&self, message: &str, cx: &Context<Self>) -> Div {
        let retry = div().debug_selector(|| "audit-retry".into()).child(
            Button::new("audit-retry", t(k::error::retry))
                .primary()
                .icon(IconName::RefreshCw)
                .on_click(cx.listener(|page, _, _, cx| {
                    page.model.update(cx, |m, cx| m.scan(cx));
                })),
        );
        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .p(spacing::PAGE)
            .debug_selector(|| "audit-error".into())
            .child(
                EmptyState::new("audit-error-state", t(k::error::title))
                    .description(message.to_owned())
                    .error(true)
                    .action(retry),
            )
    }

    fn empty_view(&self, cx: &Context<Self>) -> Div {
        let reaudit = Button::new("audit-empty-refresh", t(k::reaudit))
            .icon(IconName::RefreshCw)
            .on_click(cx.listener(|page, _, _, cx| {
                page.model.update(cx, |m, cx| m.scan(cx));
            }));
        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .p(spacing::PAGE)
            .debug_selector(|| "audit-empty".into())
            .child(
                EmptyState::new("audit-empty-state", t(k::empty::title))
                    .description(t(k::empty::description))
                    .action(reaudit),
            )
    }

    fn loading_view(&self, window: &Window, cx: &Context<Self>) -> Div {
        let split = self.split();
        let main = row()
            .items_stretch()
            .flex_1()
            .gap(spacing::XL)
            .child(self.table_loading_card(window, cx))
            .children(split.then(|| {
                self.inspector_loading_card(cx)
                    .flex_shrink_0()
                    .w(self.aside_w())
            }));
        stack()
            .debug_selector(|| "audit-loading".into())
            .min_h_full()
            .flex_shrink_0()
            .p(spacing::PAGE)
            .gap(spacing::LG)
            .child(self.kpi_skeleton(cx))
            .child(self.filters_skeleton(cx))
            .child(main)
    }

    fn ready_view(
        &mut self,
        report: Arc<SkillAuditReport>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        if report.skills.is_empty() && !self.model.read(cx).include_projects() {
            return stack()
                .min_h_full()
                .flex_shrink_0()
                .p(spacing::PAGE)
                .gap(spacing::LG)
                .child(self.kpi_strip(&report, cx))
                .child(self.filter_section(&report, cx))
                .child(self.empty_view(cx));
        }

        let split = self.split();
        let show_narrow_inspector = !split && self.narrow_inspector_open;
        let main = row().items_stretch().flex_1().gap(spacing::XL);
        let main = if show_narrow_inspector {
            main.child(
                self.inspector_panel(true, cx)
                    .flex_1()
                    .on_key_down(cx.listener(|page, event: &KeyDownEvent, w, cx| {
                        if event.keystroke.key == "escape" {
                            cx.stop_propagation();
                            page.close_narrow_inspector(w, cx);
                        }
                    })),
            )
        } else {
            let list = self.table_card(&report, window, cx);
            let aside = split.then(|| {
                self.inspector_panel(false, cx)
                    .flex_shrink_0()
                    .w(self.aside_w())
            });
            main.child(list).children(aside)
        };

        let clearance = self.dock_clearance(cx);
        stack()
            .min_h_full()
            .flex_shrink_0()
            .p(spacing::PAGE)
            .gap(spacing::MD)
            .child(self.kpi_strip(&report, cx))
            .child(self.filter_section(&report, cx))
            .children(self.warnings_strip(&report, cx))
            .child(self.global_instructions_bar(&report, cx))
            .child(main)
            .children((clearance > gpui::Pixels::ZERO).then(|| div().h(clearance).flex_shrink_0()))
    }
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let local = is_target_local(&self.target, cx);
        let state = self.model.read(cx).state().clone();

        let body = if !local {
            self.local_only_view(cx)
        } else {
            match state {
                LoadState::Idle | LoadState::Loading => self.loading_view(window, cx),
                LoadState::Error(ref msg) => self.error_view(msg, cx),
                LoadState::Ready(report) => self.ready_view(report, window, cx),
            }
        };
        let dock = self.staging_dock(cx);

        stack()
            .size_full()
            .gap_0()
            .text_color(tokens.ink)
            .text_role(TextRole::Body)
            .child(self.header(local, cx))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("audit-scroll")
                            .debug_selector(|| "audit-scroll".into())
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.page_scroll)
                            .child(body),
                    )
                    .children(dock),
            )
    }
}
