use super::*;
use crate::ui::skill_card::{
    repo_color_index, CardCore, CardGroup, LinkedProject, PlatformRef, PlatformToggle, UpdateState,
    UpdateStatus, UNKNOWN_REPO_COLOR,
};
use crate::ui::PlatformIconState;
use crate::views::central::{Row, Title};
use crate::views::platform_targets::matches_platform_slot;
use skillport_core::db::SkillUpdateStatus;

/// One platform button of the Grid footer. Every card shares its strings.
pub(super) struct PlatformToggleTarget {
    pub platform: PlatformRef,
    pub icon_id: Option<SharedString>,
}

pub(super) fn title(name: &Title) -> SharedString {
    t(match name {
        Title::All => v::groupByAll,
        Title::Name(name) => return name.clone().into(),
        Title::NoOwner => v::groupByUnknownOwner,
        Title::Local => v::groupByLocalRepos,
        Title::Unassigned => v::groupByUncategorized,
        Title::NoSource => c::unassignedSource,
        Title::Updates => v::groupByStatusNeedsUpdate,
        Title::Current => v::groupByStatusUpToDate,
        Title::Unknown => v::groupByStatusUnknown,
    })
}

fn card(
    row: &Row,
    platforms: &HashMap<String, PlatformRef>,
    destinations: &[PlatformToggleTarget],
    toggling: &HashSet<(String, String)>,
) -> CentralCard {
    let skill = &row.skill;
    let mut core = CardCore::new(skill.id.clone(), skill.name.clone());
    core.description = skill.description.clone().map(Into::into);
    let mut card = CentralCard::new(core);
    card.tags = skill
        .tags
        .iter()
        .filter(|tag| tag.id != "uncategorized")
        .map(|tag| tag.name.clone().into())
        .collect();
    card.installed = row
        .installed
        .iter()
        .map(|id| match platforms.get(id) {
            Some(platform) => platform.clone(),
            None => PlatformRef::new(id.clone(), id.clone()),
        })
        .collect();
    card.platform_toggles = destinations
        .iter()
        .map(|dest| {
            let matches = |ids: &[String]| {
                ids.iter()
                    .any(|other| matches_platform_slot(&dest.platform.id, other))
            };
            let is_busy = toggling
                .iter()
                .any(|(id, platform)| *id == skill.id && dest.platform.id == platform.as_str());
            let is_shared = matches(&skill.shared_root_agents);
            let is_linked = matches(&skill.linked_agents);
            let state = if is_busy {
                PlatformIconState::Busy
            } else if is_shared {
                PlatformIconState::Locked
            } else if is_linked {
                PlatformIconState::Installed
            } else {
                PlatformIconState::Uninstalled
            };
            let mut toggle = PlatformToggle::new(dest.platform.clone(), state);
            toggle.icon_id.clone_from(&dest.icon_id);
            toggle
        })
        .collect();
    card.linked_projects = skill
        .linked_projects
        .iter()
        .map(|p| LinkedProject {
            project_id: p.project_id.clone().into(),
            path: p.path.clone().into(),
        })
        .collect();
    let (repo_label, repo_color) = match skill.repository.as_ref() {
        Some(repo) if !repo.is_unknown => (
            SharedString::from(repo.name.clone()),
            repo_color_index(&repo.name),
        ),
        _ => (t(c::unassignedSource), UNKNOWN_REPO_COLOR),
    };
    card.repository = Some(repo_label);
    card.repository_color = Some(repo_color);
    card.update = row.status.map(|state| {
        UpdateState::new(match state {
            SkillUpdateStatus::UpToDate => UpdateStatus::UpToDate,
            SkillUpdateStatus::UpdateAvailable => UpdateStatus::UpdateAvailable,
            SkillUpdateStatus::Unsupported => UpdateStatus::Unsupported,
            SkillUpdateStatus::RemoteMissing => UpdateStatus::RemoteMissing,
            SkillUpdateStatus::Error => UpdateStatus::Error,
            SkillUpdateStatus::Cancelled => UpdateStatus::Cancelled,
        })
    });
    card
}

pub(super) enum Cards {
    Plain(Vec<CentralCard>),
    Groups(Vec<(String, Title, Vec<CentralCard>)>),
}

impl Cards {
    pub fn install(
        self,
        list: &mut CardList<CentralCard>,
        cx: &mut Context<CardList<CentralCard>>,
    ) {
        match self {
            Self::Plain(cards) => list.set_cards(cards, cx),
            Self::Groups(groups) => list.set_groups(
                groups
                    .into_iter()
                    .map(|(key, label, cards)| CardGroup::new(key, title(&label), cards))
                    .collect(),
                cx,
            ),
        }
    }
}

pub(super) fn prepare(
    library: &Library,
    view: &View,
    platforms: &HashMap<String, PlatformRef>,
    destinations: &[PlatformToggleTarget],
    toggling: &HashSet<(String, String)>,
) -> (Projection, Cards) {
    let projection = central::project(
        &library.rows,
        &library.tags,
        view,
        chrono::Utc::now().timestamp_millis(),
    );
    let cards = |indices: &[usize]| {
        indices
            .iter()
            .map(|&i| card(&library.rows[i], platforms, destinations, toggling))
            .collect()
    };
    let layout = if view.group == GroupByMode::None {
        Cards::Plain(cards(&projection.matches))
    } else {
        Cards::Groups(
            central::group(&library.rows, &projection.matches, view.group)
                .into_iter()
                .map(|group| (group.key, group.title, cards(&group.indices)))
                .collect(),
        )
    };
    (projection, layout)
}
