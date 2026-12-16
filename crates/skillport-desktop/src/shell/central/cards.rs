use super::*;
use crate::ui::skill_card::{
    CardCore, CardGroup, LinkedProject, PlatformRef, UpdateState, UpdateStatus,
};
use crate::views::central::{Row, Title};
use skillport_core::db::SkillUpdateStatus;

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

fn card(row: &Row, names: &HashMap<String, String>) -> CentralCard {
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
        .map(|id| PlatformRef::new(id.clone(), names.get(id).unwrap_or(id).clone()))
        .collect();
    card.linked_projects = skill
        .linked_projects
        .iter()
        .map(|p| LinkedProject {
            project_id: p.project_id.clone().into(),
            path: p.path.clone().into(),
        })
        .collect();
    card.repository = skill.repository.as_ref().map(|repo| {
        if repo.is_unknown {
            t(c::unassignedSource)
        } else {
            repo.name.clone().into()
        }
    });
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
    names: &HashMap<String, String>,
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
            .map(|&i| card(&library.rows[i], names))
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
