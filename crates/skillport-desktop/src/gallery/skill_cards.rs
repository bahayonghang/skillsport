//! Gallery pages 4 (list) and 5 (grid): every `SkillCard` scenario with its
//! states pinned (selected range, hover, keyboard focus, busy), a live
//! `CardList` to try selection and keys by hand, and the skeletons.
//!
//! Skill names, descriptions, tags and paths below are sample data (what a
//! library would contain), not interface text.

use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Styled as _,
    Window,
};

use super::{card, Gallery};
use crate::i18n::{keys, t};
use crate::theme;
use crate::theme::tokens::{radius, size, skill_card as geo, spacing};
use crate::ui::skill_card::{
    presentation_toggle, BarJoin, CardCore, CardList, CentralCard, CollectionCard, InstallOrigin,
    LifetimeUsage, LinkType, LinkedProject, MarketplaceCard, Placement, PlacementState,
    PlatformCard, PlatformRef, PlatformToggle, Presentation, ProjectCard, ProjectOrigin, SkillCard,
    SkillsCliCard, SourceKind, UpdateState, UpdateStatus,
};
use crate::ui::{PlatformIconState, Preview};

/// Cards in the live list.
const LIVE_CARDS: usize = 200;

/// The live lists (one per presentation) and the skeleton lists.
pub(crate) struct CardSamples {
    live: [Entity<CardList<CentralCard>>; 2],
    loading: [Entity<CardList<CentralCard>>; 2],
}

impl CardSamples {
    pub(crate) fn new(cx: &mut Context<Gallery>) -> Self {
        let make = |id: &'static str, presentation, loading, cx: &mut Context<Gallery>| {
            cx.new(|cx| {
                let mut list = CardList::new(id, presentation, cx).selectable();
                if loading {
                    list.set_loading(true, cx);
                } else {
                    list.set_cards(live_cards(), cx);
                }
                list
            })
        };
        Self {
            live: [
                make("gallery-live-list", Presentation::List, false, cx),
                make("gallery-live-grid", Presentation::Grid, false, cx),
            ],
            loading: [
                make("gallery-loading-list", Presentation::List, true, cx),
                make("gallery-loading-grid", Presentation::Grid, true, cx),
            ],
        }
    }
}

fn platform(id: &str, name: &str) -> PlatformRef {
    PlatformRef::new(id, name)
}

fn platforms(count: usize) -> Vec<PlatformRef> {
    const ALL: [(&str, &str); 8] = [
        ("claude-code", "Claude Code"),
        ("codex", "Codex"),
        ("cursor", "Cursor"),
        ("gemini", "Gemini CLI"),
        ("grok", "Grok"),
        ("kiro", "Kiro"),
        ("opencode", "OpenCode"),
        ("windsurf", "Windsurf"),
    ];
    ALL.iter()
        .take(count)
        .map(|(id, name)| platform(id, name))
        .collect()
}

fn tags(names: &[&str]) -> Vec<gpui::SharedString> {
    names.iter().map(|name| (*name).into()).collect()
}

fn live_cards() -> Vec<CentralCard> {
    (0..LIVE_CARDS)
        .map(|i| {
            let mut card = CentralCard::new(
                CardCore::new(format!("live-{i}"), format!("sample-skill-{i:03}"))
                    .description("Sample description for the live list"),
            );
            card.installed = platforms(i % 9);
            card.tags = tags(&["docs", "testing", "review", "ops"][..i % 5]);
            if i % 7 == 3 {
                card.update = Some(UpdateState::new(UpdateStatus::UpdateAvailable));
            }
            card
        })
        .collect()
}

fn central(key: &str, name: &str) -> CentralCard {
    let mut card = CentralCard::new(
        CardCore::new(key, name).description("Read, fill and merge PDF forms from the terminal"),
    );
    card.tags = tags(&["pdf", "forms", "office", "docs"]);
    card.installed = platforms(3);
    card.repository = Some("anthropics/skills".into());
    card.usage_30d = Some(12);
    card.linked_projects = vec![LinkedProject {
        project_id: "site".into(),
        path: "D:/work/site".into(),
    }];
    card
}

/// Every scenario, with the states a screenshot should show.
fn scenario_cards(presentation: Presentation) -> Vec<AnyElement> {
    let first = central("central-a", "pdf-tools");
    let mut middle = central("central-b", "frontend-design");
    middle.core = middle
        .core
        .ai_summary("Builds distinctive production interfaces");
    middle.installed = platforms(8);
    middle.tags = tags(&["ui"]);
    middle.update = Some(UpdateState::new(UpdateStatus::UpdateAvailable));
    let mut last = central("central-c", "release-notes");
    let mut failed = UpdateState::new(UpdateStatus::Error);
    failed.error = Some("Network unreachable".into());
    last.update = Some(failed);
    last.installed.clear();

    let mut linked = PlatformCard::new(
        CardCore::new("platform-a", "code-review").description("Review a diff for bugs"),
        platform("claude-code", "Claude Code"),
    );
    linked.link_type = LinkType::Symlink;
    linked.install_origin = Some(InstallOrigin::Central);
    linked.repository = Some("anthropics/skills".into());
    linked.usage_30d = Some(6);
    linked.lifetime = Some(LifetimeUsage {
        rank: Some(2),
        count: 41,
    });
    let mut plugin = PlatformCard::new(
        CardCore::new("platform-b", "commit-helper").description("Draft commit messages"),
        platform("claude-code", "Claude Code"),
    );
    plugin.source_kind = SourceKind::Plugin;
    plugin.read_only = true;
    plugin.usage_30d = Some(0);
    plugin.lifetime = Some(LifetimeUsage {
        rank: None,
        count: 0,
    });

    let mut project = ProjectCard::new(
        CardCore::new("project-a", "deploy-checklist").description("Pre-deploy checks"),
        ProjectOrigin::Central,
    );
    project.installed = vec![platform("codex", "Codex")];
    project.switches = vec![
        PlatformToggle::new(platform("codex", "Codex"), PlatformIconState::Installed),
        PlatformToggle::new(platform("kiro", "Kiro"), PlatformIconState::Uninstalled),
        PlatformToggle::new(platform("grok", "Grok"), PlatformIconState::Occupied),
        PlatformToggle::new(platform("trae", "Trae"), PlatformIconState::Uninstalled)
            .enabled(false),
    ]
    .into();
    let mut market = MarketplaceCard::new(
        CardCore::new("market-a", "data-analysis").description("Explore CSV and Parquet data"),
    );
    market.publisher = Some("acme/skills".into());
    market.tags = tags(&["data", "python", "charts"]);
    let mut cli = SkillsCliCard::new(CardCore::new("cli-a", "web-research"));
    cli.path = Some("~/.agents/skills/web-research".into());
    cli.placements = vec![
        Placement {
            platform: platform("claude-code", "Claude Code"),
            state: PlacementState::ManagedLink,
        },
        Placement {
            platform: platform("codex", "Codex"),
            state: PlacementState::ManagedLink,
        },
    ];
    cli.update_available = true;
    let collection = CollectionCard::new(
        CardCore::new("collection-a", "api-docs").description("Write API reference pages"),
    );

    let p = presentation;
    let list = p == Presentation::List;
    let bar = |join| if list { join } else { BarJoin::None };
    let selected = |card: SkillCard<CentralCard>| card.selection(true, |_, _, _| {});
    vec![
        selected(
            SkillCard::new(first)
                .presentation(p)
                .bar(bar(BarJoin::First)),
        )
        .into_any_element(),
        selected(
            SkillCard::new(middle)
                .presentation(p)
                .bar(bar(BarJoin::Middle)),
        )
        .into_any_element(),
        selected(SkillCard::new(last).presentation(p).bar(bar(BarJoin::Last))).into_any_element(),
        SkillCard::new(linked)
            .presentation(p)
            .selection(false, |_, _, _| {})
            .preview(Preview::Hover)
            .into_any_element(),
        SkillCard::new(plugin).presentation(p).into_any_element(),
        SkillCard::new(project)
            .presentation(p)
            .preview(Preview::FocusVisible)
            .into_any_element(),
        SkillCard::new(market).presentation(p).into_any_element(),
        SkillCard::new(cli)
            .presentation(p)
            .selection(false, |_, _, _| {})
            .busy(true)
            .into_any_element(),
        SkillCard::new(collection)
            .presentation(p)
            .into_any_element(),
    ]
}

pub(super) fn render(
    gallery: &mut Gallery,
    presentation: Presentation,
    _: &mut Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    let tokens = theme::tokens(cx);
    let index = presentation.index();
    let live = gallery.cards.live[index].clone();
    let loading = gallery.cards.loading[index].clone();
    let toggle_target = live.clone();
    let cards = scenario_cards(presentation);
    let samples = match presentation {
        // List rows sit on the content background (the selection token is
        // only legal there).
        Presentation::List => gpui::div()
            .flex()
            .flex_col()
            .bg(tokens.content_bg)
            .border_1()
            .border_color(tokens.border)
            .rounded(radius::CARD)
            .overflow_hidden()
            .children(cards),
        Presentation::Grid => {
            let mut rows = gpui::div().flex().flex_col().gap(geo::GRID_GAP);
            let mut cards = cards.into_iter().peekable();
            while cards.peek().is_some() {
                rows = rows.child(
                    gpui::div()
                        .flex()
                        .flex_row()
                        .gap(geo::GRID_GAP)
                        .children(cards.by_ref().take(3)),
                );
            }
            rows
        }
    };
    let title = match presentation {
        Presentation::List => t(keys::gallery::skillCardsList),
        Presentation::Grid => t(keys::gallery::skillCardsGrid),
    };
    gpui::div()
        .flex()
        .flex_col()
        .gap(spacing::LG)
        .child(card("gallery-skill-cards", title, cx).child(samples))
        .child(
            card("gallery-skill-live", t(keys::gallery::list), cx)
                .child(presentation_toggle(
                    "gallery-presentation",
                    live.read(cx).presentation(),
                    move |choice, _, cx| {
                        toggle_target.update(cx, |list, cx| list.set_presentation(choice, cx));
                    },
                ))
                .child(
                    gpui::div()
                        .h(size::GALLERY_LIST_H)
                        .border_1()
                        .border_color(tokens.border)
                        .rounded(radius::CARD)
                        .bg(tokens.content_bg)
                        .overflow_hidden()
                        .child(live),
                ),
        )
        .child(
            card(
                "gallery-skill-loading",
                t(keys::gallery::skillCardsLoading),
                cx,
            )
            .child(
                gpui::div()
                    .bg(tokens.content_bg)
                    .rounded(radius::CARD)
                    .overflow_hidden()
                    .child(loading),
            ),
        )
        .into_any_element()
}
