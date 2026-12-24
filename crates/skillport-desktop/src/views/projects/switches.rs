//! The platform switches of a project: one per install location, for the
//! Grid cards and the locations dialog alike. Everything that does not depend
//! on the skill is prepared once, so that thousands of skills stay cheap.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::SharedString;
use skillport_core::services::projects::{
    ProjectInstallTarget, ProjectInstalledSkill, ProjectLinkType, ProjectLocationMember,
    ProjectOccupant, ProjectSkillLayout, ProjectSkillLocation, ProjectSkillOrigin, SkillsDirId,
};

use super::native;
use crate::i18n::{
    keys::{self, projects::removal, projects::switches as s},
    t, t_with,
};
use crate::models::projects::Seen;
use crate::ui::skill_card::PlatformRef;
use crate::ui::PlatformIconState;
use crate::views::platform_targets::{UNIVERSAL_REGISTRY, UNIVERSAL_TARGET_ID};

/// Why nothing in the project can be changed for now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lock {
    Write,
    Scan,
}

/// A directory of the project shown as one platform.
#[derive(Debug, Clone)]
pub struct Slot {
    /// The platform id in element ids and icons; [`UNIVERSAL_TARGET_ID`] for
    /// the shared directory.
    pub id: SharedString,
    pub name: SharedString,
    /// The names of all platforms that use the directory.
    pub members: SharedString,
    pub path: SharedString,
    pub dir: Arc<SkillsDirId>,
    /// The platform an install here is recorded for.
    pub writer: String,
    /// The index in [`ProjectSkillLayout::targets`].
    target: usize,
}

/// One place a skill is removed from, and what that does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub seen: Seen,
    pub platform: SharedString,
    pub members: SharedString,
    pub path: SharedString,
    pub consequences: Vec<SharedString>,
    /// More than a link to Central on a platform the user sees: ask first.
    pub ask: bool,
}

/// What a click does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    Install(Arc<SkillsDirId>),
    Remove(Place),
    /// Something else is there; the switch says what.
    Blocked,
}

/// One location of one skill.
#[derive(Debug, Clone)]
pub struct Switch {
    pub platform: PlatformRef,
    /// The platform whose icon it wears.
    pub icon: SharedString,
    pub members: SharedString,
    pub path: SharedString,
    pub state: PlatformIconState,
    /// What is there, and why the switch cannot be used now.
    pub status: SharedString,
    pub op: Op,
    locked: bool,
}

impl Switch {
    pub fn enabled(&self) -> bool {
        !self.locked && self.op != Op::Blocked && self.state != PlatformIconState::Busy
    }

    pub fn installed(&self) -> bool {
        matches!(self.op, Op::Remove(_))
    }

    /// The tooltip and accessible name: every platform, then the state.
    pub fn hint(&self) -> SharedString {
        let args = [
            ("platforms", self.members.as_ref()),
            ("state", self.status.as_ref()),
        ];
        t_with(s::label, &args)
    }
}

/// The states a switch can be in, with the reason of the current lock.
struct Texts {
    free: SharedString,
    linked: SharedString,
    copy: SharedString,
    busy: SharedString,
    occupied: [SharedString; 4],
    wait: Option<SharedString>,
}

/// Every install location of one project, as the page names it.
pub struct Switchboard {
    layout: Arc<ProjectSkillLayout>,
    slots: Vec<Slot>,
    pending: HashSet<(String, SkillsDirId)>,
    texts: Texts,
}

fn with_detail(state: &SharedString, detail: &SharedString) -> SharedString {
    t_with(s::stateWith, &[("state", state), ("detail", detail)])
}

fn names(members: &[ProjectLocationMember]) -> SharedString {
    let names: Vec<_> = members.iter().map(|m| m.display_name.as_str()).collect();
    names.join(", ").into()
}

fn universal(members: &[ProjectLocationMember]) -> bool {
    let known = |id: &str| UNIVERSAL_REGISTRY.iter().any(|agent| agent.id == id);
    members.iter().any(|member| known(&member.agent_id))
}

fn slots(targets: &[ProjectInstallTarget]) -> Vec<Slot> {
    let mut slots: Vec<Slot> = Vec::new();
    for (index, target) in targets.iter().enumerate().filter(|(_, t)| t.visible()) {
        let shared =
            universal(&target.members) && slots.iter().all(|s| s.id != UNIVERSAL_TARGET_ID);
        let members = names(&target.members);
        let slot = Slot {
            id: if shared {
                UNIVERSAL_TARGET_ID.into()
            } else {
                target.writer_agent_id.clone().into()
            },
            name: if shared {
                t(keys::platformTargets::universalShortLabel)
            } else {
                members.clone()
            },
            members,
            path: native(&target.path).into(),
            dir: Arc::new(target.id.clone()),
            writer: target.writer_agent_id.clone(),
            target: index,
        };
        // The shared directory comes first, as in the sidebar.
        slots.insert(if shared { 0 } else { slots.len() }, slot);
    }
    slots
}

impl Switchboard {
    /// `pending`: the skills and directories being written to.
    pub fn new(
        layout: Arc<ProjectSkillLayout>,
        lock: Option<Lock>,
        pending: HashSet<(String, SkillsDirId)>,
    ) -> Self {
        let wait = lock.map(|lock| match lock {
            Lock::Write => t(s::waitWrite),
            Lock::Scan => t(s::waitScan),
        });
        let locked = |state: SharedString| match &wait {
            Some(reason) => with_detail(&state, reason),
            None => state,
        };
        let texts = Texts {
            free: locked(t(s::free)),
            linked: t(s::linked),
            copy: t(s::copy),
            busy: t(s::busy),
            occupied: [
                t(s::occupiedSkill),
                t(s::occupiedDirectory),
                t(s::occupiedLink),
                t(s::occupiedFile),
            ],
            wait,
        };
        Self {
            slots: slots(&layout.targets),
            layout,
            pending,
            texts,
        }
    }

    pub fn layout(&self) -> &Arc<ProjectSkillLayout> {
        &self.layout
    }

    /// The locations every Central skill can be installed into.
    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    pub fn lock_reason(&self) -> Option<SharedString> {
        self.texts.wait.clone()
    }

    pub fn location_count(&self) -> usize {
        self.layout
            .installed
            .iter()
            .map(|s| s.locations.len())
            .sum()
    }

    /// The card of the Central skill, or of the project's own one, by key.
    pub fn installed(&self, key: &str) -> Option<&ProjectInstalledSkill> {
        let mut skills = self.layout.installed.iter();
        skills.find(|skill| super::card_key(skill).as_ref() == key)
    }

    /// Every card by key, for looking up many.
    pub(super) fn cards(&self) -> HashMap<SharedString, &ProjectInstalledSkill> {
        let skills = self.layout.installed.iter();
        skills
            .map(|skill| (super::card_key(skill), skill))
            .collect()
    }

    /// One switch per location, first those every skill has. A location on a
    /// hidden platform or in an old directory only has one while it is used.
    pub fn switches(
        &self,
        skill_id: &str,
        installed: Option<&ProjectInstalledSkill>,
    ) -> Vec<Switch> {
        let locations = installed.map_or(&[][..], |skill| &skill.locations);
        let mut switches: Vec<Switch> = self
            .slots
            .iter()
            .map(
                |slot| match locations.iter().find(|l| l.skills_dir == *slot.dir) {
                    Some(location) => self.used(skill_id, location, slot_ref(slot)),
                    None => self.free(skill_id, slot),
                },
            )
            .collect();
        for location in locations.iter().filter(|l| self.slot(l).is_none()) {
            let platform = extra_ref(location, |id| {
                switches
                    .iter()
                    .any(|switch| switch.platform.id.as_ref() == id)
            });
            switches.push(self.used(skill_id, location, platform));
        }
        switches
    }

    /// Whether every switch of a Central skill that is not installed is free,
    /// as [`Self::switches`] has them for a name nothing is known about.
    pub(super) fn all_free(&self, skill_id: &str) -> bool {
        self.slots.iter().all(|slot| {
            let target = &self.layout.targets[slot.target];
            target.occupant(skill_id).is_none() && !self.busy(skill_id, &slot.dir)
        })
    }

    /// Whether something else is where `slot` would have a Central skill.
    pub(super) fn occupied(&self, slot: &Slot, skill_id: &str) -> bool {
        let target = &self.layout.targets[slot.target];
        target.occupant(skill_id).is_some()
    }

    /// The platforms a skill is installed on, in the order of its switches.
    pub fn platforms(&self, skill: &ProjectInstalledSkill) -> Vec<PlatformRef> {
        let switches = self.places(skill).into_iter();
        switches.map(|(platform, _)| platform).collect()
    }

    /// Everything that goes when `skill` is removed from the project.
    pub fn removal(&self, skill: &ProjectInstalledSkill) -> Vec<Place> {
        let places = self.places(skill).into_iter();
        places
            .map(|(platform, location)| self.place(skill.origin, location, platform.name))
            .collect()
    }

    fn places<'a>(
        &self,
        skill: &'a ProjectInstalledSkill,
    ) -> Vec<(PlatformRef, &'a ProjectSkillLocation)> {
        let mut places: Vec<(PlatformRef, &ProjectSkillLocation)> = Vec::new();
        for slot in &self.slots {
            let here = skill.locations.iter().find(|l| l.skills_dir == *slot.dir);
            places.extend(here.map(|location| (slot_ref(slot), location)));
        }
        for location in skill.locations.iter().filter(|l| self.slot(l).is_none()) {
            let platform = extra_ref(location, |id| {
                places.iter().any(|(p, _)| p.id.as_ref() == id)
            });
            places.push((platform, location));
        }
        places
    }

    /// The filter rows a skill belongs to, as indexes into [`Self::slots`];
    /// the index after the last one stands for the platforms not shown. An
    /// old directory belongs to the row its platform is in.
    pub(super) fn homes(&self, skill: &ProjectInstalledSkill) -> Vec<usize> {
        let mut homes = Vec::with_capacity(1);
        for location in &skill.locations {
            let home = self.slot(location).or_else(|| {
                let shown = |id: &str| {
                    let mut members = location.members.iter();
                    members.any(|member| member.visible && member.agent_id == id)
                };
                self.slots.iter().position(|slot| {
                    let target = &self.layout.targets[slot.target];
                    target.members.iter().any(|member| shown(&member.agent_id))
                })
            });
            let home = home.unwrap_or(self.slots.len());
            if !homes.contains(&home) {
                homes.push(home);
            }
        }
        homes
    }

    fn slot(&self, location: &ProjectSkillLocation) -> Option<usize> {
        self.slots
            .iter()
            .position(|slot| *slot.dir == location.skills_dir)
    }

    fn free(&self, skill_id: &str, slot: &Slot) -> Switch {
        let occupant = self.layout.targets[slot.target].occupant(skill_id);
        let (state, status, op) = match occupant {
            _ if self.busy(skill_id, &slot.dir) => (
                PlatformIconState::Busy,
                self.texts.busy.clone(),
                Op::Install(slot.dir.clone()),
            ),
            None => (
                PlatformIconState::Uninstalled,
                self.texts.free.clone(),
                Op::Install(slot.dir.clone()),
            ),
            Some(occupant) => {
                let text = match occupant {
                    ProjectOccupant::ProjectSkill => 0,
                    ProjectOccupant::Directory => 1,
                    ProjectOccupant::Link => 2,
                    ProjectOccupant::File => 3,
                };
                let status = self.texts.occupied[text].clone();
                (PlatformIconState::Occupied, status, Op::Blocked)
            }
        };
        Switch {
            platform: slot_ref(slot),
            icon: slot.id.clone(),
            members: slot.members.clone(),
            path: slot.path.clone(),
            state,
            status,
            op,
            locked: self.texts.wait.is_some(),
        }
    }

    fn used(
        &self,
        skill_id: &str,
        location: &ProjectSkillLocation,
        platform: PlatformRef,
    ) -> Switch {
        let busy = self.busy(skill_id, &location.skills_dir);
        let mut status = match location.link_type {
            _ if busy => self.texts.busy.clone(),
            ProjectLinkType::Symlink => self.texts.linked.clone(),
            ProjectLinkType::Copy => self.texts.copy.clone(),
        };
        if hidden(location) {
            status = with_detail(&status, &t(s::hidden));
        } else if self.slot(location).is_none() {
            status = with_detail(&status, &t(s::legacy));
        }
        if let Some(reason) = self.texts.wait.as_ref().filter(|_| !busy) {
            status = with_detail(&status, reason);
        }
        let place = self.place(ProjectSkillOrigin::Central, location, platform.name.clone());
        let icon = match self.slot(location) {
            Some(slot) => self.slots[slot].id.clone(),
            None => first_member(location).to_owned().into(),
        };
        Switch {
            platform,
            icon,
            members: place.members.clone(),
            path: native(directory(&location.path)).into(),
            state: if busy {
                PlatformIconState::Busy
            } else {
                PlatformIconState::Installed
            },
            status,
            op: Op::Remove(place),
            locked: self.texts.wait.is_some(),
        }
    }

    fn busy(&self, skill_id: &str, dir: &SkillsDirId) -> bool {
        // Nothing is pending most of the time, and this runs per switch.
        !self.pending.is_empty() && self.pending.contains(&(skill_id.to_owned(), dir.clone()))
    }

    fn place(
        &self,
        origin: ProjectSkillOrigin,
        location: &ProjectSkillLocation,
        platform: SharedString,
    ) -> Place {
        let hidden = hidden(location);
        let link = location.link_type == ProjectLinkType::Symlink;
        let own = origin == ProjectSkillOrigin::Project;
        let mut consequences = vec![t(match (link, own) {
            (true, _) => removal::link,
            (false, true) => removal::own,
            (false, false) => removal::copy,
        })];
        if hidden {
            consequences.push(t(removal::hidden));
        }
        Place {
            seen: seen(location),
            platform,
            members: names(&location.members),
            path: native(&location.path).into(),
            consequences,
            ask: own || !link || hidden,
        }
    }
}

pub(super) fn seen(location: &ProjectSkillLocation) -> Seen {
    Seen {
        location: location.id.clone(),
        link_type: location.link_type,
    }
}

fn hidden(location: &ProjectSkillLocation) -> bool {
    !location.members.iter().any(|member| member.visible)
}

/// The skills directory a location is in.
fn directory(path: &str) -> &str {
    path.rfind(['/', '\\']).map_or(path, |end| &path[..end])
}

fn first_member(location: &ProjectSkillLocation) -> &str {
    let first = location.members.first();
    first.map_or("unknown", |member| member.agent_id.as_str())
}

fn slot_ref(slot: &Slot) -> PlatformRef {
    PlatformRef::new(slot.id.clone(), slot.name.clone())
}

/// A location without a slot goes by its first platform; `taken` ids get a
/// suffix, because an old directory can belong to a platform with a switch.
fn extra_ref(location: &ProjectSkillLocation, taken: impl Fn(&str) -> bool) -> PlatformRef {
    let id = first_member(location);
    let free = (2..).map(|n| format!("{id}-{n}"));
    let mut ids = std::iter::once(id.to_owned()).chain(free);
    let id = ids.find(|id| !taken(id)).expect("endless ids");
    PlatformRef::new(id, names(&location.members))
}
