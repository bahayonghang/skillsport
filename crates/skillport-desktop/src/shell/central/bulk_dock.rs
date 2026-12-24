//! Central's bulk actions on the shared floating dock (`ui::BulkDock`, SD-04).

use super::manage::{count, CategorizeTab};
use super::*;
use crate::models::central::progress::Family;
use crate::ui::{BulkDockFrame, Glyph, Icon};

impl CentralPage {
    pub(in crate::shell) fn toast_bottom_offset(&self, cx: &App) -> gpui::Pixels {
        self.dock.read(cx).toast_bottom_offset(cx)
    }

    pub(super) fn bulk_dock(&self, cx: &Context<Self>) -> Option<BulkDockFrame> {
        let mut dock = BulkDock::frame(&self.dock, "central", t(c::bulkBarAriaLabel), cx)?;
        let selected = self.list.read(cx).selection().len();
        let central = self.central.read(cx);
        let mutating = central.mutating();
        let ai_active = central.tasks().job(Family::Ai).status.active();
        let switching = self.target.read(cx).state().switching().is_some();
        let busy = self.projecting.is_some() || mutating || switching;
        let ai_disabled = self.projecting.is_some() || switching || (mutating && !ai_active);

        dock = dock
            .count(count(c::bulkBarSelectedCount, selected))
            .action(
                "install",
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
            )
            .action(
                "uninstall",
                Button::new("central-bulk-uninstall", t(c::bulkBarBatchUninstall))
                    .icon(IconName::Minus)
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.open_manage(CentralAction::UninstallFromPlatforms, None, w, cx)
                    })),
            )
            .action(
                "tags",
                Button::new("central-bulk-tags", t(c::bulkBarOpenCategorize))
                    .leading(Icon::new(Glyph::Tags).size(size::ICON))
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.categorize_on(None, CategorizeTab::Manual, w, cx)
                    })),
            )
            .action(
                "ai-suggest",
                Button::new("central-bulk-ai-suggest", t(c::bulkBarOpenAiSuggest))
                    .leading(Icon::new(Glyph::Sparkles).size(size::ICON))
                    .disabled(ai_disabled)
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.categorize_on(None, CategorizeTab::Ai, w, cx)
                    })),
            );
        if let Some(updates) = self.update_selected_count(cx).filter(|n| *n > 0) {
            dock = dock.action(
                "update",
                Button::new("central-bulk-update", count(c::updateSelected, updates))
                    .leading(Icon::new(Glyph::CircleArrowUp).size(size::ICON))
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.open_manage(CentralAction::Update, None, w, cx)
                    })),
            );
        }
        Some(
            dock.action(
                "delete",
                Button::new(
                    "central-bulk-delete",
                    count(c::bulkBarBatchDelete, selected),
                )
                .destructive()
                .icon(IconName::Delete)
                .disabled(busy)
                .on_click(cx.listener(|this, _, w, cx| {
                    this.open_manage(CentralAction::Delete, None, w, cx)
                })),
            )
            .divider()
            .action(
                "clear",
                Button::new("clear-selection", t(c::bulkBarClearSelection))
                    .ghost()
                    .icon(IconName::Close)
                    .accessible_name(t(c::bulkBarClearSelectionLabel))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.list.update(cx, |list, cx| list.clear_selection(cx))
                    })),
            ),
        )
    }
}
