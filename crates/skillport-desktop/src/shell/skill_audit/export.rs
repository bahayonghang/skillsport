//! Header Export Report menu and native save-dialog writer for versioned JSON
//! snapshots and Markdown audit reports (SkillPort 2.11, SA-05).

use std::path::{Path, PathBuf};

use gpui::{
    div, AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Window,
};

use super::Page;
use crate::{
    bridge::spawn_core,
    i18n::{keys::skillAudit as k, t},
    ui::{Button, IconName, Menu, MenuItem, Toast},
    views::skill_audit::export::{format_report_markdown, format_snapshot_json},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ExportFormat {
    Json,
    Markdown,
}

impl Page {
    pub(super) fn export_menu(&self, cx: &Context<Self>) -> AnyElement {
        let disabled = self.snapshot.is_none() || self.exporting.is_some();
        let page_json = cx.entity();
        let page_md = cx.entity();
        let items = vec![
            MenuItem::new("audit-export-json", t(k::export::jsonItem), move |w, cx| {
                page_json.update(cx, |p, cx| p.export_report(ExportFormat::Json, w, cx));
            })
            .icon(IconName::FileText)
            .description(t(k::export::jsonDesc))
            .disabled(disabled),
            MenuItem::new(
                "audit-export-md",
                t(k::export::markdownItem),
                move |w, cx| {
                    page_md.update(cx, |p, cx| p.export_report(ExportFormat::Markdown, w, cx));
                },
            )
            .icon(IconName::FileText)
            .description(t(k::export::markdownDesc))
            .disabled(disabled),
        ];

        let trigger = Button::new("audit-export-btn", t(k::export::button))
            .ghost()
            .icon(IconName::ArrowUp)
            .trailing_icon(IconName::ChevronDown)
            .disabled(disabled);

        div()
            .debug_selector(|| "audit-export-menu".into())
            .child(Menu::new("audit-export-popover", trigger, items).label(t(k::export::menuLabel)))
            .into_any_element()
    }

    pub(super) fn export_report(
        &mut self,
        format: ExportFormat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.exporting.is_some() {
            return;
        }
        let Some(report) = self.snapshot.clone() else {
            return;
        };
        let day = chrono::Utc::now().date_naive();
        let filename = match format {
            ExportFormat::Json => format!("skillport-audit-snapshot-{day}.json"),
            ExportFormat::Markdown => format!("skillport-audit-report-{day}.md"),
        };
        let prompt = cx.prompt_for_new_path(Path::new("."), Some(&filename));
        self.exporting = Some(cx.spawn_in(window, async move |this, cx| {
            let chosen = prompt.await;
            let _ = this.update_in(cx, |page, window, cx| {
                page.exporting = None;
                match chosen {
                    Ok(Ok(Some(path))) => page.write_export_file(report, format, path, window, cx),
                    Ok(Ok(None)) => {}
                    _ => Toast::error(t(k::export::failedToast)).push(window, cx),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn write_export_file(
        &mut self,
        report: std::sync::Arc<skillport_core::services::skill_audit::SkillAuditReport>,
        format: ExportFormat,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let home = skillport_core::paths::resolve_home_dir();
        let content = match format {
            ExportFormat::Json => match format_snapshot_json(&report, Some(&home)) {
                Ok(text) => text,
                Err(_) => {
                    Toast::error(t(k::export::failedToast)).push(window, cx);
                    return;
                }
            },
            ExportFormat::Markdown => format_report_markdown(&report, Some(&home)),
        };

        let task = spawn_core(cx, async move {
            std::fs::write(&path, content.as_bytes()).map_err(|e| e.to_string())
        });
        self.exporting = Some(cx.spawn_in(window, async move |this, cx| {
            let result = task.await.unwrap_or_else(|_| Err("task cancelled".into()));
            let _ = this.update_in(cx, |page, window, cx| {
                page.exporting = None;
                match result {
                    Ok(()) => Toast::success(t(k::export::savedToast)).push(window, cx),
                    Err(_) => Toast::error(t(k::export::failedToast)).push(window, cx),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
