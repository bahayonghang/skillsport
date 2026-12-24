//! Search, the menus beside it, the tabs and the ways out of an empty result.
use super::*;
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::Segmented;
use gpui::{Focusable as _, Role, ScrollStrategy, StatefulInteractiveElement as _};

impl PlatformPage {
    pub(super) fn counts(&self) -> [usize; 2] {
        self.rows
            .as_ref()
            .map(|rows| rows.counts())
            .unwrap_or_default()
    }

    /// `Read-only plugins`, or `Read-only` once other read-only skills count too.
    fn tab_label(&self, tab: Tab) -> SharedString {
        t(match tab {
            Tab::Manageable => p::tabs::manageable,
            Tab::ReadOnly
                if self
                    .rows
                    .as_ref()
                    .is_none_or(|rows| rows.read_only_is_plugins()) =>
            {
                p::tabs::plugins
            }
            Tab::ReadOnly => p::tabs::readOnly,
        })
    }

    /// Show `tab` from its start. The facet filter belongs to the old tab, the
    /// search does not.
    fn show_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.view.tab = tab;
        self.view.origin = Origin::All;
        self.sync_dock(cx);
        self.list
            .read(cx)
            .scroll_handle()
            .scroll_to_item(0, ScrollStrategy::Top);
        self.project(false, cx);
    }

    /// The button that follows a search into the other tab.
    fn show_other(&self, tag: &'static str, cx: &Context<Self>) -> impl IntoElement {
        let tab = self.results.tab.other();
        div().debug_selector(move || tag.into()).child(
            Button::new(
                tag,
                t_with(p::tabs::showOther, &[("tab", &self.tab_label(tab))]),
            )
            .on_click(cx.listener(move |page, _, window, cx| {
                page.show_tab(tab, cx);
                // The button is gone with the old tab.
                page.list.focus_handle(cx).focus(window, cx);
            })),
        )
    }

    fn choice(
        &self,
        id: &'static str,
        label: i18n::Key,
        selected: bool,
        change: impl Fn(&mut View) + 'static,
        cx: &Context<Self>,
    ) -> MenuItem {
        let weak = cx.weak_entity();
        MenuItem::new(id, t(label), move |_, cx| {
            weak.update(cx, |page, cx| {
                change(&mut page.view);
                page.project(false, cx);
            })
            .ok();
        })
        .checked(selected)
    }

    fn sort_items(&self, cx: &Context<Self>) -> Vec<MenuItem> {
        use p::{sortDirections as d, sortFields as f};
        let mut sort = vec![];
        for (field, id, key) in [
            (Sort::Repository, "repo", f::repository),
            (Sort::Name, "name", f::name),
            (Sort::Installed, "installed", f::installedAt),
            (Sort::Updated, "updated", f::updatedAt),
            (Sort::Calls, "calls", f::callCount),
        ] {
            sort.push(self.choice(
                id,
                key,
                self.view.sort == field,
                move |view| view.sort = field,
                cx,
            ));
        }
        sort.push(self.choice(
            "asc",
            d::asc,
            self.view.ascending,
            |v| v.ascending = true,
            cx,
        ));
        sort.push(self.choice(
            "desc",
            d::desc,
            !self.view.ascending,
            |v| v.ascending = false,
            cx,
        ));
        sort
    }

    fn group_items(&self, cx: &Context<Self>) -> Vec<MenuItem> {
        vec![
            self.choice(
                "none",
                p::groupBy::none,
                !self.view.grouped,
                |v| v.grouped = false,
                cx,
            ),
            self.choice(
                "groups",
                p::groupBy::repository,
                self.view.grouped,
                |v| v.grouped = true,
                cx,
            ),
        ]
    }

    pub(super) fn toolbar(&self, cx: &Context<Self>) -> impl IntoElement {
        let search = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(spacing::XS)
            .w_full()
            .min_w_0()
            .child(
                div()
                    .flex_1()
                    .min_w(size::SELECT_MIN_W)
                    .debug_selector(|| "platform-search".into())
                    .child(ui::search_input("platform-input", &self.input)),
            )
            .children((self.view.tab == Tab::Manageable).then(|| {
                menu(
                    "platform-select",
                    t(p::selectMenu),
                    self.selection_items(cx),
                )
            }))
            .child(menu(
                "platform-sort",
                t(keys::central::toolbarSort),
                self.sort_items(cx),
            ))
            .child(menu(
                "platform-group",
                t(p::toolbarViewSectionGroup),
                self.group_items(cx),
            ));
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .border_b_1()
            .border_color(theme::tokens(cx).divider)
            .child(ui::CommandBar::new("platform-commands").leading(search))
            .children(self.filters(cx))
            .children(self.scan_notice(cx))
            .children(self.other_matches(cx))
    }

    /// The tabs, only with read-only skills, and the way out of a facet filter.
    fn filters(&self, cx: &Context<Self>) -> Option<gpui::Div> {
        let counts = self.counts();
        let page = cx.weak_entity();
        let tabs = (counts[1] > 0).then(|| {
            Segmented::filter_tabs("platform-tabs", t(p::tabs::label))
                .items([0, 1].map(|i| {
                    SharedString::from(format!("{} {}", self.tab_label(Tab::ALL[i]), counts[i]))
                }))
                .selected(usize::from(self.view.tab == Tab::ReadOnly))
                .on_change(move |index, _, cx| {
                    page.update(cx, |page, cx| page.show_tab(Tab::ALL[index], cx))
                        .ok();
                })
        });
        let clear = (self.view.origin != Origin::All).then(|| {
            div()
                .debug_selector(|| "platform-clear-facet".into())
                .child(
                    Button::new("platform-clear-facet", t(p::originNav::clearFilter))
                        .ghost()
                        .on_click(cx.listener(|page, _, _, cx| {
                            page.view.origin = Origin::All;
                            page.project(false, cx);
                        })),
                )
        });
        (tabs.is_some() || clear.is_some()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(spacing::SM)
                .px(spacing::PAGE)
                .min_h(size::COMMAND_BAR)
                .flex_shrink_0()
                .children(tabs)
                .children(clear)
        })
    }

    /// Matches of the search that the open tab does not show.
    fn other_matches(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let count = self.results.other_tab;
        (count > 0).then(|| {
            let text = t_with(
                p::tabs::otherMatches,
                &[
                    ("count", &count.to_string()),
                    ("tab", &self.tab_label(self.results.tab.other())),
                ],
            );
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(spacing::SM)
                .px(spacing::PAGE)
                .pb(spacing::SM)
                .debug_selector(|| "platform-other-tab".into())
                .child(status("platform-other-tab-count", text, cx))
                .child(self.show_other("platform-other-tab-show", cx))
        })
    }

    pub(super) fn empty(&self, cx: &Context<Self>) -> AnyElement {
        let searching = !self.view.query.trim().is_empty();
        let filtered = searching || self.view.origin != Origin::All;
        let message = if searching {
            t_with(p::noMatch, &[("query", &self.view.query)])
        } else if self.counts()[1] > 0 {
            t_with(p::tabs::noManageable, &[("name", &self.title())])
        } else {
            t_with(p::noSkills, &[("name", &self.title())])
        };
        let action = if filtered {
            div()
                .flex()
                .flex_wrap()
                .justify_center()
                .gap(spacing::SM)
                .children(
                    (self.results.other_tab > 0)
                        .then(|| self.show_other("platform-empty-other-tab", cx)),
                )
                .child(div().debug_selector(|| "platform-clear".into()).child(
                    Button::new("clear", t(p::originNav::clearFilter)).on_click(cx.listener(
                        |page, _, window, cx| {
                            page.view.origin = Origin::All;
                            page.view.query.clear();
                            page.input
                                .update(cx, |input, cx| input.set_value("", window, cx));
                            page.project(false, cx);
                        },
                    )),
                ))
        } else {
            div()
                .debug_selector(|| "platform-empty-refresh".into())
                .child(
                    Button::new("empty-refresh", t(keys::common::refresh))
                        .on_click(cx.listener(|page, _, _, cx| page.refresh(cx))),
                )
        };
        EmptyState::new("platform-empty", message)
            .action(action)
            .into_any_element()
    }
}

/// A line that assistive technology announces when it appears.
pub(super) fn status(tag: &'static str, text: SharedString, cx: &App) -> gpui::Stateful<gpui::Div> {
    div()
        .id(tag)
        .debug_selector(move || tag.into())
        .role(Role::Status)
        .aria_label(text.clone())
        .text_role(TextRole::Meta)
        .text_color(theme::tokens(cx).muted)
        .child(text)
}

fn menu(id: &'static str, label: SharedString, items: Vec<MenuItem>) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .debug_selector(move || id.into())
        .child(
            Menu::new(
                id,
                Button::new(SharedString::from(format!("{id}-trigger")), label.clone())
                    .ghost()
                    .trailing_icon(IconName::ChevronDown),
                items,
            )
            .label(label),
        )
}
