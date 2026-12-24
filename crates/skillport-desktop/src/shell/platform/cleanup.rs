//! Send nonempty, agent-scoped scans directly to Update Center for review.
use super::*;
use crate::models::platforms::catalog::Scan;

impl PlatformPage {
    /// One scan at a time: while one runs, or the page is busy, neither starts.
    pub(super) fn cleanup_items(&self, cx: &Context<Self>) -> Vec<MenuItem> {
        let scanning = self.catalog.read(cx).scanning;
        let busy = self.busy(cx);
        [
            (
                ScanKind::Duplicates,
                "duplicates",
                p::scanDuplicates,
                p::scanningDuplicates,
            ),
            (
                ScanKind::Removed,
                "removed",
                p::scanDeleted,
                p::scanningDeleted,
            ),
        ]
        .map(|(kind, id, label, running)| {
            let page = cx.weak_entity();
            let item = MenuItem::new(id, t(label), move |_, cx| {
                page.update(cx, |page, cx| {
                    if !page.busy(cx) {
                        page.empty_scan = None;
                        page.catalog
                            .update(cx, |catalog, cx| catalog.scan(kind, cx));
                    }
                })
                .ok();
            })
            .disabled(busy);
            if scanning == Some(kind) {
                item.detail(t(running))
            } else {
                item
            }
        })
        .into()
    }

    /// The last scan found nothing. The notice lives as long as the rows it is about.
    pub(super) fn scan_notice(&self, cx: &App) -> Option<impl IntoElement> {
        let (tag, label) = match self.empty_scan? {
            ScanKind::Duplicates => ("platform-no-duplicates", p::duplicatesNone),
            ScanKind::Removed => ("platform-no-removed", p::deletedNone),
        };
        Some(
            div()
                .px(spacing::PAGE)
                .pb(spacing::SM)
                .child(toolbar::status(tag, t(label), cx)),
        )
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
