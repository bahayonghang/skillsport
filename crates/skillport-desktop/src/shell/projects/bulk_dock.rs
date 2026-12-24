//! The project's bulk actions on the shared floating dock (`ui::BulkDock`).
//! The page's primary action is in its header, so the dock has none.
use super::*;
use crate::i18n::{keys::central as c, Key};
use crate::ui::{BulkDockFrame, Glyph, Icon};
use crate::views::projects::Chosen;
use k::batch as b;

impl Page {
    pub(super) fn sync_dock(&self, cx: &mut Context<Self>) {
        let model = self.deps.model.read(cx);
        let failed = |id: &SharedString| model.read_errors.contains_key(id.as_ref());
        let shown = self.id.as_ref().is_some_and(|id| !failed(id));
        let ready = model.local && shown && self.board.is_some();
        self.dock.update(cx, |dock, cx| dock.set_ready(ready, cx));
    }

    /// The selected cards by what can be done with them.
    pub(super) fn chosen(&self, cx: &App) -> Chosen {
        let keys = self.list.read(cx).selected_keys();
        let catalog = self.catalog.as_ref().map(groups::Prepared::catalog);
        let board = self.board.as_ref();
        board.map_or_else(Chosen::default, |board| board.chosen(catalog, &keys))
    }

    pub(super) fn bulk_dock(&self, cx: &Context<Self>) -> Option<BulkDockFrame> {
        let dock = BulkDock::frame(&self.dock, "project", t(c::bulkBarAriaLabel), cx)?;
        let selected = self.list.read(cx).selection().len().to_string();
        let chosen = self.chosen(cx);
        let wait = self.board.as_ref()?.lock_reason();
        let install = write(
            "project-bulk-install",
            (b::install, chosen.install.len()),
            wait.clone()
                .or_else(|| none(chosen.install.is_empty(), b::noneCentral)),
            |button| {
                let icon = Icon::new(Glyph::Download).size(size::ICON);
                let open = cx.listener(|page, _, w, cx| page.install_selected(w, cx));
                button.leading(icon).on_click(open)
            },
        );
        let remove = write(
            "project-bulk-remove",
            (b::remove, chosen.remove.len()),
            wait.or_else(|| none(chosen.remove.is_empty(), b::noneInstalled)),
            |button| {
                let ask = cx.listener(|page, _, w, cx| page.remove_selected(w, cx));
                button.icon(IconName::Minus).on_click(ask)
            },
        );
        let clear = Button::new("project-bulk-clear", t(b::clear))
            .ghost()
            .icon(IconName::Close)
            .accessible_name(t(c::bulkBarClearSelectionLabel))
            .on_click(cx.listener(|page, _, _, cx| {
                page.list.update(cx, |list, cx| list.clear_selection(cx))
            }));
        Some(
            dock.count(t_with(c::bulkBarSelectedCount, &[("count", &selected)]))
                .action("install", install)
                .action("remove", remove)
                .divider()
                .action("clear", clear),
        )
    }
}

fn none(empty: bool, reason: Key) -> Option<SharedString> {
    empty.then(|| t(reason))
}

/// A button that writes; `blocked` says why it cannot for now.
fn write(
    id: &'static str,
    (label, count): (Key, usize),
    blocked: Option<SharedString>,
    with: impl FnOnce(Button) -> Button,
) -> AnyElement {
    let label = t_with(label, &[("count", &count.to_string())]);
    let button = with(Button::new(id, label.clone()));
    let Some(reason) = blocked else {
        return button.into_any_element();
    };
    let why = t_with(b::unavailable, &[("reason", &reason)]);
    let button = button
        .disabled(true)
        .accessible_name(format!("{label}. {why}"));
    ui::with_tooltip(SharedString::from(format!("{id}-why")), why, button).into_any_element()
}
