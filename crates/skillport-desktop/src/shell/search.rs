//! Global search over the command palette corpus (1.x `lib/search.ts` and
//! the ranking of `GlobalSearchDialog`): skills, platforms, projects, pages
//! and actions.
//!
//! Pure and `Send`, so the palette runs [`search`] on a background thread.
//! Documents keep their lower-cased text, built once per corpus, so a query
//! only scans: one `contains` on the joined text rejects a miss, the label /
//! description checks run only for hits.

use std::sync::Arc;

use gpui::SharedString;

/// At most this many hits are shown for a query (1.x `.slice(0, 50)`).
pub const RESULT_LIMIT: usize = 50;

/// Result groups, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SearchGroup {
    /// Commands: the shell's and the current page's palette actions.
    Actions,
    /// "Go to": the fixed navigation entries.
    Pages,
    Skills,
    Collections,
    Platforms,
    Projects,
}

impl SearchGroup {
    pub const ORDER: [Self; 6] = [
        Self::Actions,
        Self::Pages,
        Self::Skills,
        Self::Collections,
        Self::Platforms,
        Self::Projects,
    ];

    /// How many entries the group lists before anything is typed (1.x
    /// `initialLimit`: Central 8, platforms 10, actions 10).
    pub fn idle_limit(self) -> usize {
        match self {
            Self::Actions => 10,
            Self::Pages => 12,
            Self::Skills | Self::Collections => 8,
            Self::Platforms => 10,
            Self::Projects => 8,
        }
    }
}

/// One searchable entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchDoc {
    pub group: SearchGroup,
    /// Identifies the entry inside its group (skill id, route slug, action id).
    pub key: SharedString,
    pub label: SharedString,
    pub description: Option<SharedString>,
    label_lc: String,
    description_lc: String,
    /// Label, description and extra terms (1.x `buildSearchText`).
    text_lc: String,
}

impl SearchDoc {
    /// `extra` terms match too but rank last (paths, member names, keywords).
    pub fn new(
        group: SearchGroup,
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        description: Option<impl Into<SharedString>>,
        extra: &[&str],
    ) -> Self {
        let label = label.into();
        let description = description.map(Into::into).filter(|d| !d.is_empty());
        let label_lc = label.to_lowercase();
        let description_lc = description
            .as_ref()
            .map(|d| d.to_lowercase())
            .unwrap_or_default();
        let mut text_lc = label_lc.clone();
        for part in std::iter::once(description_lc.as_str())
            .chain(extra.iter().map(|s| s.trim()))
            .filter(|part| !part.is_empty())
        {
            text_lc.push(' ');
            text_lc.push_str(&part.to_lowercase());
        }
        Self {
            group,
            key: key.into(),
            label,
            description,
            label_lc,
            description_lc,
            text_lc,
        }
    }
}

/// 1.x `normalizeSearchQuery`.
pub fn normalize_query(query: &str) -> String {
    query.trim().to_lowercase()
}

/// 1.x `scoreSearchMatch` on lower-cased text: 0 label prefix, 1 label, 2
/// description prefix, 3 description, 4 other text, `None` no match.
pub fn score(query: &str, label: &str, description: &str, text: &str) -> Option<u8> {
    if query.is_empty() || label.starts_with(query) {
        return Some(0);
    }
    if label.contains(query) {
        return Some(1);
    }
    if description.starts_with(query) {
        return Some(2);
    }
    if description.contains(query) {
        return Some(3);
    }
    text.contains(query).then_some(4)
}

fn score_doc(query: &str, doc: &SearchDoc) -> Option<u8> {
    // The joined text holds the label and description, so a miss costs one scan.
    if !doc.text_lc.contains(query) {
        return None;
    }
    score(query, &doc.label_lc, &doc.description_lc, &doc.text_lc)
}

/// The searchable documents, in segments so the big skills list is built once
/// and shared while the small segments are rebuilt per palette open.
#[derive(Debug, Clone, Default)]
pub struct Corpus {
    segments: Vec<Arc<[SearchDoc]>>,
}

impl Corpus {
    pub fn new(segments: Vec<Arc<[SearchDoc]>>) -> Self {
        Self { segments }
    }

    pub fn len(&self) -> usize {
        self.segments.iter().map(|s| s.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn docs(&self) -> impl Iterator<Item = &SearchDoc> {
        self.segments.iter().flat_map(|segment| segment.iter())
    }
}

/// One shown entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub group: SearchGroup,
    pub key: SharedString,
    pub label: SharedString,
    pub description: Option<SharedString>,
}

impl From<&SearchDoc> for SearchHit {
    fn from(doc: &SearchDoc) -> Self {
        Self {
            group: doc.group,
            key: doc.key.clone(),
            label: doc.label.clone(),
            description: doc.description.clone(),
        }
    }
}

/// The hits of one group, best first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupResult {
    pub group: SearchGroup,
    pub hits: Vec<SearchHit>,
}

/// Rank `corpus` for `query`. An empty query lists each group's first
/// entries; a query keeps the best [`RESULT_LIMIT`] hits overall (score, then
/// name), split into groups in [`SearchGroup::ORDER`]. Empty groups are left out.
pub fn search(corpus: &Corpus, query: &str) -> Vec<GroupResult> {
    let query = normalize_query(query);
    let mut grouped: Vec<(SearchGroup, Vec<SearchHit>)> = SearchGroup::ORDER
        .iter()
        .map(|group| (*group, Vec::new()))
        .collect();
    let slot = |group: SearchGroup| SearchGroup::ORDER.iter().position(|g| *g == group);
    if query.is_empty() {
        for doc in corpus.docs() {
            if let Some(index) = slot(doc.group) {
                let hits = &mut grouped[index].1;
                if hits.len() < doc.group.idle_limit() {
                    hits.push(doc.into());
                }
            }
        }
    } else {
        let mut ranked: Vec<(u8, &SearchDoc)> = corpus
            .docs()
            .filter_map(|doc| score_doc(&query, doc).map(|score| (score, doc)))
            .collect();
        let order = |a: &(u8, &SearchDoc), b: &(u8, &SearchDoc)| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.label_lc.cmp(&b.1.label_lc))
                .then_with(|| a.1.label.cmp(&b.1.label))
        };
        if ranked.len() > RESULT_LIMIT {
            ranked.select_nth_unstable_by(RESULT_LIMIT - 1, order);
            ranked.truncate(RESULT_LIMIT);
        }
        ranked.sort_by(order);
        for (_, doc) in ranked {
            if let Some(index) = slot(doc.group) {
                grouped[index].1.push(doc.into());
            }
        }
    }
    grouped
        .into_iter()
        .filter(|(_, hits)| !hits.is_empty())
        .map(|(group, hits)| GroupResult { group, hits })
        .collect()
}

#[cfg(test)]
mod tests;
