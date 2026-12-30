//! Expansion rule, stored pin and collapsed groups of an in-page facet panel.
//!
//! The panel is open when the user toggled it open in this session, otherwise
//! when it is pinned or the window reaches [`size::FACETS_BREAKPOINT`].
//! Each page holds its own entity, so a manual toggle never reaches another
//! page; a page that is rebuilt on navigation keeps the entity in its `Slot`.
//! The pin is one stored preference (`central_sidebar_pinned_v2`) for all pages.

use std::collections::HashSet;

use gpui::{
    App, Context, Div, Entity, InteractiveElement as _, ParentElement as _, SharedString,
    Subscription, Window,
};

use crate::i18n::{keys::central::v2 as v, t, t_with};
use crate::models::settings::SettingsModel;
use crate::theme::tokens::size;
use crate::ui::{FacetPanel, FacetSectionHeader, FacetSectionTier, IconButton, KubaiIcon};

pub struct FacetPanelState {
    settings: Entity<SettingsModel>,
    /// The user's toggle in this session; `None` follows the pin and the width.
    manual: Option<bool>,
    collapsed: HashSet<String>,
    _settings: Subscription,
}

impl FacetPanelState {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let settings = SettingsModel::global(cx);
        Self {
            _settings: cx.observe(&settings, |_, _, cx| cx.notify()),
            settings,
            manual: None,
            collapsed: HashSet::new(),
        }
    }

    pub fn is_open(&self, window: &Window, cx: &App) -> bool {
        self.manual.unwrap_or_else(|| {
            self.settings.read(cx).facets_pinned()
                || window.viewport_size().width >= size::FACETS_BREAKPOINT
        })
    }

    pub fn toggle_open(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.manual = Some(!self.is_open(window, cx));
        cx.notify();
    }

    /// The button of a page header that opens and closes the panel, tagged
    /// `<scope>-facets-toggle`. `open` is what the page drew.
    pub fn toggle_button(this: &Entity<Self>, scope: &'static str, open: bool) -> Div {
        let (icon, label) = if open {
            (KubaiIcon::PanelLeftClose, v::sidebarCollapse)
        } else {
            (KubaiIcon::PanelLeftOpen, v::sidebarExpand)
        };
        let panel = this.clone();
        let id = SharedString::from(format!("{scope}-facets-toggle"));
        let tag = id.to_string();
        let button =
            IconButton::new(id, icon, t(label))
                .expanded(open)
                .on_click(move |_, window, cx| {
                    panel.update(cx, |panel, cx| panel.toggle_open(window, cx))
                });
        gpui::div().debug_selector(move || tag).child(button)
    }

    fn toggle_pin(&mut self, cx: &mut Context<Self>) {
        self.manual = None;
        self.settings.update(cx, |settings, cx| {
            let pinned = settings.facets_pinned();
            settings.set_facets_pinned(!pinned, cx)
        });
        cx.notify();
    }

    pub fn is_collapsed(&self, group: &str) -> bool {
        self.collapsed.contains(group)
    }

    /// Forget collapsed groups, for example when the rows belong to a new target.
    pub fn expand_groups(&mut self, cx: &mut Context<Self>) {
        self.collapsed.clear();
        cx.notify();
    }

    /// A group header that folds `group` in this panel.
    pub fn section_header(
        this: &Entity<Self>,
        group: &str,
        title: SharedString,
        tier: FacetSectionTier,
        automation_id: SharedString,
        cx: &App,
    ) -> FacetSectionHeader {
        let group = group.to_string();
        let expanded = !this.read(cx).is_collapsed(&group);
        let action = t_with(
            if expanded {
                v::ownerCollapse
            } else {
                v::ownerExpand
            },
            &[("owner", &title)],
        );
        let panel = this.clone();
        FacetSectionHeader::new(
            SharedString::from(format!("section-{group}")),
            title,
            action,
            expanded,
        )
        .tier(tier)
        .automation_id(automation_id)
        .on_toggle(move |_, _, cx| {
            panel.update(cx, |panel, cx| {
                if !panel.collapsed.remove(&group) {
                    panel.collapsed.insert(group.clone());
                }
                cx.notify();
            })
        })
    }

    /// The frame with a working pin and `Collapse all`; the page adds sections.
    /// `groups` are the keys collapsed together, `names` the accessible names of
    /// the button while it collapses and while it expands.
    pub fn panel(
        this: &Entity<Self>,
        scope: &'static str,
        groups: &'static [&'static str],
        names: [SharedString; 2],
        cx: &App,
    ) -> FacetPanel {
        let state = this.read(cx);
        let expanded = state.collapsed.is_empty();
        let pinned = state.settings.read(cx).facets_pinned();
        let [collapse, expand] = names;
        let (folding, pinning) = (this.clone(), this.clone());
        FacetPanel::new(scope)
            .collapse_all(
                expanded,
                if expanded { collapse } else { expand },
                move |_, _, cx| {
                    folding.update(cx, |panel, cx| {
                        panel.collapsed.clear();
                        if expanded {
                            panel
                                .collapsed
                                .extend(groups.iter().map(|group| group.to_string()));
                        }
                        cx.notify();
                    })
                },
            )
            .pin(pinned, move |_, _, cx| {
                pinning.update(cx, |panel, cx| panel.toggle_pin(cx))
            })
    }
}
