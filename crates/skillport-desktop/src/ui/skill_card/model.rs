//! The render model and the per-scenario mapping (1.x `toModel`, plus the
//! pure rules of `SkillCardMeta`, `SkillCardBadges`, `SkillCardDenseRow` and
//! `centralSkillCardStatus`). The renderer reads only [`CardModel`]; it never
//! branches on the scenario.

mod chips;
pub use chips::{
    install_dots, path_basename, placement_status, platform_origin, platform_source_chip,
    project_chips, rank_stat, recent_stat, repo_color_index, unique_projects, update_chip,
    usage_chip, UNKNOWN_REPO_COLOR,
};

use gpui::SharedString;

use super::columns::ListColumn;
use super::scenario::{
    CardCore, CentralAction, CentralCard, CollectionAction, CollectionCard, MarketplaceAction,
    MarketplaceCard, PlacementState, PlatformAction, PlatformCard, PlatformRef, PlatformToggle,
    ProjectAction, ProjectCard, ProjectOrigin, Scenario, SkillsCliAction, SkillsCliCard,
    SourceKind, UpdateStatus, VaultAction, VaultCard,
};
use crate::i18n::{catalog, keys, Key, Language};
use crate::ui::{IconName, PlatformIconState, Tone};

/// The glyphs a card uses, by meaning. `IconName` is neither `Copy` nor
/// comparable, so the model names glyphs here and the renderer maps them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardGlyph {
    Tags,
    Plus,
    Minus,
    Delete,
    Close,
    ArrowDown,
    TriangleAlert,
    CircleX,
    Info,
    Folder,
    FolderOpen,
    /// Installed from Central Skills.
    Central,
    /// Installed by the Skills CLI.
    SkillsCli,
    /// A Claude Code plugin source.
    Plugin,
    ReadOnly,
    /// Manage links.
    Links,
}

impl CardGlyph {
    pub fn icon(self) -> IconName {
        match self {
            CardGlyph::Plus => IconName::Plus,
            CardGlyph::Tags => IconName::Settings,
            CardGlyph::Minus => IconName::Minus,
            CardGlyph::Delete => IconName::Delete,
            CardGlyph::Close => IconName::Close,
            CardGlyph::ArrowDown => IconName::ArrowDown,
            CardGlyph::TriangleAlert => IconName::TriangleAlert,
            CardGlyph::CircleX => IconName::CircleX,
            CardGlyph::Info => IconName::Info,
            CardGlyph::Folder => IconName::Folder,
            CardGlyph::FolderOpen => IconName::FolderOpen,
            CardGlyph::Central => IconName::Globe,
            CardGlyph::SkillsCli => IconName::SquareTerminal,
            CardGlyph::Plugin => IconName::Frame,
            CardGlyph::ReadOnly => IconName::Eye,
            CardGlyph::Links => IconName::Network,
        }
    }
}

/// Install dots drawn before the count replaces them (`DESIGN.md`).
pub const MAX_DOTS: usize = 6;
/// Tags drawn before "+N" in List view (`DESIGN.md`).
pub const MAX_TAGS: usize = 2;
/// Tags drawn before "+N" in Grid view.
pub const MAX_GRID_TAGS: usize = 3;
/// Platform icons in the grid footer before "+N".
pub const MAX_PLATFORM_ICONS: usize = 6;

/// A wash chip: status, source or meta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chip {
    pub tone: Tone,
    pub label: SharedString,
    pub icon: Option<CardGlyph>,
    pub tooltip: Option<SharedString>,
    /// Machine-readable value (repository, publisher): code type.
    pub mono: bool,
}

impl Chip {
    pub(super) fn new(tone: Tone, label: impl Into<SharedString>, icon: Option<CardGlyph>) -> Self {
        Self {
            tone,
            label: label.into(),
            icon,
            tooltip: None,
            mono: false,
        }
    }

    pub(super) fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub(super) fn mono(mut self) -> Self {
        self.mono = true;
        self
    }
}

/// A usage figure of a platform card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stat {
    pub label: SharedString,
    /// The full figure and the period it covers.
    pub tooltip: SharedString,
    /// `false` = loaded, but no call on record: drawn muted.
    pub recorded: bool,
}

/// The description line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub text: SharedString,
    /// The text is a cached AI summary (labelled as such).
    pub ai: bool,
    /// A path: code type.
    pub mono: bool,
}

/// One action button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionSpec<A> {
    pub action: A,
    pub icon: CardGlyph,
    /// Accessible name and tooltip, naming the skill.
    pub label: SharedString,
    pub enabled: bool,
    /// Shows a spinner instead of the glyph.
    pub busy: bool,
    pub danger: bool,
    /// Replaces the label as the tooltip (why it is disabled).
    pub tooltip: Option<SharedString>,
}

impl<A> ActionSpec<A> {
    fn new(action: A, icon: CardGlyph, label: SharedString) -> Self {
        Self {
            action,
            icon,
            label,
            enabled: true,
            busy: false,
            danger: false,
            tooltip: None,
        }
    }

    fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

/// Install dots: up to [`MAX_DOTS`] dots, else a count; the tooltip lists
/// every platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dots {
    None,
    Dots(usize),
    Count(usize),
}

/// Everything a card draws, already localized.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardModel<A> {
    pub key: SharedString,
    pub name: SharedString,
    /// Hovering the name or the description shows all of it. Off in Central,
    /// whose behaviour 2.6 leaves alone.
    pub full_text_tooltips: bool,
    pub summary: Option<Summary>,
    /// Right after the name (list) / in the footer (grid).
    pub source: Option<Chip>,
    /// Optional repository color dot bucket for the grid footer.
    pub source_dot: Option<usize>,
    /// The row cannot be managed; shown in both presentations.
    pub read_only: Option<Chip>,
    /// Further meta chips (usage, projects), drawn in Grid.
    pub chips: Vec<Chip>,
    /// Calls in the last 30 days; `None` = not loaded.
    pub recent: Option<Stat>,
    /// Rank and calls over all recorded history; `None` = not loaded.
    pub rank: Option<Stat>,
    pub status: Option<Chip>,
    pub tags: Vec<SharedString>,
    /// Optional quick `+` add-tag action in the grid tag row.
    pub add_tag: Option<A>,
    pub platforms: Vec<PlatformRef>,
    /// Interactive platform toggles in the grid footer (Central, project).
    pub platform_toggles: Vec<PlatformToggle>,
    /// What the grid's +N opens. Without it the badge only names the
    /// platforms it stands for, as in Central.
    pub all_platforms: Option<SharedString>,
    /// Action buttons, the primary one first. The primary one is always
    /// shown; the rest appear on hover / focus / selection.
    pub actions: Vec<ActionSpec<A>>,
    /// Run by clicking the name or pressing Enter.
    pub detail: Option<A>,
    /// Whether the card takes part in multi-selection.
    pub selectable: bool,
}

impl<A> CardModel<A> {
    fn new(core: &CardCore) -> Self {
        Self {
            key: core.key.clone(),
            name: core.name.clone(),
            full_text_tooltips: true,
            summary: summary(core),
            source: None,
            source_dot: None,
            read_only: None,
            chips: Vec::new(),
            recent: None,
            rank: None,
            status: None,
            tags: Vec::new(),
            add_tag: None,
            platforms: Vec::new(),
            platform_toggles: Vec::new(),
            all_platforms: None,
            actions: Vec::new(),
            detail: None,
            selectable: false,
        }
    }

    pub fn dots(&self) -> Dots {
        install_dots(self.platforms.len())
    }

    /// Mark every action unavailable (a job on this skill is running).
    pub fn set_busy(&mut self) {
        for action in &mut self.actions {
            action.enabled = false;
        }
        for toggle in &mut self.platform_toggles {
            if toggle.state != PlatformIconState::Locked {
                toggle.state = PlatformIconState::Busy;
            }
        }
    }
}

/// The AI summary when it has text, else the description (1.x: blank AI
/// summaries are ignored).
pub fn summary(core: &CardCore) -> Option<Summary> {
    let ai = core
        .ai_summary
        .as_ref()
        .map(|text| text.trim())
        .filter(|text| !text.is_empty());
    match ai {
        Some(text) => Some(Summary {
            text: SharedString::from(text.to_string()),
            ai: true,
            mono: false,
        }),
        None => core
            .description
            .as_ref()
            .filter(|text| !text.trim().is_empty())
            .map(|text| Summary {
                text: text.clone(),
                ai: false,
                mono: false,
            }),
    }
}

/// The first `max` items and how many are left over ("+N").
pub fn visible<T>(items: &[T], max: usize) -> (&[T], usize) {
    let shown = items.len().min(max);
    (&items[..shown], items.len() - shown)
}

fn named(language: Language, key: Key, name: &str) -> SharedString {
    catalog().t_with(language, key, &[("name", name)])
}

impl Scenario for CentralCard {
    type Action = CentralAction;

    const LIST_COLUMNS: &'static [ListColumn] =
        &[ListColumn::Tags, ListColumn::Installs, ListColumn::Status];
    const FIXED_COLUMNS: bool = true;

    fn action_slots(&self) -> usize {
        Self::ACTION_SLOTS
    }

    fn core(&self) -> &CardCore {
        &self.core
    }

    fn model(&self, language: Language) -> CardModel<CentralAction> {
        let name = self.core.name.as_ref();
        let mut model = CardModel::new(&self.core);
        model.selectable = true;
        model.detail = Some(CentralAction::Detail);
        model.full_text_tooltips = false;
        model.add_tag = Some(CentralAction::Tags);
        model.tags = self.tags.clone();
        model.platforms = self.installed.clone();
        model.platform_toggles = self.platform_toggles.clone();
        let unknown_source = self.repository_color == Some(UNKNOWN_REPO_COLOR);
        model.source = self.repository.as_ref().map(|repo| {
            let chip = Chip::new(Tone::Neutral, repo.clone(), None);
            if unknown_source {
                chip
            } else {
                chip.mono()
            }
        });
        model.source_dot = self
            .repository_color
            .or_else(|| self.repository.as_ref().map(|repo| repo_color_index(repo)));
        model.status = self
            .update
            .as_ref()
            .and_then(|update| update_chip(update, language));
        model.chips.extend(usage_chip(self.usage_30d, language));
        model
            .chips
            .extend(project_chips(&self.linked_projects, language));

        let can_update = self
            .update
            .as_ref()
            .is_some_and(|u| u.status == UpdateStatus::UpdateAvailable && !u.updating);
        let mut update = ActionSpec::new(
            CentralAction::Update,
            CardGlyph::ArrowDown,
            named(language, keys::central::updateSkillLabel, name),
        );
        update.enabled = can_update;
        update.busy = self.update.as_ref().is_some_and(|u| u.updating);
        if !can_update {
            update.tooltip = Some(
                self.update
                    .as_ref()
                    .and_then(|u| u.error.clone())
                    .unwrap_or_else(|| catalog().t(language, keys::central::checkUpdatesFirst)),
            );
        }
        model.actions = vec![
            ActionSpec::new(
                CentralAction::InstallTo,
                CardGlyph::Plus,
                named(language, keys::central::installLabel, name),
            ),
            update,
            ActionSpec::new(
                CentralAction::UninstallFromPlatforms,
                CardGlyph::Minus,
                named(language, keys::central::uninstallFromPlatformsLabel, name),
            ),
            ActionSpec::new(
                CentralAction::Tags,
                CardGlyph::Tags,
                catalog().t(language, keys::central::cardTagAdd),
            ),
            ActionSpec::new(
                CentralAction::Delete,
                CardGlyph::Delete,
                named(language, keys::central::deleteSkillLabel, name),
            )
            .danger(),
        ];
        model
    }
}

impl Scenario for PlatformCard {
    type Action = PlatformAction;

    const LIST_COLUMNS: &'static [ListColumn] = &[ListColumn::Recent, ListColumn::Rank];

    fn action_slots(&self) -> usize {
        if self.selection_disabled() {
            0
        } else {
            2
        }
    }

    fn selection_disabled(&self) -> bool {
        self.read_only || self.source_kind == SourceKind::Plugin
    }

    fn core(&self) -> &CardCore {
        &self.core
    }

    fn model(&self, language: Language) -> CardModel<PlatformAction> {
        let c = catalog();
        let name = self.core.name.as_ref();
        let mut model = CardModel::new(&self.core);
        model.selectable = !self.selection_disabled();
        model.detail = Some(PlatformAction::Detail);
        let category = platform_source_chip(self, language);
        let mut says_read_only = self.source_kind == SourceKind::Plugin;
        model.source = Some(match &self.repository {
            Some(repository) => {
                says_read_only = false;
                model.source_dot = Some(repo_color_index(repository));
                let how = category.tooltip.as_ref().unwrap_or(&category.label);
                Chip::new(Tone::Neutral, repository.clone(), None)
                    .mono()
                    .tooltip(format!("{repository} · {how}"))
            }
            None => category,
        });
        if self.selection_disabled() && !says_read_only {
            model.read_only = Some(Chip::new(
                Tone::Info,
                c.t(language, keys::platform::readOnly),
                Some(CardGlyph::ReadOnly),
            ));
        }
        model.recent = self.usage_30d.map(|calls| recent_stat(calls, language));
        model.rank = self.lifetime.map(|usage| rank_stat(usage, language));
        if model.selectable {
            model.actions.push(ActionSpec::new(
                PlatformAction::InstallTo,
                CardGlyph::Plus,
                named(language, keys::central::installLabel, name),
            ));
            let label = c.t_with(
                language,
                keys::platform::uninstallFromLabel,
                &[("skill", name), ("platform", &self.platform.name)],
            );
            model
                .actions
                .push(ActionSpec::new(PlatformAction::Uninstall, CardGlyph::Close, label).danger());
        }
        model
    }
}

impl Scenario for ProjectCard {
    type Action = ProjectAction;

    const LIST_COLUMNS: &'static [ListColumn] = &[ListColumn::Installs];

    fn action_slots(&self) -> usize {
        match self.origin {
            ProjectOrigin::Central => 2,
            ProjectOrigin::Project | ProjectOrigin::Available => 1,
        }
    }

    fn core(&self) -> &CardCore {
        &self.core
    }

    fn model(&self, language: Language) -> CardModel<ProjectAction> {
        let c = catalog();
        let name = self.core.name.as_ref();
        let mut model = CardModel::new(&self.core);
        let source = match self.origin {
            ProjectOrigin::Central | ProjectOrigin::Available => Chip::new(
                Tone::Info,
                c.t(language, keys::platform::sourceCentral),
                Some(CardGlyph::Central),
            ),
            ProjectOrigin::Project => Chip::new(
                Tone::Neutral,
                c.t(language, keys::central::linkedProjectFallback),
                Some(CardGlyph::Folder),
            ),
        };
        model.source = Some(match &self.path {
            Some(path) => source.tooltip(path.clone()),
            None => source,
        });
        model.detail = Some(ProjectAction::Detail);
        model.selectable = true;
        model.platforms = self.installed.clone();
        if self.origin != ProjectOrigin::Project {
            model.platform_toggles = self.switches.to_vec();
            model.all_platforms = Some(named(language, keys::projects::switches::all, name));
            model.actions.push(ActionSpec::new(
                ProjectAction::Locations,
                CardGlyph::Plus,
                named(language, keys::central::installLabel, name),
            ));
        }
        if self.origin == ProjectOrigin::Available {
            return model;
        }
        let mut remove = ActionSpec::new(
            ProjectAction::Remove,
            CardGlyph::Close,
            named(language, keys::projects::removeSkillLabel, name),
        )
        .danger();
        if let Some(reason) = &self.lock {
            remove.enabled = false;
            remove.tooltip = Some(reason.clone());
        }
        model.actions.push(remove);
        model
    }
}

impl Scenario for VaultCard {
    type Action = VaultAction;

    const LIST_COLUMNS: &'static [ListColumn] = &[ListColumn::Status];

    fn action_slots(&self) -> usize {
        if self.central {
            1
        } else {
            2
        }
    }
    fn core(&self) -> &CardCore {
        &self.core
    }

    fn model(&self, language: Language) -> CardModel<VaultAction> {
        let c = catalog();
        let mut model = CardModel::new(&self.core);
        model.detail = Some(VaultAction::Detail);
        model.source = Some(Chip::new(
            Tone::Neutral,
            self.vault.clone(),
            Some(CardGlyph::Folder),
        ));
        if self.central {
            model.status = Some(Chip::new(
                Tone::Success,
                c.t(language, keys::common::alreadyCentral),
                Some(CardGlyph::Central),
            ));
        } else {
            model.actions.push(ActionSpec::new(
                VaultAction::Central,
                CardGlyph::Central,
                c.t(language, keys::common::installToCentral),
            ));
        }
        model.actions.push(ActionSpec::new(
            VaultAction::Platform,
            CardGlyph::ArrowDown,
            c.t(language, keys::common::installToPlatform),
        ));
        model
    }
}

impl Scenario for MarketplaceCard {
    type Action = MarketplaceAction;

    const LIST_COLUMNS: &'static [ListColumn] = &[ListColumn::Tags];

    fn action_slots(&self) -> usize {
        usize::from(self.installable)
    }

    fn core(&self) -> &CardCore {
        &self.core
    }

    fn model(&self, language: Language) -> CardModel<MarketplaceAction> {
        let mut model = CardModel::new(&self.core);
        model.detail = Some(MarketplaceAction::Detail);
        model.tags = self.tags.clone();
        model.source = self
            .publisher
            .as_ref()
            .map(|publisher| Chip::new(Tone::Neutral, publisher.clone(), None).mono());
        if self.installable {
            model.actions.push(ActionSpec::new(
                MarketplaceAction::Install,
                CardGlyph::ArrowDown,
                named(language, keys::skillCard::installLabel, &self.core.name),
            ));
        }
        model
    }
}

impl Scenario for SkillsCliCard {
    type Action = SkillsCliAction;

    const LIST_COLUMNS: &'static [ListColumn] = &[ListColumn::Installs, ListColumn::Status];

    fn action_slots(&self) -> usize {
        2
    }

    fn core(&self) -> &CardCore {
        &self.core
    }

    fn model(&self, language: Language) -> CardModel<SkillsCliAction> {
        let c = catalog();
        let name = self.core.name.as_ref();
        let mut model = CardModel::new(&self.core);
        model.selectable = true;
        model.detail = Some(SkillsCliAction::Detail);
        let path = self
            .path
            .as_ref()
            .map(|path| path.trim())
            .filter(|path| !path.is_empty())
            .map(|path| SharedString::from(path.to_string()))
            .unwrap_or_else(|| c.t(language, keys::skillsCli::pathUnknown));
        // The lock's relative path often repeats the name. Keep the
        // repository description in that case. Details retain both values.
        if path.as_ref() != name || model.summary.is_none() {
            model.summary = Some(Summary {
                text: path,
                ai: false,
                mono: true,
            });
        }
        model.platforms = self
            .placements
            .iter()
            .filter(|p| p.state == PlacementState::ManagedLink)
            .map(|p| p.platform.clone())
            .collect();
        let placement =
            placement_status(&self.placements).map(|s| chips::placement_chip(s, language));
        if self.update_available {
            model.status = Some(Chip::new(
                Tone::Warning,
                c.t(language, keys::skillsCli::updateAvailable),
                Some(CardGlyph::ArrowDown),
            ));
            model.chips.extend(placement);
        } else {
            model.status = placement;
        }
        let mut uninstall = ActionSpec::new(
            SkillsCliAction::Uninstall,
            CardGlyph::Delete,
            named(language, keys::skillsCli::uninstall, name),
        )
        .danger();
        if let Some(reason) = &self.uninstall_lock {
            uninstall.enabled = false;
            uninstall.tooltip = Some(reason.clone());
        }
        model.actions = vec![
            ActionSpec::new(
                SkillsCliAction::ManageLinks,
                CardGlyph::Links,
                named(language, keys::skillsCli::manageLinksLabel, name),
            ),
            uninstall,
        ];
        model
    }
}

impl Scenario for CollectionCard {
    type Action = CollectionAction;

    const LIST_COLUMNS: &'static [ListColumn] = &[];

    fn action_slots(&self) -> usize {
        2
    }

    fn core(&self) -> &CardCore {
        &self.core
    }

    fn model(&self, language: Language) -> CardModel<CollectionAction> {
        let name = self.core.name.as_ref();
        let mut model = CardModel::new(&self.core);
        model.detail = Some(CollectionAction::Detail);
        model.actions = vec![
            ActionSpec::new(
                CollectionAction::InstallTo,
                CardGlyph::Plus,
                named(language, keys::central::installLabel, name),
            ),
            ActionSpec::new(
                CollectionAction::Remove,
                CardGlyph::Close,
                named(language, keys::collection::removeSkillLabel, name),
            )
            .danger(),
        ];
        model
    }
}

#[cfg(test)]
mod tests;
