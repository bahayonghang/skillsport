//! The Settings page structure (W2-17), ported from 1.x
//! `components/settings/settingsPages.ts` and the setting-card grammar of
//! `DESIGN.md` "Layout" / `desktop-shell-settings.md`:
//!
//! - [`Category`]: the six categories of the left rail and their 1.x ids;
//! - [`catalog`]: every card, expander and expander row the live search can
//!   reach ([`Entry`]), with its stable id;
//! - [`search`]: the live search over both languages and the canonical
//!   setting keys;
//! - [`layout`]: the card wrap rule and the "centre the matched row" scroll
//!   maths;
//! - [`ai`] / [`targets`]: the AI provider and SSH / WSL form rules (1.x
//!   `settingsViewModel.ts`, `aiProviderConfig.ts`).
//!
//! No GPUI; the page view lives in `shell/settings/`.

pub mod ai;
pub mod catalog;
pub mod layout;
pub mod platforms;
pub mod search;
pub mod targets;

pub use catalog::{entries, entry, Category, Entry};
pub use layout::{
    card_columns, centered_offset, control_wraps, detail_width, is_narrow_page, is_wide_detail,
    platform_switch_columns, rail_width, LABEL_MIN_W,
};
pub use search::{search, Hit};

#[cfg(test)]
mod form_tests;
#[cfg(test)]
mod tests;
