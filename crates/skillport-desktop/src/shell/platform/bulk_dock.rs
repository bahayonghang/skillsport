//! The platform's bulk actions on the shared floating dock (`ui::BulkDock`).
//! The page has no primary action, so neither does its dock.

use super::*;
use crate::ui::{BulkDockFrame, Glyph, Icon};

impl PlatformPage {
    /// Only manageable rows can be selected, so the dock belongs to their tab.
    pub(super) fn sync_dock(&self, cx: &mut Context<Self>) {
        let ready = self.rows.is_some() && self.view.tab == Tab::Manageable;
        self.dock.update(cx, |dock, cx| dock.set_ready(ready, cx));
    }

    pub(super) fn bulk_dock(&self, cx: &Context<Self>) -> Option<BulkDockFrame> {
        use keys::central as c;
        let mut dock = BulkDock::frame(&self.dock, "platform", t(c::bulkBarAriaLabel), cx)?;
        let selected = self.list.read(cx).selection().len().to_string();
        let busy = self.busy(cx);
        dock = dock.count(t_with(c::bulkBarSelectedCount, &[("count", &selected)]));
        if self.agent.category == "coding" {
            dock = dock.action(
                "install",
                Button::new("platform-bulk-install", t(p::transferInstall))
                    .leading(Icon::new(Glyph::Download).size(size::ICON))
                    .disabled(busy)
                    .on_click(cx.listener(|page, _, w, cx| page.manage(None, false, w, cx))),
            );
        }
        Some(
            dock.action(
                "uninstall",
                Button::new("platform-bulk-uninstall", t(p::batchDelete))
                    .icon(IconName::Minus)
                    .disabled(busy)
                    .on_click(cx.listener(|page, _, w, cx| page.manage(None, true, w, cx))),
            )
            .divider()
            .action(
                "clear",
                Button::new("platform-bulk-clear", t(c::bulkBarClearSelection))
                    .ghost()
                    .icon(IconName::Close)
                    .accessible_name(t(c::bulkBarClearSelectionLabel))
                    .on_click(cx.listener(|page, _, _, cx| {
                        page.list.update(cx, |list, cx| list.clear_selection(cx))
                    })),
            ),
        )
    }
}
