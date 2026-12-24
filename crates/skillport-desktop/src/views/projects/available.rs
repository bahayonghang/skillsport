//! The Central skills a project does not have. That can be all of Central, so
//! what does not depend on the project is prepared once per library, and the
//! cards without anything in their way share their switches.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::SharedString;
use skillport_core::ipc_error::IpcError;
use skillport_core::services::projects::ProjectSkillOrigin;

use super::{toggle, Group, Switchboard};
use crate::ui::skill_card::{CardCore, PlatformToggle, ProjectCard, ProjectOrigin};
use crate::views::central::Row;

struct Entry {
    id: SharedString,
    name: SharedString,
    description: Option<SharedString>,
    /// Name and description in lower case, a line each.
    search: String,
}

/// The skills of the Central library by name.
pub struct Catalog {
    entries: Vec<Entry>,
    /// Where each skill is in `entries`, by id.
    index: HashMap<SharedString, usize>,
}

impl Catalog {
    pub fn new(rows: &[Row]) -> Self {
        let mut entries: Vec<_> = rows
            .iter()
            .map(|row| {
                let (name, about) = (&row.skill.name, row.skill.description.as_deref());
                let lower = name.to_lowercase();
                let search = format!("{lower}\n{}", about.unwrap_or_default().to_lowercase());
                let entry = Entry {
                    id: row.skill.id.clone().into(),
                    name: name.clone().into(),
                    description: about.map(|about| about.to_owned().into()),
                    search,
                };
                (lower, entry)
            })
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)));
        let entries: Vec<_> = entries.into_iter().map(|(_, entry)| entry).collect();
        let ids = entries.iter().map(|entry| entry.id.clone());
        let index = ids.zip(0..).collect();
        Self { entries, index }
    }

    pub fn name(&self, id: &str) -> Option<&SharedString> {
        self.index.get(id).map(|at| &self.entries[*at].name)
    }
}

/// The Central library as far as it could be read.
pub enum CentralSkills {
    Loading,
    Failed(IpcError),
    Ready(Arc<Catalog>),
}

/// `query` is trimmed and in lower case.
pub(super) fn group(board: &Switchboard, central: &CentralSkills, query: &str) -> Option<Group> {
    let catalog = match central {
        CentralSkills::Loading => return Some(Group::Loading),
        CentralSkills::Failed(error) => return Some(Group::Failed(error.clone())),
        CentralSkills::Ready(catalog) => catalog,
    };
    let installed = board.layout().installed.iter();
    let installed: HashSet<&str> = installed
        .filter(|skill| skill.origin == ProjectSkillOrigin::Central)
        .map(|skill| skill.skill_id.as_str())
        .collect();
    let mut missing = catalog
        .entries
        .iter()
        .filter(|entry| !installed.contains(entry.id.as_ref()))
        .peekable();
    missing.peek()?;
    let switches = |id: &str| -> Arc<[PlatformToggle]> {
        let switches = board.switches(id, None);
        switches.into_iter().map(toggle).collect()
    };
    let free = catalog
        .entries
        .iter()
        .find(|entry| board.all_free(&entry.id));
    let free = free.map(|entry| switches(&entry.id));
    let cards = missing
        .filter(|entry| query.is_empty() || entry.search.contains(query))
        .map(|entry| {
            let mut core = CardCore::new(entry.id.clone(), entry.name.clone());
            core.description = entry.description.clone();
            let mut card = ProjectCard::new(core, ProjectOrigin::Available);
            card.switches = match &free {
                Some(free) if board.all_free(&entry.id) => free.clone(),
                _ => switches(&entry.id),
            };
            card
        });
    Some(Group::of(cards.collect()))
}
