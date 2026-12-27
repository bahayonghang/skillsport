//! The card scenarios (`DESIGN.md` "Skill List & Cards"; port of the 1.x
//! `UnifiedSkillCard` discriminated union, `.trellis/spec/desktop/
//! skill-card-scenarios.md`). Each scenario is its own struct with only the
//! fields that scenario may show and its own action enum, so a field or an
//! action of another scenario does not compile. Selection exists only on the
//! scenarios that implement [`SelectableScenario`].
//!
//! The mapping to what is drawn lives in one place per scenario
//! ([`Scenario::model`], in `model.rs`); the renderer never looks at the
//! scenario.
//!
//! Illegal combinations are compile errors (the doc tests below are the
//! living negative cases, like 1.x `unifiedSkillCardVariants.test.tsx`):
//!
//! A marketplace card has no install dots:
//!
//! ```compile_fail,E0560
//! use skillport_desktop::ui::skill_card::{CardCore, MarketplaceCard};
//! let _ = MarketplaceCard { core: CardCore::new("k", "n"), installed: Vec::new(), ..Default::default() };
//! ```
//!
//! A collection card has no "delete from Central" action:
//!
//! ```compile_fail,E0599
//! use skillport_desktop::ui::skill_card::CollectionAction;
//! let _ = CollectionAction::Delete;
//! ```
//!
//! A marketplace card cannot be selected:
//!
//! ```compile_fail,E0599
//! use skillport_desktop::ui::skill_card::{CardCore, MarketplaceCard, SkillCard};
//! let _ = SkillCard::new(MarketplaceCard::new(CardCore::new("k", "n")))
//!     .selection(true, |_, _, _| {});
//! ```
//!
//! A project card's actions are project actions, not Central ones:
//!
//! ```compile_fail,E0631
//! use skillport_desktop::ui::skill_card::{
//!     CardCore, CentralAction, ProjectCard, ProjectOrigin, SkillCard,
//! };
//! let card = ProjectCard::new(CardCore::new("k", "n"), ProjectOrigin::Central);
//! let _ = SkillCard::new(card).on_action(|_: CentralAction, _, _| {});
//! ```
//!
//! A project card can be selected, but it has no tags or updates like a
//! Central one:
//!
//! ```compile_fail,E0560
//! use skillport_desktop::ui::skill_card::{CardCore, ProjectCard};
//! let _ = ProjectCard { core: CardCore::new("k", "n"), tags: Vec::new(), ..Default::default() };
//! ```
//!
//! A list of collection cards cannot be selected from:
//!
//! ```compile_fail,E0599
//! use skillport_desktop::ui::skill_card::{CardList, CollectionCard};
//! fn pick(list: CardList<CollectionCard>) {
//!     let _ = list.selectable();
//! }
//! ```
//!
//! A platform card has no Central-only linked projects:
//!
//! ```compile_fail,E0560
//! use skillport_desktop::ui::skill_card::{CardCore, PlatformCard};
//! let _ = PlatformCard { core: CardCore::new("k", "n"), linked_projects: Vec::new(), ..Default::default() };
//! ```
//!
//! A platform card has no platform switches:
//!
//! ```compile_fail,E0560
//! use skillport_desktop::ui::skill_card::{CardCore, PlatformCard};
//! let _ = PlatformCard { core: CardCore::new("k", "n"), platform_toggles: Vec::new(), ..Default::default() };
//! ```
//!
//! A collection card has no calls or rank to show:
//!
//! ```compile_fail,E0560
//! use skillport_desktop::ui::skill_card::{CardCore, CollectionCard};
//! let _ = CollectionCard { core: CardCore::new("k", "n"), lifetime: None };
//! ```

use std::fmt::Debug;
use std::sync::Arc;

use gpui::SharedString;

use super::columns::ListColumn;
use super::model::CardModel;
use crate::i18n::Language;
use crate::ui::PlatformIconState;

/// What every scenario shows: a stable key (the selection and element id),
/// the name, and the description or its cached AI summary.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CardCore {
    pub key: SharedString,
    pub name: SharedString,
    pub description: Option<SharedString>,
    /// Shown instead of the description when not blank (1.x behaviour).
    pub ai_summary: Option<SharedString>,
}

impl CardCore {
    pub fn new(key: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            description: None,
            ai_summary: None,
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn ai_summary(mut self, summary: impl Into<SharedString>) -> Self {
        self.ai_summary = Some(summary.into());
        self
    }
}

/// An agent platform as the card names it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlatformRef {
    pub id: SharedString,
    pub name: SharedString,
}

impl PlatformRef {
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
        }
    }
}

/// Interactive platform toggle state rendered in the footer of a Central or
/// project Grid card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformToggle {
    pub platform: PlatformRef,
    /// Optional brand asset override (e.g., `"universal-agents"` for the Universal group).
    pub icon_id: Option<SharedString>,
    pub state: PlatformIconState,
    /// Optional tooltip override (e.g., explaining why a shared-root platform is locked).
    pub tooltip: Option<SharedString>,
    /// `false`: not clickable for now. It stays in the Tab order, so that the
    /// keyboard reaches the tooltip's reason and focus survives a write.
    pub enabled: bool,
}

impl PlatformToggle {
    pub fn new(platform: PlatformRef, state: PlatformIconState) -> Self {
        Self {
            platform,
            icon_id: None,
            state,
            tooltip: None,
            enabled: true,
        }
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn icon_id(mut self, icon_id: impl Into<SharedString>) -> Self {
        self.icon_id = Some(icon_id.into());
        self
    }

    pub fn hint(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }
}

/// Central update check state (core `CentralSkillUpdateStatus`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateStatus {
    NotChecked,
    Checking,
    UpToDate,
    UpdateAvailable,
    Unsupported,
    RemoteMissing,
    Error,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateState {
    pub status: UpdateStatus,
    /// An update of this skill is running.
    pub updating: bool,
    /// The localized failure, shown as the update button's tooltip.
    pub error: Option<SharedString>,
}

impl UpdateState {
    pub fn new(status: UpdateStatus) -> Self {
        Self {
            status,
            updating: false,
            error: None,
        }
    }
}

/// A project the Central skill is installed into (core `LinkedProject`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkedProject {
    pub project_id: SharedString,
    pub path: SharedString,
}

/// Rank in the current platform list over all recorded history.
/// `rank: None` (or 0) = no record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LifetimeUsage {
    pub rank: Option<u32>,
    pub count: u64,
}

/// How a platform copy got there, as the backend classifies it
/// (`platform-origin-classification.md`). `None` on old rows: fall back to the
/// link type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallOrigin {
    Central,
    Standalone,
    SkillsCli,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinkType {
    Symlink,
    #[default]
    Copy,
    Native,
}

/// Claude Code source axis (orthogonal to the install origin).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SourceKind {
    #[default]
    User,
    Plugin,
}

/// Central Skills: the full management surface.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CentralCard {
    pub core: CardCore,
    pub tags: Vec<SharedString>,
    /// Platforms the skill is installed on (one dot each in List view).
    pub installed: Vec<PlatformRef>,
    /// Interactive circular platform toggle states in the Grid footer.
    pub platform_toggles: Vec<PlatformToggle>,
    pub update: Option<UpdateState>,
    /// Source repository name (or unknown-source label).
    pub repository: Option<SharedString>,
    /// Stable color bucket index for `Tokens::repo_dot_color(...)`.
    pub repository_color: Option<usize>,
    pub linked_projects: Vec<LinkedProject>,
    /// Calls in the last 30 days; shown when above 0.
    pub usage_30d: Option<u32>,
}

impl CentralCard {
    pub(super) const ACTION_SLOTS: usize = 5;

    pub fn new(core: CardCore) -> Self {
        Self {
            core,
            ..Self::default()
        }
    }
}

/// All rows in a projection share a single immutable source. Selection,
/// group folding and column measurement need no platform or project data.
pub(crate) type CentralBuilder = Arc<dyn Fn(usize, CardCore) -> CentralCard + Send + Sync>;

pub(crate) struct CentralItem {
    pub core: CardCore,
    pub index: usize,
    pub build: CentralBuilder,
}

impl sealed::Sealed for CentralItem {}
impl SelectableScenario for CentralItem {}

impl Scenario for CentralItem {
    type Action = CentralAction;
    const LIST_COLUMNS: &'static [ListColumn] = CentralCard::LIST_COLUMNS;
    const FIXED_COLUMNS: bool = CentralCard::FIXED_COLUMNS;

    fn core(&self) -> &CardCore {
        &self.core
    }

    fn action_slots(&self) -> usize {
        CentralCard::ACTION_SLOTS
    }

    fn model(&self, language: Language) -> CardModel<CentralAction> {
        (self.build)(self.index, self.core.clone()).model(language)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CentralAction {
    Detail,
    InstallTo,
    Update,
    UninstallFromPlatforms,
    Tags,
    Delete,
}

/// A skill installed on one platform.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlatformCard {
    pub core: CardCore,
    /// The platform whose page shows the card (used in the uninstall label).
    pub platform: PlatformRef,
    pub link_type: LinkType,
    pub install_origin: Option<InstallOrigin>,
    pub source_kind: SourceKind,
    /// Name of the known source repository; without one the card shows how
    /// the copy got here.
    pub repository: Option<SharedString>,
    /// Native / plugin rows: no uninstall, no selection.
    pub read_only: bool,
    /// Calls in the last 30 days; `None` = not loaded yet (nothing drawn).
    pub usage_30d: Option<u32>,
    /// `None` = not loaded yet (nothing drawn).
    pub lifetime: Option<LifetimeUsage>,
}

impl PlatformCard {
    pub fn new(core: CardCore, platform: PlatformRef) -> Self {
        Self {
            core,
            platform,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformAction {
    Detail,
    InstallTo,
    Uninstall,
}

/// Where a project skill comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProjectOrigin {
    /// Installed from Central Skills: one card for all its locations.
    #[default]
    Central,
    /// A skill of the project itself: one card per location.
    Project,
    /// In Central and not installed in the project from there.
    Available,
}

/// A skill of a project, with every place it is installed in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectCard {
    pub core: CardCore,
    pub origin: ProjectOrigin,
    /// The install locations (one dot each in List view).
    pub installed: Vec<PlatformRef>,
    /// The platform switches in the Grid footer; empty for a skill of the
    /// project itself, which is installed nowhere else. Thousands of cards of
    /// skills that are not installed share the same ones.
    pub switches: Arc<[PlatformToggle]>,
    /// Where a skill of the project itself is; the source chip's tooltip.
    pub path: Option<SharedString>,
    /// Why nothing can be removed for now (disables it, shown as its tooltip).
    pub lock: Option<SharedString>,
}

impl ProjectCard {
    pub fn new(core: CardCore, origin: ProjectOrigin) -> Self {
        Self {
            core,
            origin,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectAction {
    /// The full detail, or a read-only look at a skill of the project.
    Detail,
    /// Every install location, one by one.
    Locations,
    /// Remove the skill from all its locations in the project.
    Remove,
}

/// A remote skill to browse and install.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarketplaceCard {
    pub core: CardCore,
    pub publisher: Option<SharedString>,
    pub tags: Vec<SharedString>,
    /// `false` on the recommended tab (no install action, like 1.x).
    pub installable: bool,
}

impl MarketplaceCard {
    pub fn new(core: CardCore) -> Self {
        Self {
            core,
            installable: true,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarketplaceAction {
    Detail,
    Install,
}

/// A Skills CLI placement on one platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlacementState {
    ManagedLink,
    DirectCopy,
    Missing,
    Conflict,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub platform: PlatformRef,
    pub state: PlacementState,
}

/// A Skills CLI global skill.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkillsCliCard {
    pub core: CardCore,
    /// Canonical folder; shown in code type instead of the description.
    pub path: Option<SharedString>,
    pub placements: Vec<Placement>,
    pub update_available: bool,
    /// Why uninstall is locked (disables it, shown as its tooltip).
    pub uninstall_lock: Option<SharedString>,
}

impl SkillsCliCard {
    pub fn new(core: CardCore) -> Self {
        Self {
            core,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillsCliAction {
    Detail,
    ManageLinks,
    Uninstall,
}

/// A member of a collection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CollectionCard {
    pub core: CardCore,
}

impl CollectionCard {
    pub fn new(core: CardCore) -> Self {
        Self { core }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionAction {
    Detail,
    InstallTo,
    Remove,
}

/// A local Obsidian source. Platform imports always originate in the vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultCard {
    pub core: CardCore,
    pub vault: SharedString,
    pub central: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultAction {
    Detail,
    Central,
    Platform,
}

mod sealed {
    impl Sealed for super::VaultCard {}
    pub trait Sealed {}
    impl Sealed for super::CentralCard {}
    impl Sealed for super::PlatformCard {}
    impl Sealed for super::ProjectCard {}
    impl Sealed for super::MarketplaceCard {}
    impl Sealed for super::SkillsCliCard {}
    impl Sealed for super::CollectionCard {}
}

/// One of the skill scenarios. Sealed: the set is closed.
pub trait Scenario: sealed::Sealed + 'static {
    /// The actions this scenario offers.
    type Action: Copy + PartialEq + Debug + 'static;

    /// The optional List columns this scenario can fill, in display order.
    /// Only these take room, in every row of the list.
    const LIST_COLUMNS: &'static [ListColumn];

    /// Central's own column rule instead of the shared one: widths that do
    /// not follow the font scale, and rows that size themselves when narrow.
    const FIXED_COLUMNS: bool = false;

    fn core(&self) -> &CardCore;

    /// Action buttons this card has. The list reserves the most any of its
    /// cards needs, without materializing off-screen cards.
    fn action_slots(&self) -> usize;

    /// Row-level opt-out, checked without materializing off-screen cards.
    fn selection_disabled(&self) -> bool {
        false
    }

    /// The scenario -> render mapping (1.x `toModel`), in `language`.
    fn model(&self, language: Language) -> CardModel<Self::Action>;
}

/// Scenarios whose cards can be multi-selected (1.x: those with a checkbox).
pub trait SelectableScenario: Scenario {}

impl SelectableScenario for CentralCard {}
impl SelectableScenario for PlatformCard {}
impl SelectableScenario for ProjectCard {}
impl SelectableScenario for SkillsCliCard {}
