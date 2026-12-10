//! The Central page's palette actions (1.x `pages/centralPaletteActions.ts`):
//! save the current view, create a tag group, switch the group-by mode, clear
//! the Central library (opens the preview; never deletes directly).
//!
//! Pure: the page passes what it supports and maps the returned
//! [`CentralCommand`]s to its own handlers. Until the W2-03 Central page has
//! saved views, tag groups, grouping and clear-all, the W1 page passes
//! everything off and contributes only its refresh action.

use gpui::SharedString;

use crate::i18n::{catalog, keys, Key, Language};

/// 1.x `GroupByMode`, in the 1.x option order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GroupByMode {
    None,
    Repository,
    Owner,
    Tag,
    Status,
}

impl GroupByMode {
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Repository,
        Self::Owner,
        Self::Tag,
        Self::Status,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Repository => "repository",
            Self::Owner => "owner",
            Self::Tag => "tag",
            Self::Status => "status",
        }
    }

    fn label_key(self) -> Key {
        match self {
            Self::None => keys::central::v2::groupByModeNone,
            Self::Repository => keys::central::v2::groupByModeRepository,
            Self::Owner => keys::central::v2::groupByModeOwner,
            Self::Tag => keys::central::v2::groupByModeTag,
            Self::Status => keys::central::v2::groupByModeStatus,
        }
    }
}

/// What the Central page can do right now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CentralPaletteInput {
    /// The saved-view bridge allows saving the current view.
    pub can_save_current: bool,
    /// Tag groups exist on this page (1.x: always).
    pub create_tag_group: bool,
    /// The current group-by mode; `None` when the page has no grouping.
    pub group: Option<GroupByMode>,
    /// The clear-all preview is wired (1.x: `onClearCentral` given).
    pub clear_central: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CentralCommand {
    /// Open the save dialog with this default name.
    SaveCurrentView {
        default_name: SharedString,
    },
    CreateTagGroup,
    GroupBy(GroupByMode),
    /// Open the clear-all preview (destructive; never runs directly).
    ClearCentral,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CentralPaletteItem {
    pub id: String,
    pub label: SharedString,
    pub keywords: Vec<SharedString>,
    pub command: CentralCommand,
}

/// 1.x `useCentralPaletteActions`, in its order.
pub fn central_palette_actions(
    input: &CentralPaletteInput,
    language: Language,
) -> Vec<CentralPaletteItem> {
    let t = |key| catalog().t(language, key);
    let mut items = Vec::new();
    if input.can_save_current {
        items.push(CentralPaletteItem {
            id: "save-current-view".into(),
            label: t(keys::central::v2::paletteActionSaveCurrentView),
            keywords: Vec::new(),
            command: CentralCommand::SaveCurrentView {
                default_name: t(keys::central::v2::savedViewsNamePlaceholder),
            },
        });
    }
    if input.create_tag_group {
        items.push(CentralPaletteItem {
            id: "create-tag-group".into(),
            label: t(keys::central::v2::paletteActionCreateTagGroup),
            keywords: Vec::new(),
            command: CentralCommand::CreateTagGroup,
        });
    }
    if let Some(current) = input.group {
        for mode in GroupByMode::ALL.into_iter().filter(|mode| *mode != current) {
            let label = t(mode.label_key());
            items.push(CentralPaletteItem {
                id: format!("group-by-{}", mode.slug()),
                label: catalog().t_with(
                    language,
                    keys::central::v2::paletteActionGroupBy,
                    &[("label", label.as_ref())],
                ),
                keywords: Vec::new(),
                command: CentralCommand::GroupBy(mode),
            });
        }
    }
    if input.clear_central {
        items.push(CentralPaletteItem {
            id: "clear-central".into(),
            label: t(keys::central::clearAll::paletteAction),
            keywords: t(keys::central::clearAll::paletteKeywords)
                .split_whitespace()
                .map(|word| SharedString::from(word.to_string()))
                .collect(),
            command: CentralCommand::ClearCentral,
        });
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_on(group: GroupByMode) -> CentralPaletteInput {
        CentralPaletteInput {
            can_save_current: true,
            create_tag_group: true,
            group: Some(group),
            clear_central: true,
        }
    }

    fn ids(items: &[CentralPaletteItem]) -> Vec<&str> {
        items.iter().map(|item| item.id.as_str()).collect()
    }

    #[test]
    fn includes_save_current_only_when_saving_is_allowed() {
        let on = central_palette_actions(&all_on(GroupByMode::None), Language::En);
        assert!(ids(&on).contains(&"save-current-view"));
        let off = CentralPaletteInput {
            can_save_current: false,
            ..all_on(GroupByMode::None)
        };
        let off = central_palette_actions(&off, Language::En);
        assert!(!ids(&off).contains(&"save-current-view"));
    }

    #[test]
    fn includes_create_tag_group_when_the_page_has_tag_groups() {
        let items = central_palette_actions(&all_on(GroupByMode::None), Language::En);
        assert!(ids(&items).contains(&"create-tag-group"));
    }

    #[test]
    fn emits_group_by_entries_for_all_modes_except_the_current_one() {
        let items = central_palette_actions(&all_on(GroupByMode::Tag), Language::En);
        let group_ids: Vec<&str> = ids(&items)
            .into_iter()
            .filter(|id| id.starts_with("group-by-"))
            .collect();
        assert_eq!(
            group_ids,
            [
                "group-by-none",
                "group-by-repository",
                "group-by-owner",
                "group-by-status"
            ]
        );
    }

    #[test]
    fn group_by_entries_carry_the_target_mode_and_a_localized_label() {
        let items = central_palette_actions(&all_on(GroupByMode::None), Language::En);
        let repository = items
            .iter()
            .find(|item| item.id == "group-by-repository")
            .expect("repository entry");
        assert_eq!(
            repository.command,
            CentralCommand::GroupBy(GroupByMode::Repository)
        );
        assert_eq!(repository.label.as_ref(), "Group by: Repository");
    }

    #[test]
    fn save_current_passes_the_default_name_placeholder() {
        let items = central_palette_actions(&all_on(GroupByMode::None), Language::En);
        let save = items
            .iter()
            .find(|item| item.id == "save-current-view")
            .expect("save entry");
        assert_eq!(
            save.command,
            CentralCommand::SaveCurrentView {
                default_name: catalog()
                    .t(Language::En, keys::central::v2::savedViewsNamePlaceholder)
            }
        );
    }

    #[test]
    fn clear_central_is_last_and_searchable_by_its_keywords() {
        let items = central_palette_actions(&all_on(GroupByMode::None), Language::En);
        let last = items.last().expect("items");
        assert_eq!(last.id, "clear-central");
        assert_eq!(last.command, CentralCommand::ClearCentral);
        assert!(!last.keywords.is_empty());
    }

    #[test]
    fn a_page_without_these_features_contributes_nothing() {
        let items = central_palette_actions(&CentralPaletteInput::default(), Language::En);
        assert!(items.is_empty());
    }

    #[test]
    fn labels_follow_the_requested_language() {
        let items = central_palette_actions(&all_on(GroupByMode::None), Language::Zh);
        let create = items
            .iter()
            .find(|item| item.id == "create-tag-group")
            .expect("create entry");
        assert_eq!(
            create.label,
            catalog().t(Language::Zh, keys::central::v2::paletteActionCreateTagGroup)
        );
        assert_ne!(
            create.label,
            catalog().t(Language::En, keys::central::v2::paletteActionCreateTagGroup)
        );
    }
}
