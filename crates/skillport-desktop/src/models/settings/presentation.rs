//! `skill_list_presentation_v2` (W2-01): the list / grid choice each skill
//! list page remembers. New in 2.0 (1.x had no grid), so absent pages take
//! the defaults: grid for the Marketplace, list everywhere else.

use std::collections::BTreeMap;

use skillport_core::services::settings::policy::{
    SKILL_LIST_PAGES, SKILL_LIST_PRESENTATION_V2_KEY,
};

use crate::ui::skill_card::Presentation;

pub const SKILL_LIST_PRESENTATION_KEY: &str = SKILL_LIST_PRESENTATION_V2_KEY;

/// A page with a skill list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ListPage {
    Central,
    Platform,
    Project,
    Marketplace,
    SkillsCli,
    Collection,
    Obsidian,
}

impl ListPage {
    pub const ALL: [ListPage; 7] = [
        ListPage::Central,
        ListPage::Platform,
        ListPage::Project,
        ListPage::Marketplace,
        ListPage::SkillsCli,
        ListPage::Collection,
        ListPage::Obsidian,
    ];

    /// The stored id (the core policy's `SKILL_LIST_PAGES`).
    pub fn id(self) -> &'static str {
        SKILL_LIST_PAGES[self as usize]
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.id() == id)
    }

    pub fn default_presentation(self) -> Presentation {
        match self {
            ListPage::Marketplace => Presentation::Grid,
            _ => Presentation::List,
        }
    }
}

/// Every page's stored choice; pages without one use their default.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ListPresentations(BTreeMap<ListPage, Presentation>);

impl ListPresentations {
    /// Lenient read: a value that is not a JSON object stores nothing; unknown
    /// pages and values are dropped.
    pub fn from_setting(value: &str) -> Self {
        let Ok(object) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(value)
        else {
            return Self::default();
        };
        Self(
            object
                .iter()
                .filter_map(|(page, choice)| {
                    Some((
                        ListPage::from_id(page)?,
                        Presentation::parse(choice.as_str()?)?,
                    ))
                })
                .collect(),
        )
    }

    pub fn get(&self, page: ListPage) -> Presentation {
        self.0
            .get(&page)
            .copied()
            .unwrap_or_else(|| page.default_presentation())
    }

    pub fn set(&mut self, page: ListPage, presentation: Presentation) {
        self.0.insert(page, presentation);
    }

    /// Take `page`'s choice from `other`, keeping the rest.
    pub fn take(&mut self, page: ListPage, other: &Self) {
        match other.0.get(&page) {
            Some(choice) => self.0.insert(page, *choice),
            None => self.0.remove(&page),
        };
    }

    pub fn to_setting(&self) -> String {
        let object: serde_json::Map<String, serde_json::Value> = self
            .0
            .iter()
            .map(|(page, choice)| (page.id().to_string(), choice.as_str().into()))
            .collect();
        serde_json::Value::Object(object).to_string()
    }
}

#[cfg(test)]
mod tests {
    use skillport_core::services::settings::policy::validate_setting;

    use super::*;

    #[test]
    fn obsidian_grid_is_independent_of_collections_and_survives_a_reload() {
        let raw = r#"{"obsidian":"grid","collection":"list"}"#;
        assert!(validate_setting(SKILL_LIST_PRESENTATION_KEY, raw).is_ok());
        let prefs = ListPresentations::from_setting(raw);
        assert_eq!(prefs.get(ListPage::Obsidian), Presentation::Grid);
        assert_eq!(prefs.get(ListPage::Collection), Presentation::List);
        assert_eq!(ListPresentations::from_setting(&prefs.to_setting()), prefs);
    }

    #[test]
    fn page_ids_match_the_policy() {
        for page in ListPage::ALL {
            assert_eq!(ListPage::from_id(page.id()), Some(page));
        }
        assert_eq!(ListPage::SkillsCli.id(), "skills_cli");
        assert_eq!(ListPage::from_id("dashboard"), None);
    }

    #[test]
    fn present_missing_illegal() {
        let read = ListPresentations::from_setting(
            r#"{"central":"grid","platform":"table","dashboard":"grid","project":1}"#,
        );
        assert_eq!(read.get(ListPage::Central), Presentation::Grid);
        assert_eq!(
            read.get(ListPage::Platform),
            Presentation::List,
            "illegal value"
        );
        assert_eq!(read.get(ListPage::Project), Presentation::List);
        assert_eq!(
            read.get(ListPage::Marketplace),
            Presentation::Grid,
            "default"
        );
        for junk in ["", "grid", "[]", "{"] {
            assert_eq!(
                ListPresentations::from_setting(junk),
                ListPresentations::default()
            );
        }
    }

    #[test]
    fn writes_pass_the_policy_and_round_trip() {
        let mut choices = ListPresentations::default();
        assert_eq!(choices.to_setting(), "{}");
        for page in ListPage::ALL {
            choices.set(page, Presentation::Grid);
        }
        choices.set(ListPage::Collection, Presentation::List);
        let value = choices.to_setting();
        assert!(
            validate_setting(SKILL_LIST_PRESENTATION_KEY, &value).is_ok(),
            "{value}"
        );
        assert_eq!(ListPresentations::from_setting(&value), choices);
    }
}
