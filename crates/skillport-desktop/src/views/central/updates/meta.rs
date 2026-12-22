//! Pure derivation of the quiet metadata line of Update Center inventory rows.
//!
//! Without depending on window or theme state: Repository, Path, and short
//! local -> remote Hash. The URL takes a place in the line only when the
//! repository is unknown or unresolved; otherwise the repository segment
//! carries it in its tooltip and accessible name.

use gpui::SharedString;
use skillport_core::db::{SkillRepository, SkillUpdateState};
use skillport_core::services::central_updates::inventory::{
    RemoteAddedSkill, RemoteMissingSkill, SkillUpdateDiagnostic, UpdatableSkill,
};

use super::{Review, Tab};
use crate::i18n::{self, catalog, keys, keys::central::updateCenter as u, Language};

const SHORT_HASH_CHARS: usize = 7;

/// Metadata segment kind; order matches display order (`Repository`, `Path`, `URL`, `Hash`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetaChipKind {
    Repository,
    Path,
    Url,
    Hash,
}

impl MetaChipKind {
    /// Stable suffix for debug selectors (`update-row-{i}-chip-{suffix}`).
    pub const fn selector_suffix(self) -> &'static str {
        match self {
            Self::Repository => "repo",
            Self::Path => "path",
            Self::Url => "url",
            Self::Hash => "hash",
        }
    }

    /// Relative flex-shrink priority on the single metadata line:
    /// URL shrinks first, then Path, then Repository; Hash never shrinks.
    pub const fn flex_shrink(self) -> f32 {
        match self {
            Self::Url => 12.0,
            Self::Path => 3.0,
            Self::Repository => 1.0,
            Self::Hash => 0.0,
        }
    }

    /// Localized field name; the line shows values only, so it is read out, not drawn.
    fn label_in(self, language: Language) -> SharedString {
        let key = match self {
            Self::Repository => u::sourceRepositoryLabel,
            Self::Path => u::sourcePathLabel,
            Self::Url => u::sourceUrlLabel,
            Self::Hash => u::hashLabel,
        };
        catalog().t(language, key)
    }
}

/// One metadata segment rendered on line 2 of an Update Center inventory row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaChip {
    pub kind: MetaChipKind,
    pub value: SharedString,
    pub tooltip: SharedString,
    /// Field name plus the full value.
    pub accessible_name: SharedString,
    /// True for machine literals (paths, URLs, hashes); false for human names
    /// and localized fallbacks (`Unknown repository`, `Repository root`).
    pub mono: bool,
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|s| !s.is_empty())
}

/// First characters after the algorithm prefix (`sha256-v1:`, `fnv1a64:`), which every
/// row shares.
fn short_hash(raw: &str) -> String {
    let digest = raw.rsplit_once(':').map_or(raw, |(_, digest)| digest);
    digest.chars().take(SHORT_HASH_CHARS).collect()
}

/// Recorded source address of an entry: the update state first, then its diagnostics.
pub fn source_url<'a>(
    state: &'a SkillUpdateState,
    diagnostics: Option<&'a SkillUpdateDiagnostic>,
) -> Option<&'a str> {
    non_empty(state.source_url.as_deref())
        .or_else(|| non_empty(diagnostics.and_then(|d| d.source_url.as_deref())))
}

/// True when the repository segment names a real source. The built-in unknown repository
/// has an id and a name, so its flag decides.
fn is_resolved<'a>(
    repository_id: Option<&str>,
    lookup: impl Fn(&str) -> Option<&'a SkillRepository>,
) -> bool {
    non_empty(repository_id)
        .and_then(lookup)
        .is_some_and(|r| !r.is_unknown && !r.name.trim().is_empty())
}

/// Resolve a repository display label using the same semantics as `Center::repo_label`:
/// missing/blank ID -> localized "Unknown repository"; dangling ID or blank name -> raw ID;
/// known non-blank name -> repository name.
pub fn resolve_repository_label_in<'a>(
    language: Language,
    repository_id: Option<&str>,
    lookup: impl Fn(&str) -> Option<&'a SkillRepository>,
) -> SharedString {
    non_empty(repository_id)
        .map(|id| {
            lookup(id)
                .map(|r| r.name.as_str())
                .filter(|name| !name.trim().is_empty())
                .unwrap_or(id)
                .to_owned()
                .into()
        })
        .unwrap_or_else(|| catalog().t(language, u::sourceRepositoryUnknown))
}

/// Format a local -> remote short (7-char) hash pair plus its full-value tooltip.
/// Returns `None` when both sides are absent or blank.
pub fn format_hash_pair(
    local: Option<&str>,
    remote: Option<&str>,
) -> Option<(SharedString, SharedString)> {
    let local = non_empty(local);
    let remote = non_empty(remote);
    if local.is_none() && remote.is_none() {
        return None;
    }
    let short_local = local.map(short_hash).unwrap_or_else(|| "-".to_owned());
    let short_remote = remote.map(short_hash).unwrap_or_else(|| "-".to_owned());
    let full_local = local.unwrap_or("-");
    let full_remote = remote.unwrap_or("-");
    Some((
        format!("{short_local} \u{2192} {short_remote}").into(),
        format!("{full_local} \u{2192} {full_remote}").into(),
    ))
}

fn format_path_value(
    language: Language,
    state_path: Option<&str>,
    diagnostic_path: Option<&str>,
) -> Option<(SharedString, bool)> {
    let non_empty_path = non_empty(state_path).or_else(|| non_empty(diagnostic_path));
    match non_empty_path {
        Some(".") => Some((catalog().t(language, u::sourcePathRoot), false)),
        Some(path) => Some((path.to_owned().into(), true)),
        None if state_path.is_some() || diagnostic_path.is_some() => {
            Some((catalog().t(language, u::sourcePathRoot), false))
        }
        None => None,
    }
}

fn labelled(language: Language, kind: MetaChipKind, value: &str) -> SharedString {
    catalog().t_with(
        language,
        keys::ui::statAriaLabel,
        &[("label", &kind.label_in(language)), ("value", value)],
    )
}

fn chip(
    language: Language,
    kind: MetaChipKind,
    value: SharedString,
    tooltip: SharedString,
    mono: bool,
) -> MetaChip {
    MetaChip {
        kind,
        accessible_name: labelled(language, kind, &tooltip),
        value,
        tooltip,
        mono,
    }
}

/// Repository segment; `hidden_url` is the address the line leaves out.
fn repository_chip(language: Language, value: SharedString, hidden_url: Option<&str>) -> MetaChip {
    let mut out = chip(
        language,
        MetaChipKind::Repository,
        value.clone(),
        value,
        false,
    );
    if let Some(url) = hidden_url {
        let address = labelled(language, MetaChipKind::Url, url);
        out.tooltip = format!("{}\n{url}", out.value).into();
        let separator = catalog().t(language, u::selectionParts::separator);
        out.accessible_name = format!("{}{separator}{address}", out.accessible_name).into();
    }
    out
}

fn chips_for_state<'a>(
    language: Language,
    repository_id: Option<&str>,
    state: &SkillUpdateState,
    diagnostics: Option<&SkillUpdateDiagnostic>,
    lookup: impl Fn(&str) -> Option<&'a SkillRepository>,
) -> Vec<MetaChip> {
    let mut out = Vec::with_capacity(4);

    let url = source_url(state, diagnostics);
    let resolved = is_resolved(repository_id, &lookup);
    out.push(repository_chip(
        language,
        resolve_repository_label_in(language, repository_id, &lookup),
        url.filter(|_| resolved),
    ));

    if let Some((path, mono)) = format_path_value(
        language,
        state.source_path.as_deref(),
        diagnostics.and_then(|d| d.source_path.as_deref()),
    ) {
        out.push(chip(language, MetaChipKind::Path, path.clone(), path, mono));
    }

    if let Some(url) = url.filter(|_| !resolved) {
        let url: SharedString = url.to_owned().into();
        out.push(chip(language, MetaChipKind::Url, url.clone(), url, true));
    }

    let local_hash = diagnostics
        .and_then(|d| non_empty(d.local_hash.as_deref()))
        .or_else(|| non_empty(state.last_remote_hash.as_deref()));
    let remote_hash = diagnostics
        .and_then(|d| non_empty(d.remote_hash.as_deref()))
        .or_else(|| non_empty(state.latest_remote_hash.as_deref()));
    if let Some((display, tooltip)) = format_hash_pair(local_hash, remote_hash) {
        out.push(chip(language, MetaChipKind::Hash, display, tooltip, true));
    }

    out
}

/// Derive chips for an `Updates` bucket entry in a specific language.
fn chips_for_updatable_in<'a>(
    language: Language,
    item: &UpdatableSkill,
    lookup: impl Fn(&str) -> Option<&'a SkillRepository>,
) -> Vec<MetaChip> {
    chips_for_state(
        language,
        item.repository_id.as_deref(),
        &item.state,
        item.diagnostics.as_ref(),
        lookup,
    )
}

/// Derive chips for a `Removed` (`Tab::Missing`) entry in a specific language.
/// Returns an empty list when its delete preview is unavailable so line 2 keeps
/// the unavailable explanation notice.
fn chips_for_missing_in<'a>(
    language: Language,
    item: &RemoteMissingSkill,
    preview_available: bool,
    lookup: impl Fn(&str) -> Option<&'a SkillRepository>,
) -> Vec<MetaChip> {
    if !preview_available {
        return Vec::new();
    }
    chips_for_state(
        language,
        item.repository_id.as_deref(),
        &item.state,
        item.diagnostics.as_ref(),
        lookup,
    )
}

/// Derive Repository + Path chips for an `Added` or `Skipped` entry in a specific language.
fn chips_for_added_in<'a>(
    language: Language,
    item: &RemoteAddedSkill,
    lookup: impl Fn(&str) -> Option<&'a SkillRepository>,
) -> Vec<MetaChip> {
    let mut out = Vec::with_capacity(2);
    let repo = resolve_repository_label_in(language, Some(&item.repository_id), lookup);
    out.push(repository_chip(language, repo, None));
    if let Some((path, mono)) = format_path_value(language, Some(&item.source_path), None) {
        out.push(chip(language, MetaChipKind::Path, path.clone(), path, mono));
    }
    out
}

/// Derive metadata chips for any inventory bucket row in a specific language.
pub fn chips_for_row_in<'a>(
    language: Language,
    review: &Review,
    tab: Tab,
    index: usize,
    lookup: impl Fn(&str) -> Option<&'a SkillRepository>,
) -> Vec<MetaChip> {
    match tab {
        Tab::Updates => chips_for_updatable_in(language, &review.data.updatable[index], lookup),
        Tab::Missing => {
            let item = &review.data.remote_missing[index];
            chips_for_missing_in(
                language,
                item,
                review.previews.contains_key(&item.state.skill_id),
                lookup,
            )
        }
        Tab::Added => chips_for_added_in(language, &review.data.remote_added[index], lookup),
        Tab::Skipped => chips_for_added_in(language, &review.skipped[index], lookup),
        Tab::Failed | Tab::Duplicates | Tab::Leftovers | Tab::Orphans | Tab::Unsupported => {
            Vec::new()
        }
    }
}

/// Derive metadata chips for any inventory bucket row using the active UI language.
pub fn chips_for_row<'a>(
    review: &Review,
    tab: Tab,
    index: usize,
    lookup: impl Fn(&str) -> Option<&'a SkillRepository>,
) -> Vec<MetaChip> {
    chips_for_row_in(i18n::language(), review, tab, index, lookup)
}
