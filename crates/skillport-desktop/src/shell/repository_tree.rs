//! The repository rows of a facet panel: GitHub as owner and repository, local
//! repositories as one list. A page supplies its repositories and counts, and
//! adds the selection, click and overflow menu of each row.

use std::collections::HashMap;

use gpui::{div, AnyElement, App, Entity, IntoElement, ParentElement as _, SharedString, Styled};
use skillport_core::db::{SkillRepository, SkillRepositoryWithStats};

use super::facet_panel::FacetPanelState;
use crate::i18n::{
    keys::central::{self as c, v2 as v},
    t,
};
use crate::theme::tokens::spacing;
use crate::ui::skill_card::{repo_color_index, UNKNOWN_REPO_COLOR};
use crate::ui::{semantic_icons, FacetLeading, FacetRow, FacetSectionTier, FacetTreeBranch};
use crate::views::central::{Group, Title};

pub(super) struct RepositoryTree<'a> {
    /// Rows are tagged `<scope>-facet-repo-<id>`, headers
    /// `<scope>-facet-section-<github|local>` and `<scope>-facet-owner-<key>`.
    pub scope: &'static str,
    pub panel: &'a Entity<FacetPanelState>,
    pub repositories: &'a [SkillRepositoryWithStats],
    /// Skills per repository id.
    pub counts: &'a HashMap<String, usize>,
    /// Draw the built-in unknown repository as a row of the tree.
    pub include_unknown: bool,
}

impl RepositoryTree<'_> {
    /// A repository row without its behaviour.
    pub fn row(
        scope: &'static str,
        id: &str,
        leading: FacetLeading,
        label: SharedString,
        count: usize,
    ) -> FacetRow {
        FacetRow::new(
            SharedString::from(format!("facet-repo-{id}")),
            label,
            leading,
        )
        .automation_id(SharedString::from(format!("{scope}-facet-repo-{id}")))
        .count(Some(count))
    }

    /// `groups` are [`crate::views::central::repositories`] of the same
    /// repositories; `behave` completes each row.
    pub fn rows(
        &self,
        groups: &[Group],
        behave: impl Fn(&SkillRepository, FacetRow) -> FacetRow,
        cx: &App,
    ) -> Vec<AnyElement> {
        let mut items = Vec::new();
        for (section, label, local) in [
            ("github", v::githubSection, false),
            ("local", v::localSection, true),
        ] {
            let groups: Vec<_> = groups
                .iter()
                .filter(|group| (group.title == Title::Local) == local)
                .collect();
            if groups.is_empty() {
                continue;
            }
            let header = FacetPanelState::section_header(
                self.panel,
                section,
                t(label),
                FacetSectionTier::Sub,
                SharedString::from(format!("{}-facet-section-{section}", self.scope)),
                cx,
            );
            items.push(
                div()
                    .pt(spacing::XS)
                    .flex_shrink_0()
                    .child(header)
                    .into_any_element(),
            );
            if self.collapsed(section, cx) {
                continue;
            }
            if local {
                let children: Vec<_> = groups
                    .into_iter()
                    .flat_map(|group| self.children(group, &behave))
                    .collect();
                if !children.is_empty() {
                    items.push(FacetTreeBranch::new(children).into_any_element());
                }
                continue;
            }
            for group in groups {
                items.push(self.owner(group, cx));
                if self.collapsed(&group.key, cx) {
                    continue;
                }
                let children = self.children(group, &behave);
                if !children.is_empty() {
                    items.push(
                        FacetTreeBranch::new(children)
                            .with_guide(group.key.clone())
                            .into_any_element(),
                    );
                }
            }
        }
        items
    }

    fn collapsed(&self, id: &str, cx: &App) -> bool {
        self.panel.read(cx).is_collapsed(id)
    }

    fn owner(&self, group: &Group, cx: &App) -> AnyElement {
        let title = match &group.title {
            Title::Name(name) => name.clone().into(),
            _ => t(v::groupByUnknownOwner),
        };
        FacetPanelState::section_header(
            self.panel,
            &group.key,
            title,
            FacetSectionTier::Owner,
            SharedString::from(format!("{}-facet-owner-{}", self.scope, group.key)),
            cx,
        )
        .count(group.filtered_count(self.repositories, self.counts, self.include_unknown))
        .into_any_element()
    }

    fn children(
        &self,
        group: &Group,
        behave: &impl Fn(&SkillRepository, FacetRow) -> FacetRow,
    ) -> Vec<AnyElement> {
        let mut children = Vec::new();
        for &i in &group.indices {
            let repo = &self.repositories[i].repository;
            if repo.is_unknown && !self.include_unknown {
                continue;
            }
            let count = self.counts.get(&repo.id).copied().unwrap_or_default();
            let (label, full_label, dot) = if repo.is_unknown {
                let unassigned = t(c::unassignedSource);
                (unassigned.clone(), unassigned, UNKNOWN_REPO_COLOR)
            } else {
                (
                    SharedString::from(group.short_repo_name(&repo.name).to_string()),
                    SharedString::from(repo.name.clone()),
                    repo_color_index(&repo.name),
                )
            };
            let mut row = Self::row(
                self.scope,
                &repo.id,
                FacetLeading::RepoDot(dot),
                label,
                count,
            )
            .full_label(full_label);
            if repo.pinned {
                row = row.marker(semantic_icons::PIN, t(v::sidebarPinRepo));
            }
            children.push(behave(repo, row).into_any_element());
        }
        children
    }
}
