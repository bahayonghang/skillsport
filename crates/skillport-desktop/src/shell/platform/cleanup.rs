//! Scoped read-only cleanup scans. Non-empty results are passed through a
//! single entry point so Update Center can consume them without a second scan.
use super::*;
use crate::models::platforms::catalog::Scan;
use crate::theme::typography::{TextRole, TypographyExt as _};

pub(super) const KEY: &str = "platform-cleanup";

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
            Ok(scan) => open_platform_scan(
                scan.clone(),
                model.target.clone(),
                model.agent.clone(),
                w,
                cx,
            ),
        }
        cx.notify();
    }
}

fn open_platform_scan(
    scan: Scan,
    target: String,
    agent: String,
    window: &mut Window,
    cx: &mut App,
) {
    let mut rows = Vec::new();
    let (label, total) = match scan {
        Scan::Duplicates(groups) => {
            for g in &groups {
                if g.agent_id != agent {
                    return;
                }
                for path in &g.writable_paths {
                    rows.push((g.skill_name.clone(), path.clone()));
                }
            }
            (p::duplicatesFound, groups.len())
        }
        Scan::Removed(groups) => {
            for g in &groups {
                if g.agent_id != agent {
                    return;
                }
                for path in &g.writable_paths {
                    rows.push((g.skill_name.clone(), path.clone()));
                }
            }
            (p::deletedFound, groups.len())
        }
    };
    let title = t_with(
        label,
        &[
            ("skillCount", &total.to_string()),
            ("rowCount", &rows.len().to_string()),
        ],
    );
    let preview = cx.new(|_| Preview {
        target,
        agent,
        rows,
        sizes: ui::FixedRows::new(size::LIST_ROW),
        scroll: ui::VirtualListScrollHandle::new(),
    });
    ui::Dialog::new(KEY, title)
        .body(preview)
        .action(ui::DialogAction::new(
            "close",
            t(keys::common::close),
            |_, _| {},
        ))
        .open(window, cx);
}

struct Preview {
    target: String,
    agent: String,
    rows: Vec<(String, String)>,
    sizes: ui::FixedRows,
    scroll: ui::VirtualListScrollHandle,
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let heights = self.sizes.sizes(self.rows.len());
        div()
            .flex()
            .flex_col()
            .gap(spacing::SM)
            .debug_selector(|| "platform-scan-result".into())
            .child(format!(
                "{} · {} · {}",
                self.target,
                self.agent,
                t(p::readOnly)
            ))
            .child(
                div()
                    .h(size::LIST_ROW * self.rows.len().min(5) as f32)
                    .child(
                        ui::virtual_list(
                            cx.entity(),
                            "platform-candidates",
                            heights,
                            |this, range, _, cx| {
                                range
                                    .map(|index| {
                                        let (name, path) = &this.rows[index];
                                        div().flex().flex_col().min_w_0().child(name.clone()).child(
                                            div()
                                                .text_role(TextRole::Meta)
                                                .text_color(theme::tokens(cx).muted)
                                                .truncate()
                                                .child(path.clone()),
                                        )
                                    })
                                    .collect()
                            },
                        )
                        .track_scroll(&self.scroll)
                        .size_full(),
                    ),
            )
    }
}
