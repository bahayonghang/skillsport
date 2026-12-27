//! The shared skill card (`DESIGN.md` "Skill List & Cards"; W2-01): one
//! [`SkillCard`] for all scenarios, drawn as a 40 px list row or a 112 px
//! grid card, and [`CardList`], the virtualized list / grid that adds
//! selection, keyboard navigation, hover reveal and skeletons.
//!
//! - `scenario`: the scenario types and their action enums (illegal
//!   combinations do not compile).
//! - `model`: the single scenario -> render mapping and its pure rules.
//! - `selection`, `layout`: selection, the joined bar, keyboard targets and
//!   grid packing (pure).
//! - `columns`: the optional List columns a scenario declares.
//! - `card`, `render`, `render_grid`: the element and its two layouts.
//! - `controls`: embedded pointer targets; `list`: body clicks and keyboard input
//!   (`list::rows` draws them).

mod card;
mod columns;
mod controls;
mod groups;
mod layout;
mod list;
mod model;
mod render;
mod render_grid;
mod scenario;
mod selection;

pub use card::SkillCard;
pub use columns::ListColumn;
pub use groups::CardGroup;
pub use layout::{grid_columns, grid_rows, row_items, row_of, Presentation};
pub use list::{
    presentation_item, presentation_toggle, presentation_toggle_width, CardList, CardListEvent,
    SKELETON_COUNT,
};
pub use model::{
    install_dots, path_basename, placement_status, platform_origin, repo_color_index, summary,
    unique_projects, visible, ActionSpec, CardGlyph, CardModel, Chip, Dots, Stat, Summary,
    MAX_DOTS, MAX_GRID_TAGS, MAX_PLATFORM_ICONS, MAX_TAGS, UNKNOWN_REPO_COLOR,
};
pub use render::{ActionHandler, HoverHandler, PlatformToggleHandler};
pub use scenario::{
    CardCore, CentralAction, CentralCard, CollectionAction, CollectionCard, InstallOrigin,
    LifetimeUsage, LinkType, LinkedProject, MarketplaceAction, MarketplaceCard, Placement,
    PlacementState, PlatformAction, PlatformCard, PlatformRef, PlatformToggle, ProjectAction,
    ProjectCard, ProjectOrigin, Scenario, SelectableScenario, SkillsCliAction, SkillsCliCard,
    SourceKind, UpdateState, UpdateStatus, VaultAction, VaultCard,
};
pub(crate) use scenario::{CentralBuilder, CentralItem};
pub use selection::{bar_join, nav_target, BarJoin, Nav, Selection};
