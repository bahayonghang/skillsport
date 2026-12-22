//! Central Skills bottom-centered floating capsule bulk action dock (SD-04).
//!
//! Follows `DESIGN.md` Layer 4: opaque `flyout()` fill across all four chains,
//! 1 px `border`, 1 px top specular inner highlight (`dialog_top_highlight`),
//! concentric `radius::DIALOG` corners, and zero outer drop shadow.

use gpui::{Div, MouseButton, Pixels};

use super::manage::{count, CategorizeTab};
use super::*;
use crate::models::central::progress::Family;
use crate::theme::tokens::{radius, size, spacing};
use crate::ui::{Glyph, Icon};

impl CentralPage {
    pub(in crate::shell) fn toast_bottom_offset(&self, cx: &App) -> Pixels {
        if self.library.is_some() && !self.list.read(cx).selection().is_empty() {
            (self.dock_clearance.max(size::BULK_DOCK_CLEARANCE) - spacing::LG).max(Pixels::ZERO)
        } else {
            Pixels::ZERO
        }
    }

    pub(super) fn sync_bulk_clearance(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let visible = self.library.is_some() && !self.list.read(cx).selection().is_empty();
        let clearance = if visible {
            self.dock_clearance.max(size::BULK_DOCK_CLEARANCE)
        } else {
            self.dock_clearance = Pixels::ZERO;
            Pixels::ZERO
        };
        if self.list.read(cx).bottom_clearance() != clearance {
            self.list
                .update(cx, |list, cx| list.set_bottom_clearance(clearance, cx));
        }
        if let Some(window) = window {
            let offset = self.toast_bottom_offset(cx);
            ui::set_toast_bottom_offset(offset, window, cx);
        }
    }

    pub(super) fn set_dock_clearance(
        &mut self,
        clearance: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.library.is_none() || self.list.read(cx).selection().is_empty() {
            return;
        }
        if self.dock_clearance != clearance || self.list.read(cx).bottom_clearance() != clearance {
            self.dock_clearance = clearance;
            self.list
                .update(cx, |list, cx| list.set_bottom_clearance(clearance, cx));
        }
        let offset = self.toast_bottom_offset(cx);
        ui::set_toast_bottom_offset(offset, window, cx);
    }

    pub(super) fn bulk_dock(&self, cx: &Context<Self>) -> Div {
        let tokens = theme::tokens(cx);
        let selected = self.list.read(cx).selection().len();
        let central = self.central.read(cx);
        let mutating = central.mutating();
        let ai_active = central.tasks().job(Family::Ai).status.active();
        let switching = self.target.read(cx).state().switching().is_some();
        let busy = self.projecting.is_some() || mutating || switching;
        let ai_disabled = self.projecting.is_some() || switching || (mutating && !ai_active);

        let divider = || {
            div()
                .w(size::HAIRLINE)
                .h(size::ICON)
                .bg(tokens.divider)
                .flex_shrink_0()
        };

        let count_pill = div()
            .debug_selector(|| "central-bulk-count".into())
            .flex()
            .flex_shrink_0()
            .items_center()
            .min_h(size::BADGE_H)
            .px(spacing::MD)
            .py(spacing::XS)
            .rounded(radius::PILL)
            .bg(tokens.flyout_accent_pill())
            .text_color(tokens.accent_text)
            .text_role(TextRole::Meta)
            .semibold()
            .whitespace_nowrap()
            .child(count(c::bulkBarSelectedCount, selected));

        let install =
            tagged(
                "central-bulk-install",
                Button::new(
                    "central-bulk-install",
                    count(c::bulkBarBatchInstall, selected),
                )
                .primary()
                .leading(Icon::new(Glyph::Download).size(size::ICON))
                .disabled(busy)
                .on_click(cx.listener(|this, _, w, cx| {
                    this.open_manage(CentralAction::InstallTo, None, w, cx)
                })),
            );

        let uninstall = tagged(
            "central-bulk-uninstall",
            Button::new("central-bulk-uninstall", t(c::bulkBarBatchUninstall))
                .icon(IconName::Minus)
                .disabled(busy)
                .on_click(cx.listener(|this, _, w, cx| {
                    this.open_manage(CentralAction::UninstallFromPlatforms, None, w, cx)
                })),
        );

        let categorize = tagged(
            "central-bulk-tags",
            Button::new("central-bulk-tags", t(c::bulkBarOpenCategorize))
                .leading(Icon::new(Glyph::Tags).size(size::ICON))
                .disabled(busy)
                .on_click(cx.listener(|this, _, w, cx| {
                    this.categorize_on(None, CategorizeTab::Manual, w, cx)
                })),
        );

        let ai_suggest =
            tagged(
                "central-bulk-ai-suggest",
                Button::new("central-bulk-ai-suggest", t(c::bulkBarOpenAiSuggest))
                    .leading(Icon::new(Glyph::Sparkles).size(size::ICON))
                    .disabled(ai_disabled)
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.categorize_on(None, CategorizeTab::Ai, w, cx)
                    })),
            );

        let update = self.update_selected_count(cx).filter(|n| *n > 0).map(|n| {
            tagged(
                "central-bulk-update",
                Button::new("central-bulk-update", count(c::updateSelected, n))
                    .leading(Icon::new(Glyph::CircleArrowUp).size(size::ICON))
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.open_manage(CentralAction::Update, None, w, cx)
                    })),
            )
        });

        let delete = tagged(
            "central-bulk-delete",
            Button::new(
                "central-bulk-delete",
                count(c::bulkBarBatchDelete, selected),
            )
            .destructive()
            .icon(IconName::Delete)
            .disabled(busy)
            .on_click(
                cx.listener(|this, _, w, cx| this.open_manage(CentralAction::Delete, None, w, cx)),
            ),
        );

        let clear = tagged(
            "central-bulk-clear",
            Button::new("clear-selection", t(c::bulkBarClearSelection))
                .ghost()
                .icon(IconName::Close)
                .accessible_name(t(c::bulkBarClearSelectionLabel))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.list.update(cx, |list, cx| list.clear_selection(cx))
                })),
        );

        let specular_top = div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(size::HAIRLINE)
            .bg(tokens.dialog_top_highlight());

        let page = cx.weak_entity();
        let current_clearance = self.dock_clearance;
        let measure = gpui::canvas(
            move |bounds, window, cx| {
                let needed = size::bulk_dock_clearance(bounds.size.height);
                if needed != current_clearance {
                    window.defer(cx, move |window, cx| {
                        page.update(cx, |this, cx| {
                            this.set_dock_clearance(needed, window, cx);
                        })
                        .ok();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();

        let dock = div()
            .id("central-bulk-dock")
            .debug_selector(|| "central-bulk-dock".into())
            .role(Role::Toolbar)
            .aria_label(t(c::bulkBarAriaLabel))
            .relative()
            .overflow_hidden()
            .max_w_full()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .bg(tokens.flyout())
            .border_1()
            .border_color(tokens.border)
            .rounded(radius::DIALOG)
            .shadow_none()
            .px(spacing::MD)
            .py(spacing::SM)
            .flex()
            .flex_wrap()
            .items_center()
            .gap(spacing::SM)
            .child(specular_top)
            .child(measure)
            .child(count_pill)
            .child(divider())
            .child(install)
            .child(uninstall)
            .child(categorize)
            .child(ai_suggest)
            .children(update)
            .child(delete)
            .child(divider())
            .child(clear);

        div()
            .absolute()
            .bottom(spacing::LG)
            .left(spacing::LG)
            .right(spacing::LG)
            .flex()
            .justify_center()
            .child(dock)
    }
}

fn tagged(selector: &'static str, child: impl IntoElement) -> Div {
    div()
        .flex_shrink_0()
        .debug_selector(move || selector.into())
        .child(child)
}
