//! Send nonempty, agent-scoped scans directly to Update Center for review.
use super::*;
use crate::models::platforms::catalog::Scan;
use crate::theme::typography::{TextRole, TypographyExt as _};

impl PlatformPage {
    pub(super) fn cleanup(&self, cx: &Context<Self>) -> gpui::Div {
        let scanning = self.catalog.read(cx).scanning;
        let button = |kind, tag: &'static str, label, aria| {
            div().debug_selector(move || tag.into()).child(
                Button::new(tag, t(label))
                    .ghost()
                    .loading(scanning == Some(kind))
                    .disabled(self.busy(cx))
                    .accessible_name(t_with(aria, &[("platform", &self.title())]))
                    .on_click(cx.listener(move |page, _, _, cx| {
                        if !page.busy(cx) {
                            page.empty_scan = None;
                            page.catalog
                                .update(cx, |catalog, cx| catalog.scan(kind, cx));
                        }
                    })),
            )
        };
        div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(spacing::XS)
            .child(button(
                ScanKind::Duplicates,
                "platform-duplicates",
                p::scanDuplicates,
                p::scanDuplicatesLabel,
            ))
            .child(button(
                ScanKind::Removed,
                "platform-removed",
                p::scanDeleted,
                p::scanDeletedLabel,
            ))
            .children(self.empty_scan.map(|kind| {
                let (tag, label) = if kind == ScanKind::Duplicates {
                    ("platform-no-duplicates", p::duplicatesNone)
                } else {
                    ("platform-no-removed", p::deletedNone)
                };
                div()
                    .debug_selector(move || tag.into())
                    .text_role(TextRole::Meta)
                    .text_color(theme::tokens(cx).muted)
                    .child(t(label))
            }))
    }

    pub(super) fn scanned(&mut self, event: &Scanned, w: &mut Window, cx: &mut Context<Self>) {
        let model = self.catalog.read(cx);
        let active = self.deps.target.read(cx).state();
        if active.active().id != model.target || active.switching().is_some() {
            return;
        }
        match &event.0 {
            Err(error) => ui::Toast::error(i18n::format_backend_error(error)).push(w, cx),
            Ok(Scan::Duplicates(rows)) if rows.is_empty() => {
                self.empty_scan = Some(ScanKind::Duplicates)
            }
            Ok(Scan::Removed(rows)) if rows.is_empty() => self.empty_scan = Some(ScanKind::Removed),
            Ok(scan) => {
                use crate::models::central::updates;
                use crate::views::central::updates::Review;
                let agent = model.agent.clone();
                let mut review = Review::empty();
                match scan {
                    Scan::Duplicates(groups) if groups.iter().all(|g| g.agent_id == agent) => {
                        review.data.platform_duplicates = groups.clone()
                    }
                    Scan::Removed(groups) if groups.iter().all(|g| g.agent_id == agent) => {
                        review.data.deleted_platform_copies = groups.clone()
                    }
                    _ => return,
                }
                let event = updates::Scanned {
                    target: model.target.clone(),
                    agent,
                    review: Arc::new(review),
                };
                self.deps.central.update(cx, |_, cx| cx.emit(event));
            }
        }
        cx.notify();
    }
}
