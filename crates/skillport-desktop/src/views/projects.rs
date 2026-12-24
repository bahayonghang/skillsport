//! What the project page shows of a [`ProjectSkillLayout`]: the platform
//! filter, the search and one card per skill, then the Central skills that are
//! not installed. The core has already grouped records into locations; nothing
//! here merges platforms again.
mod available;
mod batch;
mod switches;

use std::collections::HashMap;
use std::sync::Arc;

use gpui::SharedString;
use skillport_core::ipc_error::IpcError;
use skillport_core::services::projects::{ProjectInstalledSkill, ProjectSkillOrigin};

use super::platform_targets::compare_names;
use crate::i18n::{keys::projects as k, t};
use crate::ui::skill_card::{CardCore, PlatformToggle, ProjectCard, ProjectOrigin};
pub use available::{Catalog, CentralSkills};
pub use batch::{Chosen, Leaving, Picked};
pub use switches::{Lock, Op, Place, Slot, Switch, Switchboard};

/// The filter row of all platforms.
pub const ALL: &str = "all";
/// The filter row of installs on platforms that are not shown.
pub const OTHER: &str = "other";

/// The page's filter and search.
#[derive(Debug, Clone, Default)]
pub struct View {
    /// A [`Facet::id`]; one that does not exist (any more) shows everything.
    pub platform: Option<SharedString>,
    pub query: String,
}

/// One row of the platform filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facet {
    pub id: SharedString,
    pub name: SharedString,
    /// Skills with an install there, whatever the search says.
    pub count: usize,
}

pub struct Projection {
    pub facets: Vec<Facet>,
    /// The filter in effect: an index into `facets`.
    pub active: usize,
    /// `None`: nothing is installed at all.
    pub installed: Option<Group>,
    /// `None`: Central has nothing the project does not have.
    pub available: Option<Group>,
    /// Both groups together have nothing to show.
    pub blank: Option<Blank>,
}

/// The cards of one group, or why it has none.
#[derive(Debug, PartialEq, Eq)]
pub enum Group {
    Cards(Vec<ProjectCard>),
    /// Nothing installed on the platform of the filter, by name.
    NoneOn(SharedString),
    NoMatch,
    Loading,
    Failed(IpcError),
}

impl Group {
    fn of(cards: Vec<ProjectCard>) -> Self {
        if cards.is_empty() {
            Self::NoMatch
        } else {
            Self::Cards(cards)
        }
    }

    fn settled_empty(&self) -> bool {
        matches!(self, Self::NoneOn(_) | Self::NoMatch)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blank {
    /// The search finds nothing in either group.
    NoMatch,
    /// Nothing is installed, and Central is empty.
    NoSkills,
}

/// A card's key: a Central skill is one card wherever it is installed, a
/// skill of the project is one card per directory.
pub fn card_key(skill: &ProjectInstalledSkill) -> SharedString {
    match skill.origin {
        ProjectSkillOrigin::Central => skill.skill_id.clone().into(),
        ProjectSkillOrigin::Project => {
            let location = skill.locations.first().map(|location| location.id.as_str());
            format!("{}@{}", skill.skill_id, location.unwrap_or_default()).into()
        }
    }
}

/// A stored path as this system writes it.
pub fn native(path: &str) -> String {
    if cfg!(windows) {
        path.replace('/', "\\")
    } else {
        path.to_owned()
    }
}

/// Runs off the UI thread: one pass over the skills.
pub fn project(
    board: &Switchboard,
    summaries: &Arc<HashMap<String, String>>,
    central: &CentralSkills,
    view: &View,
) -> Projection {
    let skills = &board.layout().installed;
    let homes: Vec<Vec<usize>> = skills.iter().map(|skill| board.homes(skill)).collect();
    let slots = board.slots();
    let mut counts = vec![0; slots.len() + 1];
    for home in homes.iter().flatten() {
        counts[*home] += 1;
    }
    let other = counts.pop().unwrap_or_default();
    let mut facets = vec![Facet {
        id: ALL.into(),
        name: t(k::allPlatforms),
        count: skills.len(),
    }];
    facets.extend(slots.iter().zip(counts).map(|(slot, count)| Facet {
        id: slot.id.clone(),
        name: slot.name.clone(),
        count,
    }));
    if other > 0 {
        facets.push(Facet {
            id: OTHER.into(),
            name: t(k::otherPlatforms),
            count: other,
        });
    }
    let chosen = |facet: &Facet| Some(&facet.id) == view.platform.as_ref();
    let active = facets.iter().position(chosen).unwrap_or(0);

    let query = view.query.trim().to_lowercase();
    let summary = |skill: &ProjectInstalledSkill| {
        let central = skill.origin == ProjectSkillOrigin::Central;
        summaries.get(&skill.skill_id).filter(|_| central)
    };
    let matches = |skill: &ProjectInstalledSkill| {
        let hit = |text: &str| text.to_lowercase().contains(&query);
        query.is_empty()
            || hit(&skill.name)
            || skill.description.as_deref().is_some_and(hit)
            || summary(skill).is_some_and(|text| hit(text))
    };
    let mut shown: Vec<&ProjectInstalledSkill> = skills
        .iter()
        .zip(&homes)
        .filter(|(_, homes)| active == 0 || homes.contains(&(active - 1)))
        .map(|(skill, _)| skill)
        .filter(|skill| matches(skill))
        .collect();
    shown.sort_by(|a, b| {
        compare_names(&a.name, &b.name)
            .then_with(|| a.origin.cmp(&b.origin))
            .then_with(|| a.locations[0].path.cmp(&b.locations[0].path))
    });
    let card = |skill: &ProjectInstalledSkill| {
        let mut core = CardCore::new(card_key(skill), skill.name.clone());
        core.description = skill.description.clone().map(Into::into);
        core.ai_summary = summary(skill).cloned().map(Into::into);
        let mut card = ProjectCard::new(core, origin(skill));
        card.installed = board.platforms(skill);
        card.lock = board.lock_reason();
        match skill.origin {
            ProjectSkillOrigin::Central => {
                let switches = board.switches(&skill.skill_id, Some(skill));
                card.switches = switches.into_iter().map(toggle).collect();
            }
            ProjectSkillOrigin::Project => {
                card.path = skill.locations.first().map(|l| native(&l.path).into());
            }
        }
        card
    };
    let cards: Vec<_> = shown.into_iter().map(card).collect();
    let available = available::group(board, central, &query);
    let mut installed = (!skills.is_empty() || active > 0).then(|| match &facets[active] {
        facet if facet.count == 0 => Group::NoneOn(facet.name.clone()),
        _ => Group::of(cards),
    });
    let none = |group: &Option<Group>| group.as_ref().is_none_or(Group::settled_empty);
    let blank = if skills.is_empty() && available.is_none() {
        installed = None;
        Some(Blank::NoSkills)
    } else {
        let nothing = !query.is_empty() && none(&installed) && none(&available);
        nothing.then_some(Blank::NoMatch)
    };
    Projection {
        active,
        installed,
        available,
        blank,
        facets,
    }
}

fn origin(skill: &ProjectInstalledSkill) -> ProjectOrigin {
    match skill.origin {
        ProjectSkillOrigin::Central => ProjectOrigin::Central,
        ProjectSkillOrigin::Project => ProjectOrigin::Project,
    }
}

/// The switch as a card draws it.
pub fn toggle(switch: Switch) -> PlatformToggle {
    let (hint, enabled) = (switch.hint(), switch.enabled());
    PlatformToggle::new(switch.platform, switch.state)
        .icon_id(switch.icon)
        .enabled(enabled)
        .hint(hint)
}

#[cfg(test)]
mod tests;
