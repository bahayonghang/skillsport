//! The facet panel: install source and repositories of the manageable skills,
//! plugin packages of the read-only ones. Rows without skills are left out.

use super::*;
use crate::shell::facet_panel::FacetPanelState;
use crate::shell::repository_tree::RepositoryTree;
use crate::ui::skill_card::UNKNOWN_REPO_COLOR;
use crate::ui::{FacetLeading, FacetPanel, FacetRow, FacetSectionTier, Glyph};
use std::collections::HashMap;

/// The groups folded together by the panel's `Collapse all`.
const GROUPS: &[&str] = &["source", "repos", "packages"];

impl PlatformPage {
    pub(super) fn facets(&self, cx: &Context<Self>) -> FacetPanel {
        let panel = FacetPanelState::panel(
            &self.deps.facet_panel,
            "platform",
            GROUPS,
            [t(p::facets::collapseAll), t(p::facets::expandAll)],
            cx,
        );
        match self.results.tab {
            Tab::Manageable => {
                let panel = panel.section(self.sources(cx));
                if self.results.nav.central == 0 {
                    return panel;
                }
                panel.section(self.repositories(cx))
            }
            Tab::ReadOnly => panel.section(self.packages(cx)),
        }
    }

    /// The header of a group and whether its rows show.
    fn group(&self, id: &'static str, title: SharedString, cx: &App) -> (AnyElement, bool) {
        let header = FacetPanelState::section_header(
            &self.deps.facet_panel,
            id,
            title,
            FacetSectionTier::Group,
            SharedString::from(format!("platform-facet-section-{id}")),
            cx,
        );
        (
            header.into_any_element(),
            !self.deps.facet_panel.read(cx).is_collapsed(id),
        )
    }

    fn facet(
        &self,
        id: &str,
        glyph: Glyph,
        label: SharedString,
        count: usize,
        origin: Origin,
        cx: &Context<Self>,
    ) -> AnyElement {
        let row = FacetRow::new(
            SharedString::from(format!("facet-{id}")),
            label,
            FacetLeading::Glyph(glyph),
        )
        .automation_id(SharedString::from(format!("platform-facet-{id}")))
        .count(Some(count));
        self.filter(row, origin, cx).into_any_element()
    }

    /// Make a row choose `origin`; the chosen row leads back to All.
    fn filter(&self, row: FacetRow, origin: Origin, cx: &Context<Self>) -> FacetRow {
        let active = self.view.origin == origin;
        let next = if active { Origin::All } else { origin };
        row.active(active)
            .on_click(cx.listener(move |page, _, _, cx| {
                page.view.origin = next.clone();
                page.project(false, cx);
            }))
    }

    fn sources(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        use p::originNav as n;
        let (header, expanded) = self.group("source", t(p::facets::source), cx);
        let mut items = vec![header];
        if !expanded {
            return items;
        }
        let nav = &self.results.nav;
        for (id, glyph, label, count, origin) in [
            ("all", Glyph::Layers, n::all, nav.total, Origin::All),
            (
                "central",
                Glyph::Blocks,
                n::central,
                nav.central,
                Origin::Central,
            ),
            (
                "standalone",
                Glyph::FolderSearch,
                n::standalone,
                nav.standalone,
                Origin::Standalone,
            ),
            ("cli", Glyph::Terminal, n::skillsCli, nav.cli, Origin::Cli),
        ] {
            if count > 0 || origin == Origin::All {
                items.push(self.facet(id, glyph, t(label), count, origin, cx));
            }
        }
        items
    }

    fn repositories(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let (header, expanded) = self.group("repos", t(keys::central::v2::repositories), cx);
        let mut items = vec![header];
        if !expanded {
            return items;
        }
        let nav = &self.results.nav;
        if nav.unassigned > 0 {
            let row = RepositoryTree::row(
                "platform",
                "unassigned",
                FacetLeading::RepoDot(UNKNOWN_REPO_COLOR),
                t(p::originNav::unassigned),
                nav.unassigned,
            );
            items.push(self.filter(row, Origin::Unassigned, cx).into_any_element());
        }
        let counts: HashMap<_, _> = nav
            .repos
            .iter()
            .map(|repo| (repo.repository.id.clone(), repo.skill_count as usize))
            .collect();
        items.extend(
            RepositoryTree {
                scope: "platform",
                panel: &self.deps.facet_panel,
                repositories: &nav.repos,
                counts: &counts,
                include_unknown: false,
            }
            .rows(
                &crate::views::central::repositories(&nav.repos, ""),
                |repo, row| self.filter(row, Origin::Repository(repo.id.clone()), cx),
                cx,
            ),
        );
        items
    }

    fn packages(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let (header, expanded) = self.group("packages", t(p::facets::packages), cx);
        let mut items = vec![header];
        if !expanded {
            return items;
        }
        let nav = &self.results.nav;
        items.push(self.facet(
            "all",
            Glyph::Layers,
            t(p::originNav::all),
            nav.total,
            Origin::All,
            cx,
        ));
        for (package, count) in &nav.packages {
            let label = package
                .label
                .clone()
                .map_or_else(|| t(p::group::pluginSource), Into::into);
            items.push(self.facet(
                &format!("package-{}", package.key),
                Glyph::Blocks,
                label,
                *count,
                Origin::Package(package.key.clone()),
                cx,
            ));
        }
        if nav.other_read_only > 0 {
            items.push(self.facet(
                "read-only-other",
                Glyph::FolderSearch,
                t(p::facets::otherReadOnly),
                nav.other_read_only,
                Origin::OtherReadOnly,
                cx,
            ));
        }
        items
    }
}
