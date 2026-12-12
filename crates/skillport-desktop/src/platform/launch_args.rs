//! Launch arguments and platform URLs -> launch requests (spec D31).
//!
//! The OS hands `skillport://` links over in three ways: Windows and Linux put
//! the URI in argv (`"exe" "%1"` / `Exec=skillport %u`), a running instance
//! receives the forwarded argv of a second launch, and macOS calls
//! `on_open_urls`. All three end in the core parser
//! (`parse_os_import_deep_link`), so validation is the 1.x contract
//! (`.trellis/spec/backend/import-deep-link-lifecycle.md`).

use skillport_core::services::deep_link::{parse_os_import_deep_link, DeepLinkError, ImportIntent};

/// What one launch (cold argv, forwarded argv or platform URL) asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchRequest {
    /// No deep link: show or raise the window.
    Activate,
    /// A `skillport:` argument was present; the core parser's verdict.
    Import(Result<ImportIntent, DeepLinkError>),
}

/// The deep-link scheme the shell owns.
pub const SCHEME: &str = "skillport";

/// Classify a full argv (`argv[0]` is the executable).
///
/// Arguments without the `skillport:` scheme are shell flags and are left to
/// the flag parser. A deep link must be the single, last argument: that is the
/// registry command shape (`"exe" "%1"`) with room for development flags
/// such as `--data-dir <dir>` in front. Anything else fails closed, like the
/// 1.x warm-instance rule.
pub fn classify_args(argv: &[String]) -> LaunchRequest {
    let args = argv.get(1..).unwrap_or_default();
    let mut links = args.iter().enumerate().filter(|(_, arg)| has_scheme(arg));
    let Some((index, uri)) = links.next() else {
        return LaunchRequest::Activate;
    };
    if links.next().is_some() || index + 1 != args.len() {
        return LaunchRequest::Import(Err(DeepLinkError::UnexpectedImportArguments));
    }
    LaunchRequest::Import(parse_os_import_deep_link(uri))
}

/// Classify URLs handed over by the platform (macOS `on_open_urls`). Each URL
/// is parsed on its own; non-`skillport` URLs are rejected by the core parser.
pub fn classify_urls(urls: &[String]) -> Vec<LaunchRequest> {
    urls.iter()
        .map(|url| LaunchRequest::Import(parse_os_import_deep_link(url)))
        .collect()
}

fn has_scheme(arg: &str) -> bool {
    arg.split_once(':')
        .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case(SCHEME))
}

#[cfg(test)]
mod tests;
