//! Saved views are 1.x URLSearchParams without a leading question mark.
//! Fresh desktop pages override the legacy grid default with SettingsModel.
use super::query::{self, Predicate, Query};
use crate::shell::palette::GroupByMode;
use crate::ui::skill_card::Presentation;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Installed {
    #[default]
    All,
    Any,
    Platform(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Name,
    Created,
    Updated,
    Installed,
}

impl Sort {
    pub const ALL: [Self; 4] = [Self::Name, Self::Created, Self::Updated, Self::Installed];

    pub fn slug(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Created => "createdAt",
            Self::Updated => "updatedAt",
            Self::Installed => "installedPlatformCount",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub q: String,
    pub repo: Option<String>,
    pub tags: Vec<String>,
    pub presentation: Presentation,
    pub group: GroupByMode,
    pub sort: Sort,
    pub descending: bool,
    pub installed: Installed,
    compact: bool,
    saved_view: Option<String>,
}

impl View {
    pub fn parse(raw: &str) -> Self {
        let pairs =
            form_urlencoded::parse(raw.trim_start_matches('?').as_bytes()).collect::<Vec<_>>();
        let get = |field: &str| {
            pairs
                .iter()
                .find(|(key, _)| key == field)
                .map(|(_, value)| value.as_ref())
                .unwrap_or_default()
        };
        let csv = |key| {
            get(key)
                .split(',')
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
        };
        let mut sort = get("sort").split(':');
        let field = sort.next().unwrap_or_default();
        Self {
            q: get("q").into(),
            repo: csv("repos").next(),
            tags: csv("tags").collect(),
            presentation: Presentation::parse(get("view")).unwrap_or(Presentation::Grid),
            compact: get("density") == "compact",
            group: GroupByMode::ALL
                .into_iter()
                .find(|m| m.slug() == get("group"))
                .unwrap_or(GroupByMode::None),
            sort: Sort::ALL
                .into_iter()
                .find(|f| f.slug() == field)
                .unwrap_or(Sort::Name),
            descending: sort.next() == Some("desc"),
            saved_view: Some(get("savedView").trim().into()).filter(|id: &String| !id.is_empty()),
            installed: Installed::All,
        }
    }

    pub fn encode(&self) -> String {
        let mut pairs = form_urlencoded::Serializer::new(String::new());
        if !self.q.is_empty() {
            pairs.append_pair("q", &self.q);
        }
        if let Some(id) = &self.repo {
            pairs.append_pair("repos", id);
        }
        if !self.tags.is_empty() {
            pairs.append_pair("tags", &self.tags.join(","));
        }
        if self.presentation == Presentation::List {
            pairs.append_pair("view", "list");
        }
        if self.compact {
            pairs.append_pair("density", "compact");
        }
        if self.group != GroupByMode::None {
            pairs.append_pair("group", self.group.slug());
        }
        if self.sort != Sort::Name || self.descending {
            let dir = if self.descending { "desc" } else { "asc" };
            pairs.append_pair("sort", &format!("{}:{dir}", self.sort.slug()));
        }
        if let Some(id) = &self.saved_view {
            pairs.append_pair("savedView", id);
        }
        pairs.finish()
    }

    pub fn set_source(&mut self, source: Option<&str>) {
        let mut words: Vec<_> = query::tokenize(&self.q)
            .into_iter()
            .filter(|word| {
                !matches!(
                    Query::parse(word).filters.first(),
                    Some((_, Predicate::Source(_)))
                )
            })
            .map(|word| {
                if word.contains(char::is_whitespace) || word.contains('"') {
                    let (head, body) = word.split_at(word.find(':').map_or(0, |i| i + 1));
                    format!(
                        "{head}\"{}\"",
                        body.replace('\\', "\\\\").replace('"', "\\\"")
                    )
                } else {
                    word
                }
            })
            .collect();
        if let Some(source) = source {
            words.push(format!("source:{source}"));
        }
        self.q = words.join(" ");
    }

    pub fn toggle_tag(&mut self, id: String) {
        if self.tags.contains(&id) {
            self.tags.retain(|tag| tag != &id);
        } else {
            self.tags.push(id);
        }
    }
}
