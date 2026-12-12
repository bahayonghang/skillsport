//! Obsidian source rows use vault-qualified keys. Central uses the folder basename.
use skillport_core::services::obsidian::{ObsidianSkill, ObsidianVault};

pub fn selected<'a>(
    vaults: &'a [ObsidianVault],
    requested: Option<&str>,
) -> Option<&'a ObsidianVault> {
    match requested {
        Some(id) => vaults.iter().find(|v| v.id == id),
        None => vaults.first(),
    }
}

pub fn matches_query(row: &ObsidianSkill, query: &str) -> bool {
    let query = query.trim();
    query.is_empty()
        || format!(
            "{} {}",
            row.name,
            row.description.as_deref().unwrap_or_default()
        )
        .to_lowercase()
        .contains(&query.to_lowercase())
}

use crate::ui::skill_card::{path_basename, CardCore, VaultCard};
use std::collections::HashMap;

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
        assert!(matches_query(&row, "  review  "));
        assert!(matches_query(&row, "links"));
        assert!(!matches_query(&row, "journal"));
        row.description = None;
        assert!(!matches_query(&row, "lint"));
        assert!(matches_query(&row, "  "));
    }
}
