//! Obsidian source rows use vault-qualified keys. Central uses the folder basename.
use crate::ui::skill_card::{path_basename, CardCore, VaultCard};
use skillport_core::services::obsidian::{ObsidianSkill, ObsidianVault};
use std::collections::HashMap;

pub fn selected<'a>(
    vaults: &'a [ObsidianVault],
    requested: Option<&str>,
) -> Option<&'a ObsidianVault> {
    match requested {
        Some(id) => vaults.iter().find(|v| v.id == id),
        None => vaults.first(),
    }
}

/// Prepared on the background executor for the current vault snapshot only.
/// Keep the original description searchable when a cached summary is displayed.
pub struct SearchIndex(Vec<(String, VaultCard)>);

impl SearchIndex {
    pub fn new(rows: &[ObsidianSkill], summaries: &HashMap<String, String>) -> Self {
        Self(
            rows.iter()
                .map(|row| {
                    let description = row.description.as_deref().unwrap_or_default();
                    let text = format!("{} {description}", row.name).to_lowercase();
                    (text, card(row, summaries))
                })
                .collect(),
        )
    }

    pub fn search(&self, query: &str) -> Vec<VaultCard> {
        let query = query.trim().to_lowercase();
        self.0
            .iter()
            .filter(|(text, _)| query.is_empty() || text.contains(&query))
            .map(|(_, card)| card.clone())
            .collect()
    }
}

pub fn central_id(row: &ObsidianSkill) -> Option<&str> {
    row.is_already_central
        .then(|| path_basename(&row.dir_path))
        .flatten()
}

pub fn card(row: &ObsidianSkill, summaries: &HashMap<String, String>) -> VaultCard {
    let mut core = CardCore::new(row.id.clone(), row.name.clone());
    core.description = row.description.clone().map(Into::into);
    core.ai_summary = central_id(row)
        .and_then(|id| summaries.get(id))
        .cloned()
        .map(Into::into);
    VaultCard {
        core,
        vault: row.project_name.clone().into(),
        central: row.is_already_central,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qualified_keys_keep_equal_folders_apart_and_only_central_matches_use_the_summary() {
        use crate::{
            i18n::Language,
            ui::skill_card::{Scenario, VaultAction},
        };
        let mut row = ObsidianSkill {
            id: "obsidian__a__lint".into(),
            name: "Lint".into(),
            description: Some("Check".into()),
            file_path: String::new(),
            dir_path: r"A\.skills\lint".into(),
            platform_id: "obsidian".into(),
            platform_name: "Obsidian".into(),
            project_path: "A".into(),
            project_name: "Alpha".into(),
            is_already_central: false,
        };
        let summaries = [("lint".into(), "Cached".into())].into_iter().collect();
        let local = card(&row, &summaries).model(Language::En);
        assert_eq!(local.key, "obsidian__a__lint");
        assert_eq!(local.detail, Some(VaultAction::Detail));
        assert_eq!(local.summary.unwrap().text, "Check");
        assert!(local
            .actions
            .iter()
            .any(|a| a.action == VaultAction::Central));
        row.id = "obsidian__b__lint".into();
        row.dir_path = "B/.agents/skills/lint".into();
        row.is_already_central = true;
        let imported = card(&row, &summaries).model(Language::En);
        assert_eq!(imported.key, "obsidian__b__lint");
        assert_eq!(imported.summary.unwrap().text, "Cached");
        assert_eq!(imported.actions.len(), 1);
        assert_eq!(imported.actions[0].action, VaultAction::Platform);
    }

    #[test]
    fn explicit_vault_is_exact_even_when_names_match_and_missing_never_redirects() {
        let vaults = ["a", "b"].map(|key| ObsidianVault {
            id: key.into(),
            name: "Vault".into(),
            path: format!("{key}/Vault"),
            skill_count: 1,
        });
        assert_eq!(selected(&vaults, None).unwrap().id, "a");
        assert_eq!(selected(&vaults, Some("b")).unwrap().id, "b");
        assert!(selected(&vaults, Some("gone")).is_none());
        assert!(selected(&[], None).is_none());
    }

    #[test]
    fn search_uses_name_or_description_but_never_the_vault_or_path() {
        let mut row = ObsidianSkill {
            id: "obsidian__a__lint".into(),
            name: "Reviewer".into(),
            description: Some("Check LINKs".into()),
            file_path: String::new(),
            dir_path: "A/.skills/lint".into(),
            platform_id: "obsidian".into(),
            platform_name: "Obsidian".into(),
            project_path: "A".into(),
            project_name: "Journal".into(),
            is_already_central: false,
        };
        let index = SearchIndex::new(std::slice::from_ref(&row), &HashMap::new());
        assert_eq!(index.search("  review  ").len(), 1);
        assert_eq!(index.search("links").len(), 1);
        assert_eq!(index.search("REVIEWER CHECK").len(), 1);
        assert!(index.search("journal").is_empty());
        row.description = None;
        let updated = SearchIndex::new(&[row], &HashMap::new());
        assert!(updated.search("links").is_empty());
        assert!(updated.search("lint").is_empty());
        assert_eq!(updated.search("  ").len(), 1);
    }
}
