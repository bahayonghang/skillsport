//! The project component layer (spec D4). Pages and the shell build UI only
//! from this module and `theme`; they never import gpui-component (the style
//! guard's `library-import` rule).
//!
//! Every component reads `theme::tokens(cx)` and `TextRole`s, takes an
//! explicit id when it is interactive, exposes a role and an accessible name,
//! and draws the 2 px inset `accent` ring only for keyboard focus. Flyouts
//! (menu, select, tooltip, toast) and modals use a fine border without outer
//! shadows. Dialogs share one dimmed workspace.
//!
//! Call [`init`] once after `theme::init` and before the first window opens:
//! it binds the menu / modal keys and registers the overlay layer.

mod ballast;
mod bulk_dock;
mod button;
mod chart;
mod choice;
mod dialog;
mod document;
mod empty;
mod external_link;
mod facet;
mod feedback;
mod font_picker;
mod glass;
mod icon;
mod input;
mod kbd;
mod kubai_icon;
mod layer;
mod menu;
mod nav;
mod page_header;
mod platform_icon;
mod progress;
mod segmented;
mod select;
mod setting_card;
pub mod skill_card;
mod smooth_scroll;
mod stat_tile;
mod state;
mod status;
mod toast;
mod toggle;
mod tooltip;
mod virtual_list;

pub use ballast::{BallastBar, BallastIndicator};
pub use bulk_dock::{BulkDock, BulkDockFrame};
pub use button::{button_palette, Button, ButtonPalette, ButtonVariant, ClickHandler, IconButton};
pub use chart::activity_chart;
pub use choice::{
    ChoiceSelectHandler, CountTabItem, CountTabPillTone, CountTabStrip, RadioCardGroup,
    RadioCardOption,
};
pub use dialog::{
    clamp_dialog_size, close_dialog, dialog_close_button, modal_locked, notify_modal, Dialog,
    DialogAction,
};
pub use document::{
    body_editor, explanation_markdown, markdown_editor, modal_reader_card, DocumentReader,
    EditorState,
};
pub use empty::EmptyState;
pub use external_link::ExternalLink;
pub use facet::{
    FacetBadgeTone, FacetDivider, FacetHeaderButton, FacetIconButton, FacetLeading, FacetPanel,
    FacetRow, FacetSectionHeader, FacetSectionTier, FacetTreeBranch,
};
pub use feedback::{report_failure, ActionFeedback};
pub use font_picker::{build_picker_rows, FontPicker, FontSelectHandler, PickerRow};
pub(crate) use glass::workspace;
pub use glass::{sensitive_content, GlassFailure, GlassStats};
pub use icon::{
    kubai_mask_paint, semantic_icons, settings_icon, AppAssets, Glyph, Icon, IconName, KubaiAsset,
    KubaiIcon, KubaiVariant, UiGlyph, KUBAI_STROKE_WIDTH, SETTINGS_ICONS, SHELL_GLYPHS,
};
pub use input::{input_state, search_input, InputEvent, InputState, TextInput};
pub use kbd::Keycaps;
pub use layer::{set_toast_bottom_offset, OverlayLayer, MAX_TOASTS};
pub use menu::{initial_highlight, step_highlight, Menu, MenuAction, MenuItem};
pub use nav::{nav_row_accessible_label, GroupLabel, NavIcon, NavRow, SectionHeader};
pub use page_header::{
    command_tier, CommandBar, CommandItem, CommandTier, CommandWidths, GlyphIconButton, PageHeader,
};
pub use platform_icon::{
    resolve_asset as resolve_platform_asset, PlatformAsset, PlatformAssetKind, PlatformIcon,
    PlatformIconFrame, PlatformIconState, PLATFORM_ASSETS,
};
pub use progress::{skeleton_rows, ProgressBar, Skeleton, Spinner};
pub use segmented::{key_target, ChangeHandler, Segmented};
pub use select::Select;
pub use setting_card::{ExpandHandler, SettingCard, SettingExpander, SettingRow, SettingRowCard};
pub use smooth_scroll::{smooth_scroll, SmoothScroll, SmoothScrollController, SmoothScrollPhysics};
pub use stat_tile::{StatTile, StatTileTone, StatTileValue};
pub use state::keyed_focus;
pub use state::{focus_visible, ring, Preview};
pub use status::{Badge, StatusChip, Tone};
pub use toast::{Toast, ToastKind};
pub use toggle::{Checkbox, Radio, Switch, ToggleHandler};
pub use tooltip::{flat_tooltip, with_tooltip};
pub use virtual_list::{virtual_list, FixedRows, ListRow, VirtualListScrollHandle};

/// Key bindings and the overlay layer. Call once per application.
pub fn init(cx: &mut gpui::App) {
    menu::bind_keys(cx);
    font_picker::bind_keys(cx);
    layer::init(cx);
}
