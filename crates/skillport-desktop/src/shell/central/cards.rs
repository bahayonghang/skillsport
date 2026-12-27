use super::*;
use crate::ui::skill_card::{
    repo_color_index, CardCore, CardGroup, CentralBuilder, CentralCard, LinkedProject, PlatformRef,
    PlatformToggle, UpdateState, UpdateStatus, UNKNOWN_REPO_COLOR,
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
    mut core: CardCore,
    platforms: &HashMap<String, PlatformRef>,
    destinations: &[PlatformToggleTarget],
    toggling: &HashSet<(String, String)>,
) -> CentralCard {
    let skill = &row.skill;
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
    Plain(Vec<CentralItem>),
    Groups(Vec<(String, Title, Vec<CentralItem>)>),
}

impl Cards {
    pub(super) fn initial(rows: Vec<(usize, CardCore)>, build: CentralBuilder) -> Self {
        Self::Plain(
            rows.into_iter()
                .map(|(index, core)| CentralItem {
                    core,
                    index,
                    build: build.clone(),
                })
                .collect(),
        )
    }

    pub fn install(
        self,
        list: &mut CardList<CentralItem>,
        cx: &mut Context<CardList<CentralItem>>,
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

/// Bind row indices to this generation and the current platform state, even
/// when the initial sort completed before the window existed.
pub(super) fn builder(
    library: Arc<Library>,
    platforms: HashMap<String, PlatformRef>,
    destinations: Vec<PlatformToggleTarget>,
    toggling: HashSet<(String, String)>,
) -> CentralBuilder {
    Arc::new(move |index, core| {
        card(
            &library.rows[index],
            core,
            &platforms,
            &destinations,
            &toggling,
        )
    })
}

pub(super) fn prepare(
    library: &Library,
    view: &View,
    build: CentralBuilder,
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
            .map(|&index| CentralItem {
                core: library.rows[index].card_core(),
                index,
                build: build.clone(),
            })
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

impl CentralPage {
    /// The shell knows the content width before GPUI's first layout pass.
    /// Thereafter prepaint tracks splitter, facet and window changes.
    pub(in crate::shell) fn prime_width(
        &mut self,
        width: gpui::Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.width_primed {
            return;
        }
        let width = if self.facet_panel.read(cx).is_open(window, cx) {
            width - size::FACET_PANEL_W
        } else {
            width
        };
        self.list.update(cx, |list, _| list.prime_width(width));
        self.width_primed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::skill_card::Scenario;

    #[test]
    fn sorted_rows_use_their_own_platform_state_and_release_the_snapshot() {
        let row = |id: &str, shared: &[&str]| {
            let skill = serde_json::from_value(serde_json::json!({
                "id":id, "uid":id, "name":id, "file_path":"/fixture", "is_central":true,
                "scanned_at":"", "created_at":"", "updated_at":"", "is_source_unknown":false,
                "linked_agents":[], "shared_root_agents":shared, "tags":[]
            }))
            .unwrap();
            Row::new(skill, None, false)
        };
        let library = Arc::new(Library {
            rows: vec![row("z", &["claude-code"]), row("a", &[])],
            ..Library::default()
        });
        let snapshot = Arc::downgrade(&library);
        let build = builder(
            library.clone(),
            HashMap::new(),
            vec![PlatformToggleTarget {
                platform: PlatformRef::new("claude-code", "Claude Code"),
                icon_id: None,
            }],
            HashSet::from([("a".into(), "claude-code".into())]),
        );
        let first = central::InitialList::prepare(&library.rows, &library.tags);
        let initial = Cards::initial(first.rows, build.clone());
        let (_, cards) = prepare(&library, &View::parse(""), build);
        drop(library);
        let Cards::Plain(first) = initial else {
            panic!("unexpected startup groups")
        };
        let Cards::Plain(items) = cards else {
            panic!("unexpected groups")
        };
        assert_eq!(first.len(), items.len());
        for (item, key, state) in [
            (&items[0], "a", PlatformIconState::Busy),
            (&items[1], "z", PlatformIconState::Locked),
        ] {
            let model = item.model(i18n::Language::En);
            assert_eq!(model.key.as_ref(), key);
            assert_eq!(model.platform_toggles[0].state, state);
            assert_eq!(model.actions.len(), item.action_slots());
        }
        for (item, startup) in items.iter().zip(&first) {
            let current = item.model(i18n::Language::En);
            let early = startup.model(i18n::Language::En);
            assert_eq!(early.key, current.key);
            assert_eq!(
                early.platform_toggles[0].state,
                current.platform_toggles[0].state
            );
        }
        drop(first);
        drop(items);
        assert!(snapshot.upgrade().is_none());
    }
}
