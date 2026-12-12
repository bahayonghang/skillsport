//! `--perf-report … --perf-cards list|grid` (W2-01): the Central route draws
//! the loaded names as `SkillCard` list rows or grid cards so the scripted
//! scroll measures the card renderer on the 10k fixture. Off without the
//! flag; the W2 Central page replaces this with real card data.
//!
//! The Central model only carries names, so tags, install dots, update state
//! and usage are synthesized deterministically from the row index: every
//! visual part of a card (tags with "+N", dots and "+N", status chips, usage)
//! appears across the rows.

use gpui::SharedString;

use crate::ui::skill_card::{CardCore, CentralCard, PlatformRef, UpdateState, UpdateStatus};

/// Platform ids / names for the synthetic install dots (sample data).
const PLATFORMS: [(&str, &str); 8] = [
    ("claude-code", "Claude Code"),
    ("codex", "Codex"),
    ("cursor", "Cursor"),
    ("gemini", "Gemini CLI"),
    ("grok", "Grok"),
    ("kiro", "Kiro"),
    ("opencode", "OpenCode"),
    ("windsurf", "Windsurf"),
];

/// Tags for the synthetic tag column (sample data).
const TAGS: [&str; 5] = ["docs", "testing", "review", "ops", "data"];

/// One card per name, decorated by its index.
pub fn cards(names: &[String]) -> Vec<CentralCard> {
    names
        .iter()
        .enumerate()
        .map(|(index, name)| card(index, name))
        .collect()
}

fn card(index: usize, name: &str) -> CentralCard {
    let mut card = CentralCard::new(
        CardCore::new(
            SharedString::from(format!("bench-{index}")),
            name.to_string(),
        )
        .description(format!("{name} — synthetic description for the card bench")),
    );
    card.installed = PLATFORMS
        .iter()
        .take(index % (PLATFORMS.len() + 1))
        .map(|(id, label)| PlatformRef::new(*id, *label))
        .collect();
    card.tags = TAGS
        .iter()
        .take(index % (TAGS.len() + 1))
        .map(|tag| SharedString::from(*tag))
        .collect();
    card.update = match index % 11 {
        3 => Some(UpdateState::new(UpdateStatus::UpdateAvailable)),
        7 => Some(UpdateState::new(UpdateStatus::Error)),
        _ => None,
    };
    if index % 5 == 2 {
        card.repository = Some("acme/skills".into());
    }
    card.usage_30d = Some((index % 13) as u32);
    card
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(count: usize) -> Vec<String> {
        (0..count).map(|i| format!("skill-{i:05}")).collect()
    }

    #[test]
    fn one_card_per_name_with_unique_keys() {
        let cards = cards(&names(1_000));
        assert_eq!(cards.len(), 1_000);
        let keys: std::collections::HashSet<_> =
            cards.iter().map(|card| card.core.key.clone()).collect();
        assert_eq!(keys.len(), 1_000);
        assert_eq!(cards[42].core.name.as_ref(), "skill-00042");
    }

    #[test]
    fn decorations_are_deterministic_and_cover_every_part() {
        let names = names(200);
        assert_eq!(cards(&names), cards(&names));
        let cards = cards(&names);
        // Install dots past the visible six, tags past the visible two.
        assert!(cards.iter().any(|card| card.installed.len() == 8));
        assert!(cards.iter().any(|card| card.installed.is_empty()));
        assert!(cards.iter().any(|card| card.tags.len() == 5));
        assert!(cards
            .iter()
            .any(|card| card.update.as_ref().map(|u| u.status) == Some(UpdateStatus::Error)));
        assert!(cards
            .iter()
            .any(|card| card.update.as_ref().map(|u| u.status)
                == Some(UpdateStatus::UpdateAvailable)));
    }
}
