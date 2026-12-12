//! `formatBackendError` for the desktop shell (1.x `src/lib/backendError.ts`,
//! `.trellis/spec/frontend/async-error-feedback.md`).
//!
//! A rejected core operation arrives as an `IpcError` whose `code` is stable
//! and whose `message` is an already reviewed public English sentence (core
//! never copies runtime details into it). The UI shows the localized
//! `backendErrors.<code>` string when the catalog has one and the reviewed
//! message otherwise; it never shows `details`, paths or tokens.

use gpui::SharedString;
use skillport_core::ipc_error::IpcError;

use super::{language, Catalog, Language, CATALOG};

impl Catalog {
    /// The user-facing text for `error` in `language`.
    pub fn format_backend_error(&self, language: Language, error: &IpcError) -> SharedString {
        let path = format!("backendErrors.{}", error.code);
        match self.find(&path) {
            Some(key) => self.t(language, key),
            None if error.code == "internal.unexpected" => {
                self.t(language, super::keys::shell::operationFailed)
            }
            None => SharedString::from(error.message.clone()),
        }
    }
}

/// [`Catalog::format_backend_error`] in the current language.
pub fn format_backend_error(error: &IpcError) -> SharedString {
    CATALOG.format_backend_error(language(), error)
}

#[cfg(test)]
mod tests {
    use skillport_core::ipc_error::IpcError;

    use crate::i18n::{catalog, Language};

    fn error(code: &str, message: &str) -> IpcError {
        IpcError {
            code: code.to_string(),
            message: message.to_string(),
            retryable: false,
            correlation_id: None,
        }
    }

    #[test]
    fn a_reviewed_code_renders_its_localized_message() {
        let rejected = error(
            "central.clear_failed",
            "The Central library could not be cleared.",
        );
        let en = catalog().format_backend_error(Language::En, &rejected);
        let zh = catalog().format_backend_error(Language::Zh, &rejected);
        assert_eq!(en.as_ref(), "The Central library could not be cleared.");
        assert_ne!(zh, en, "zh has its own text");
        assert!(!zh.is_empty());
    }

    #[test]
    fn an_internal_error_never_renders_a_task_detail() {
        let rejected = error("internal.unexpected", "private path");
        let zh = catalog().format_backend_error(Language::Zh, &rejected);
        assert_eq!(zh.as_ref(), "操作失败。请查看运行日志。");
    }

    #[test]
    fn an_unknown_code_falls_back_to_the_public_message_only() {
        let rejected = error(
            "unknown.code",
            "The operation failed. See runtime logs for details.",
        );
        let text = catalog().format_backend_error(Language::En, &rejected);
        assert_eq!(
            text.as_ref(),
            "The operation failed. See runtime logs for details."
        );
        assert!(!text.contains("unknown.code"), "the code is not shown");
    }

    #[test]
    fn find_resolves_dotted_paths_and_rejects_unknown_ones() {
        assert!(catalog().find("common.retry").is_some());
        assert!(
            catalog().find("backendErrors").is_none(),
            "branch, not a leaf"
        );
        assert!(catalog().find("common.noSuchKey").is_none());
    }
}
