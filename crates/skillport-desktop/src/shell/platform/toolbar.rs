use super::*;
use crate::ui::{Glyph, NavIcon, NavRow, Segmented};

impl PlatformPage {
    pub(super) fn show_sources(&self) -> bool {
        self.agent.id == "claude-code"
            || self
                .rows
                .as_ref()
                .is_some_and(|rows| rows.items.iter().any(|r| r.plugin))
    }

    fn refresh(&self, cx: &mut Context<Self>) {
        let target = self.catalog.read(cx).target.clone();
        self.deps
            .platforms
            .update(cx, |m, cx| m.rescan_for(Some(target), cx));
    }

    pub(super) fn header(&self, open: bool, cx: &mut Context<Self>) -> PageHeader {
        let list = self.list.clone();
        let subtitle = if self.id.as_ref() == UNIVERSAL_TARGET_ID {
            format!(
                "{} · {}",
                t(keys::platformTargets::universalScope),
                self.agent.global_skills_dir
            )
        } else {
            self.agent.global_skills_dir.clone()
        };
        PageHeader::new("platform-header", self.title())
            .subtitle(subtitle)
            .action(
                IconButton::new(
                    "platform-origins",
                    if open {
                        IconName::PanelLeftClose
                    } else {
                        IconName::PanelLeftOpen
                    },
                    t(p::originNav::label),
                )
                .expanded(open)
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.open = Some(!open);
                    cx.notify();
                })),
            )
            .action(presentation_toggle(
                "platform-presentation",
                list.read(cx).presentation(),
                move |p, _, cx| list.update(cx, |l, cx| l.set_presentation(p, cx)),
            ))
            .action(
                div().debug_selector(|| "platform-refresh".into()).child(
                    IconButton::new("refresh", IconName::RefreshCw, t(keys::common::refresh))
                        .disabled(self.busy(cx))
                        .on_click(cx.listener(|page, _, _, cx| page.refresh(cx))),
                ),
            )
    }

    pub(super) fn origins(&mut self, cx: &Context<Self>) -> impl IntoElement {
        let nav = &self.results.nav;
        let count = nav.repos.len() + 5;
        let sizes = self.origins.sizes(count);
        div()
            .w(size::SIDEBAR_W)
            .h_full()
            .flex_shrink_0()
            .px(spacing::SM)
            .py(spacing::XS)
            .border_r_1()
            .border_color(theme::tokens(cx).divider)
            .child(
                ui::virtual_list(
                    cx.entity(),
                    "platform-origins-list",
                    sizes,
                    |page, range, _, cx| range.map(|i| page.origin(i, cx)).collect(),
                )
                .size_full(),
            )
    }

    fn origin(&self, index: usize, cx: &Context<Self>) -> impl IntoElement {
        use p::originNav as n;
        let nav = &self.results.nav;
        let (origin, key, text, count, glyph) = match index {
            0 => (
                Origin::All,
                "all".into(),
                t(n::all),
                nav.total,
                Glyph::Layers,
            ),
            1 => (
                Origin::Central,
                "central".into(),
                t(n::central),
                nav.central,
                Glyph::Blocks,
            ),
            2 => (
                Origin::Standalone,
                "standalone".into(),
                t(n::standalone),
                nav.standalone,
                Glyph::FolderSearch,
            ),
            3 => (
                Origin::Cli,
                "cli".into(),
                t(n::skillsCli),
                nav.cli,
                Glyph::Terminal,
            ),
            4 => (
                Origin::Unassigned,
                "unassigned".into(),
                t(n::unassigned),
                nav.unassigned,
                Glyph::GitBranch,
            ),
            _ => {
                let (id, label, count) = &nav.repos[index - 5];
                (
                    Origin::Repository(id.clone()),
                    format!("repo-{id}"),
                    SharedString::from(label.clone()),
                    *count,
                    Glyph::GitBranch,
                )
            }
        };
        let id = SharedString::from(format!("platform-origin-{key}"));
        let row = NavRow::new(id.clone(), text, NavIcon::Glyph(glyph))
            .count(Some(count))
            .automation_id(id)
            .selected(self.view.origin == origin)
            .on_click(cx.listener(move |page, _, _, cx| {
                page.view.origin = origin.clone();
                page.project(false, cx);
            }));
        div().h(size::NAV_ROW).child(row)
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

    pub(super) fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use p::{sortDirections as d, sortFields as f, sourceFilter as s};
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
        let groups = vec![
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
        ];
        let mut bar = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(spacing::SM)
            .px(spacing::MD)
            .py(spacing::SM);
        if self.show_sources() {
            let sources = [Source::All, Source::User, Source::Plugin];
            let count = self
                .rows
                .as_ref()
                .map(|r| r.items.len())
                .unwrap_or_default();
            let plugins = self
                .rows
                .as_ref()
                .map(|r| r.items.iter().filter(|r| r.plugin).count())
                .unwrap_or_default();
            let page = cx.weak_entity();
            let tabs = Segmented::tabs("platform-sources", t(p::sourceFilterTabsLabel))
                .items(
                    [
                        (s::all, count),
                        (s::user, count - plugins),
                        (s::plugin, plugins),
                    ]
                    .map(|(key, n)| format!("{} · {n}", t(key)).into()),
                )
                .selected(
                    sources
                        .iter()
                        .position(|source| *source == self.view.source)
                        .unwrap_or(0),
                )
                .on_change(move |index, _, cx| {
                    page.update(cx, |this, cx| {
                        this.view.source = sources[index];
                        this.view.origin = Origin::All;
                        this.project(false, cx);
                    })
                    .ok();
                });
            bar = bar.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .child(tabs)
                    .child(self.cleanup(cx)),
            );
        } else {
            bar = bar.child(self.cleanup(cx));
        }
        bar.child(
            div()
                .flex()
                .items_center()
                .gap(spacing::XS)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .debug_selector(|| "platform-search".into())
                        .child(ui::search_input("platform-input", &self.input)),
                )
                .child(menu("platform-sort", t(keys::central::toolbarSort), sort))
                .child(menu(
                    "platform-group",
                    t(p::toolbarViewSectionGroup),
                    groups,
                )),
        )
    }

    pub(super) fn empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let filtered = self.view.source != Source::All
            || self.view.origin != Origin::All
            || !self.view.query.is_empty();
        let message = if self.results.nav.total == 0 {
            t_with(p::noSkills, &[("name", &self.title())])
        } else if self.results.before_search == 0 {
            t(p::originNav::emptyFiltered)
        } else {
            t_with(p::noMatch, &[("query", &self.view.query)])
        };
        let action = Button::new(
            "clear",
            t(if filtered {
                p::originNav::clearFilter
            } else {
                keys::common::refresh
            }),
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            if filtered {
                this.view.source = Source::All;
                this.view.origin = Origin::All;
                this.view.query.clear();
                this.input
                    .update(cx, |input, cx| input.set_value("", window, cx));
                this.project(false, cx);
            } else {
                this.refresh(cx);
            }
        }));
        EmptyState::new("platform-empty", message)
            .action(
                div()
                    .debug_selector(|| "platform-clear".into())
                    .child(action),
            )
            .into_any_element()
    }
}

fn menu(id: &'static str, label: SharedString, items: Vec<MenuItem>) -> impl IntoElement {
    div().debug_selector(move || id.into()).child(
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
