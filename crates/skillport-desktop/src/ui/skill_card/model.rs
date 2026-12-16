//! The render model and the per-scenario mapping (1.x `toModel`, plus the
//! pure rules of `SkillCardMeta`, `SkillCardBadges`, `SkillCardDenseRow` and
//! `centralSkillCardStatus`). The renderer reads only [`CardModel`]; it never
//! branches on the scenario.

use gpui::SharedString;

use super::scenario::{
    CardCore, CentralAction, CentralCard, CollectionAction, CollectionCard, InstallOrigin,
    LifetimeUsage, LinkType, LinkedProject, MarketplaceAction, MarketplaceCard, Placement,
    PlacementState, PlatformAction, PlatformCard, PlatformRef, ProjectAction, ProjectCard,
    ProjectOrigin, Scenario, SkillsCliAction, SkillsCliCard, SourceKind, UpdateState, UpdateStatus,
    VaultAction, VaultCard,
};
use crate::i18n::{catalog, keys, Key, Language};
use crate::ui::{IconName, Tone};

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
/// Tags drawn before "+N" (`DESIGN.md`).
pub const MAX_TAGS: usize = 2;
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
    fn new(tone: Tone, label: impl Into<SharedString>, icon: Option<CardGlyph>) -> Self {
        Self {
            tone,
            label: label.into(),
            icon,
            tooltip: None,
            mono: false,
        }
    }

    fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    fn mono(mut self) -> Self {
        self.mono = true;
        self
    }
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
    pub summary: Option<Summary>,
    /// Right after the name (list) / in the header (grid).
    pub source: Option<Chip>,
    /// Further meta chips (read-only, usage, projects, rank).
    pub chips: Vec<Chip>,
    pub status: Option<Chip>,
    pub tags: Vec<SharedString>,
    pub platforms: Vec<PlatformRef>,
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
            summary: summary(core),
            source: None,
            chips: Vec::new(),
            status: None,
            tags: Vec::new(),
            platforms: Vec::new(),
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

pub fn install_dots(count: usize) -> Dots {
    match count {
        0 => Dots::None,
        n if n <= MAX_DOTS => Dots::Dots(n),
        n => Dots::Count(n),
    }
}

/// Status chip for a Central update state (`DESIGN.md` "状态与徽章": updatable
/// and remote changes amber, failure rose). `None` when up to date or never
/// checked.
pub fn update_chip(update: &UpdateState, language: Language) -> Option<Chip> {
    let tr = |key| catalog().t(language, key);
    let (tone, key, icon) = match update.status {
        UpdateStatus::UpToDate | UpdateStatus::NotChecked => return None,
        UpdateStatus::UpdateAvailable => (
            Tone::Warning,
            keys::central::updateStatus::update_available,
            CardGlyph::ArrowDown,
        ),
        UpdateStatus::RemoteMissing => (
            Tone::Warning,
            keys::central::updateStatus::remote_missing,
            CardGlyph::TriangleAlert,
        ),
        UpdateStatus::Error => (
            Tone::Danger,
            keys::central::updateStatus::error,
            CardGlyph::CircleX,
        ),
        UpdateStatus::Checking => (
            Tone::Info,
            keys::central::updateStatus::checking,
            CardGlyph::Info,
        ),
        UpdateStatus::Unsupported => (
            Tone::Neutral,
            keys::central::updateStatus::unsupported,
            CardGlyph::Info,
        ),
        UpdateStatus::Cancelled => (
            Tone::Neutral,
            keys::central::updateStatus::cancelled,
            CardGlyph::Info,
        ),
    };
    let chip = Chip::new(tone, tr(key), Some(icon));
    Some(match &update.error {
        Some(error) => chip.tooltip(error.clone()),
        None => chip,
    })
}

/// The install origin of a platform row: the backend's `install_origin` when
/// present, else symlink -> Central, anything else -> standalone
/// (`platform-origin-classification.md`; a Skills CLI junction is not Central).
pub fn platform_origin(origin: Option<InstallOrigin>, link_type: LinkType) -> InstallOrigin {
    origin.unwrap_or(match link_type {
        LinkType::Symlink => InstallOrigin::Central,
        LinkType::Copy | LinkType::Native => InstallOrigin::Standalone,
    })
}

/// Source chip of a platform row. A plugin source replaces the origin and the
/// read-only chip (1.x merges them into one chip).
pub fn platform_source_chip(card: &PlatformCard, language: Language) -> Chip {
    let tr = |key| catalog().t(language, key);
    if card.source_kind == SourceKind::Plugin {
        return Chip::new(
            Tone::Info,
            tr(keys::platform::originPlugin),
            Some(CardGlyph::Plugin),
        );
    }
    let link = match card.link_type {
        LinkType::Symlink => keys::platform::sourceSymlinkLabel,
        LinkType::Copy | LinkType::Native => keys::platform::sourceCopyLabel,
    };
    let (tone, key, icon) = match platform_origin(card.install_origin, card.link_type) {
        InstallOrigin::Central => (
            Tone::Info,
            keys::platform::sourceCentral,
            CardGlyph::Central,
        ),
        InstallOrigin::SkillsCli => (
            Tone::Secondary,
            keys::platform::sourceSkillsCli,
            CardGlyph::SkillsCli,
        ),
        InstallOrigin::Standalone => (
            Tone::Neutral,
            keys::platform::sourceStandalone,
            CardGlyph::FolderOpen,
        ),
    };
    let label = tr(key);
    let tooltip = format!("{label} — {}", tr(link));
    Chip::new(tone, label, Some(icon)).tooltip(tooltip)
}

/// "N× · 30d" usage chip; `None` for 0 or unknown.
pub fn usage_chip(calls: Option<u32>, language: Language) -> Option<Chip> {
    let calls = calls.filter(|calls| *calls > 0)?;
    let count = calls.to_string();
    let c = catalog();
    let label = format!(
        "{} · {}",
        c.t_with(
            language,
            keys::skillUsage::badge::countShort,
            &[("count", &count)]
        ),
        c.t_with(
            language,
            keys::skillUsage::badge::periodShort,
            &[("days", "30")]
        ),
    );
    let tooltip = c.t_with(
        language,
        keys::skillUsage::badge::tooltip,
        &[("count", &count), ("days", "30")],
    );
    Some(Chip::new(Tone::Neutral, label, None).tooltip(tooltip))
}

/// Lifetime rank chip: `#N · count`, or "No record" when the rank is missing
/// or below 1.
pub fn rank_chip(usage: LifetimeUsage, language: Language) -> Chip {
    let c = catalog();
    match usage.rank.filter(|rank| *rank >= 1) {
        Some(rank) => {
            let (rank, count) = (rank.to_string(), usage.count.to_string());
            let args = [("rank", rank.as_str()), ("count", count.as_str())];
            Chip::new(Tone::Neutral, format!("#{rank} · {count}"), None).tooltip(c.t_with(
                language,
                keys::platform::usageRank::tooltip,
                &args,
            ))
        }
        None => Chip::new(
            Tone::Neutral,
            c.t(language, keys::platform::usageRank::noRecord),
            None,
        )
        .tooltip(c.t(language, keys::platform::usageRank::tooltipNoRecord)),
    }
}

/// Projects without duplicate ids, in order.
pub fn unique_projects(projects: &[LinkedProject]) -> Vec<&LinkedProject> {
    let mut seen = std::collections::HashSet::new();
    projects
        .iter()
        .filter(|project| seen.insert(project.project_id.clone()))
        .collect()
}

/// The last path segment (either separator), or `None` for a path of only
/// separators.
pub fn path_basename(path: &str) -> Option<&str> {
    path.split(['/', '\\']).rfind(|segment| !segment.is_empty())
}

/// Linked-project chips: the basename (generic "Project" when empty), the
/// full path as the tooltip.
pub fn project_chips(projects: &[LinkedProject], language: Language) -> Vec<Chip> {
    let fallback = catalog().t(language, keys::central::linkedProjectFallback);
    unique_projects(projects)
        .into_iter()
        .map(|project| {
            let name = path_basename(&project.path)
                .map(|name| SharedString::from(name.to_string()))
                .unwrap_or_else(|| fallback.clone());
            Chip::new(Tone::Neutral, name, Some(CardGlyph::Folder)).tooltip(project.path.clone())
        })
        .collect()
}

/// Skills CLI status when no placement is a managed link: the most severe
/// placement state (1.x `denseRowStatus`); "Not linked" when there are none.
pub fn placement_status(placements: &[Placement]) -> Option<PlacementState> {
    use PlacementState::*;
    if placements.iter().any(|p| p.state == ManagedLink) {
        return None;
    }
    if !placements.is_empty() && placements.iter().all(|p| p.state == Unavailable) {
        return Some(Unavailable);
    }
    let mut status = None;
    for placement in placements {
        match placement.state {
            Conflict => return Some(Conflict),
            DirectCopy => status = Some(DirectCopy),
            Missing if matches!(status, None | Some(Unavailable)) => status = Some(Missing),
            Unavailable if status.is_none() => status = Some(Unavailable),
            _ => {}
        }
    }
    Some(status.unwrap_or(Missing))
}

fn placement_chip(state: PlacementState, language: Language) -> Chip {
    let (tone, key, icon) = match state {
        PlacementState::DirectCopy => (
            Tone::Warning,
            keys::skillsCli::placement::copy,
            CardGlyph::TriangleAlert,
        ),
        PlacementState::Conflict => (
            Tone::Danger,
            keys::skillsCli::placement::conflict,
            CardGlyph::CircleX,
        ),
        PlacementState::Unavailable => (
            Tone::Warning,
            keys::skillsCli::placement::unavailable,
            CardGlyph::TriangleAlert,
        ),
        PlacementState::Missing | PlacementState::ManagedLink => (
            Tone::Info,
            keys::skillsCli::placement::missing,
            CardGlyph::Info,
        ),
    };
    Chip::new(tone, catalog().t(language, key), Some(icon))
}

fn named(language: Language, key: Key, name: &str) -> SharedString {
    catalog().t_with(language, key, &[("name", name)])
}

impl Scenario for CentralCard {
    type Action = CentralAction;

    fn core(&self) -> &CardCore {
        &self.core
    }

    fn model(&self, language: Language) -> CardModel<CentralAction> {
        let name = self.core.name.as_ref();
        let mut model = CardModel::new(&self.core);
        model.selectable = true;
        model.detail = Some(CentralAction::Detail);
        model.tags = self.tags.clone();
        model.platforms = self.installed.clone();
        model.source = self
            .repository
            .as_ref()
            .map(|repo| Chip::new(Tone::Neutral, repo.clone(), None).mono());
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
        model.source = Some(platform_source_chip(self, language));
        if self.read_only && self.source_kind != SourceKind::Plugin {
            model.chips.push(Chip::new(
                Tone::Info,
                c.t(language, keys::platform::readOnly),
                Some(CardGlyph::ReadOnly),
            ));
        }
        model.chips.extend(usage_chip(self.usage_30d, language));
        model
            .chips
            .extend(self.lifetime.map(|usage| rank_chip(usage, language)));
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

    fn core(&self) -> &CardCore {
        &self.core
    }

    fn model(&self, language: Language) -> CardModel<ProjectAction> {
        let c = catalog();
        let mut model = CardModel::new(&self.core);
        model.source = Some(match self.origin {
            ProjectOrigin::Central => Chip::new(
                Tone::Info,
                c.t(language, keys::platform::sourceCentral),
                Some(CardGlyph::Central),
            ),
            ProjectOrigin::Project => Chip::new(
                Tone::Neutral,
                c.t(language, keys::central::linkedProjectFallback),
                Some(CardGlyph::Folder),
            ),
        });
        model.platforms = vec![self.platform.clone()];
        let label = c.t_with(
            language,
            keys::platform::uninstallFromLabel,
            &[
                ("skill", &self.core.name),
                ("platform", &self.platform.name),
            ],
        );
        model.actions =
            vec![ActionSpec::new(ProjectAction::Uninstall, CardGlyph::Close, label).danger()];
        model
    }
}

impl Scenario for VaultCard {
    type Action = VaultAction;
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
        let placement = placement_status(&self.placements).map(|s| placement_chip(s, language));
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
