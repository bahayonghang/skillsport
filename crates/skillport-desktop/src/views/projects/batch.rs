//! What the batch actions can do with the selected cards. A selection can mix
//! Central skills, installed or not, with skills of the project itself, so
//! each action takes the ones it applies to.

use std::collections::HashSet;

use gpui::SharedString;
use skillport_core::services::projects::{
    ProjectLinkType, ProjectSkillLocation, ProjectSkillOrigin, SkillLocationId,
};

use super::{native, switches::seen, Catalog, Switchboard};
use crate::models::projects::Seen;

/// A Central skill to install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picked {
    pub id: SharedString,
    pub name: SharedString,
}

/// A card to remove, with every location whatever the filter shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leaving {
    pub skill: String,
    pub name: SharedString,
    /// Each with its path.
    pub locations: Vec<(Seen, SharedString)>,
    /// The locations that are real directories: their files are deleted.
    pub losing: usize,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Chosen {
    pub install: Vec<Picked>,
    pub remove: Vec<Leaving>,
}

impl Switchboard {
    /// `keys`: the selected cards. Until Central was read, what is installed
    /// from it still counts as a Central skill.
    pub fn chosen(&self, catalog: Option<&Catalog>, keys: &[SharedString]) -> Chosen {
        let names = catalog.map(Catalog::names);
        let cards = self.cards();
        let mut chosen = Chosen::default();
        for key in keys {
            let installed = cards.get(key).copied();
            let name = match &names {
                Some(names) => names.get(key.as_ref()).map(|name| (*name).clone()),
                None => installed
                    .filter(|skill| skill.origin == ProjectSkillOrigin::Central)
                    .map(|skill| skill.name.clone().into()),
            };
            chosen.install.extend(name.map(|name| Picked {
                id: key.clone(),
                name,
            }));
            chosen.remove.extend(installed.map(|skill| {
                let locations = skill.locations.iter();
                let files =
                    |location: &&ProjectSkillLocation| location.link_type == ProjectLinkType::Copy;
                Leaving {
                    skill: skill.skill_id.clone(),
                    name: skill.name.clone().into(),
                    losing: locations.clone().filter(files).count(),
                    locations: locations
                        .map(|location| (seen(location), native(&location.path).into()))
                        .collect(),
                }
            }));
        }
        chosen
    }

    /// How many of these Central skills each of [`Self::slots`] skips, because
    /// the skill or something else is already there.
    pub fn taken(&self, skills: &[Picked]) -> Vec<usize> {
        let installed = self.layout().installed.iter();
        let installed: HashSet<_> = installed
            .filter(|skill| skill.origin == ProjectSkillOrigin::Central)
            .flat_map(|skill| {
                let locations = skill.locations.iter();
                locations.map(|location| (skill.skill_id.as_str(), &location.skills_dir))
            })
            .collect();
        let slots = self.slots().iter();
        slots
            .map(|slot| {
                let here = skills.iter().filter(|skill| {
                    installed.contains(&(skill.id.as_ref(), &*slot.dir))
                        || self.occupied(slot, &skill.id)
                });
                here.count()
            })
            .collect()
    }

    /// The card a location belongs to, by key.
    pub fn holder(&self, location: &SkillLocationId) -> Option<SharedString> {
        let mut skills = self.layout().installed.iter();
        let here = skills.find(|skill| skill.locations.iter().any(|l| l.id == *location));
        here.map(super::card_key)
    }
}
