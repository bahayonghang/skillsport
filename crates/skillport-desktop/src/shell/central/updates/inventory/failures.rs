//! Measured row height cache for wrapping check-failure reasons and inline
//! write-failure panels inside the Update Center inventory list.

use super::super::*;
use skillport_core::services::central_updates::inventory::FailedRepository;

pub(super) fn failure_message(f: &FailedRepository) -> SharedString {
    use u::failed::diagnosticReasons as d;
    match (f.error_code.as_deref(), f.diagnostic_category.as_deref()) {
        (Some("github_import.transport_failed"), Some("github_import.archive_timeout")) => {
            t(d::archiveTimeout)
        }
        (Some("github_import.transport_failed"), Some("github_import.archive_response_body")) => {
            t(d::archiveResponseBody)
        }
        (Some(code), _) => i18n::format_backend_error(&skillport_core::ipc_error::IpcError::from(
            format!("{code}:"),
        )),
        _ => t(keys::shell::operationFailed),
    }
}

/// 失败原因与下一步都要完整换行。按清单和排版缓存，滚动时不重新测量。
pub(in crate::shell::central::updates) struct FailureRows {
    pub(super) measure: list::Measure,
    pub(super) sizes: list::Sizes,
    pub(super) min_height: Pixels,
}

impl FailureRows {
    pub(super) fn layout<'a>(
        cached: &'a mut Option<Self>,
        failures: &[FailedRepository],
        window: &mut Window,
        cx: &mut Context<Center>,
    ) -> &'a Self {
        let layout = list::Measure::new(window);
        if cached
            .as_ref()
            .is_some_and(|rows| !rows.measure.same_as(&layout))
        {
            *cached = None;
        }
        cached.get_or_insert_with(|| {
            let mut measured = HashMap::new();
            let mut min_height = size::UPDATE_LIST_MIN_H;
            let mut measure = |message: &SharedString| {
                let height = layout.height(note(message.clone(), cx), window, cx);
                size::UPDATE_INVENTORY_ROW_H
                    .max(size::CONTROL_H + spacing::XS + height + spacing::SM)
            };
            let sizes = failures
                .iter()
                .map(|failure| {
                    let height = *measured
                        .entry(failure_message(failure))
                        .or_insert_with_key(&mut measure);
                    min_height = min_height.max(height + spacing::SM + size::HAIRLINE * 2.);
                    gpui::size(Pixels::ZERO, height)
                })
                .collect();
            Self {
                measure: layout,
                sizes: Rc::new(sizes),
                min_height,
            }
        })
    }
}
