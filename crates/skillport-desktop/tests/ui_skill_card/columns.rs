//! List rows keep only the columns their scenario declares, and rows of one
//! list line up whatever values they have.

use super::*;
use skillport_desktop::ui::skill_card::{
    CollectionCard, MarketplaceCard, Placement, PlacementState, PlatformCard, ProjectCard,
    ProjectOrigin, SkillsCliCard, SourceKind, VaultCard,
};

const LONG: &str = "A description long enough to fill whatever room the columns leave it, at any width these tests use, so that its right edge marks the first column drawn on the row.";

fn core(key: &'static str) -> CardCore {
    CardCore::new(key, format!("{key}-skill")).description(LONG)
}

fn claude() -> PlatformRef {
    PlatformRef::new("claude-code", "Claude Code")
}

/// The right edge of each row's description at `width`.
fn description_edges<S: Scenario>(
    cx: &mut TestAppContext,
    width: f32,
    cards: Vec<S>,
    configure: impl FnOnce(CardList<S>) -> CardList<S>,
) -> Vec<f32> {
    let keys: Vec<_> = cards.iter().map(|card| card.core().key.clone()).collect();
    let (_view, cx) = mount_cards(cx, Presentation::List, cards, configure);
    cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(600.)));
    redraw(cx);
    keys.iter()
        .map(|key| f32::from(get(cx, format!("skill-card-summary-{key}")).right()))
        .collect()
}

fn plugin(key: &'static str) -> PlatformCard {
    let mut card = PlatformCard::new(core(key), claude());
    card.source_kind = SourceKind::Plugin;
    card.read_only = true;
    card
}

fn cli(key: &'static str, state: PlacementState) -> SkillsCliCard {
    let mut card = SkillsCliCard::new(core(key));
    card.path = Some(LONG.into());
    card.placements = vec![Placement {
        platform: claude(),
        state,
    }];
    card
}

fn vault(key: &'static str, central: bool) -> VaultCard {
    VaultCard {
        core: core(key),
        vault: "notes".into(),
        central,
    }
}

#[gpui::test]
fn scenarios_reserve_no_column_they_do_not_declare(cx: &mut TestAppContext) {
    // Row: 12 px padding, 8 px gaps, 32 px actions with 4 px between them.
    const W: f32 = 1200.;
    let one_action = W - 12. - 32. - 8.;
    let two_actions = one_action - 36.;
    assert_eq!(
        description_edges(cx, W, vec![CollectionCard::new(core("a"))], |l| l),
        [two_actions],
        "collection: no column at all"
    );
    assert_eq!(
        description_edges(
            cx,
            W,
            vec![ProjectCard::new(
                core("a"),
                claude(),
                ProjectOrigin::Central
            )],
            |l| l
        ),
        [one_action - 64. - 8.],
        "project: install dots"
    );
    assert_eq!(
        description_edges(cx, W, vec![MarketplaceCard::new(core("a"))], |l| l),
        [one_action - 176. - 8.],
        "marketplace: tags"
    );
    assert_eq!(
        description_edges(cx, W, vec![vault("a", false)], |l| l),
        [two_actions - 132. - 8.],
        "vault: status"
    );
    assert_eq!(
        description_edges(
            cx,
            W,
            vec![cli("a", PlacementState::ManagedLink)],
            CardList::selectable
        ),
        [two_actions - 64. - 8. - 132. - 8.],
        "skills CLI: install dots and status"
    );
    assert_eq!(
        description_edges(
            cx,
            W,
            vec![PlatformCard::new(core("a"), claude())],
            CardList::selectable
        ),
        [two_actions - 112. - 8. - 88. - 8.],
        "platform: recent calls and all-time rank"
    );
}

#[gpui::test]
fn rows_with_and_without_values_line_up_at_every_width(cx: &mut TestAppContext) {
    let aligned = |label: &str, width: f32, edges: Vec<f32>| {
        assert!(
            edges.iter().all(|edge| *edge == edges[0]),
            "{label} at {width}: {edges:?}"
        );
    };
    for width in [480., 640., 800., 1200.] {
        let mut tagged = MarketplaceCard::new(core("a"));
        tagged.tags = vec!["pdf".into()];
        let mut bare = MarketplaceCard::new(core("b"));
        bare.installable = false;
        let edges = description_edges(cx, width, vec![tagged, bare], |l| l);
        aligned("marketplace", width, edges);

        let edges = description_edges(cx, width, vec![vault("a", true), vault("b", false)], |l| l);
        aligned("vault", width, edges);

        let rows = vec![
            cli("a", PlacementState::ManagedLink),
            cli("b", PlacementState::Conflict),
        ];
        let edges = description_edges(cx, width, rows, CardList::selectable);
        aligned("skills CLI", width, edges);

        // Read-only rows have no actions; the others have two.
        let rows = vec![PlatformCard::new(core("a"), claude()), plugin("b")];
        let edges = description_edges(cx, width, rows, CardList::selectable);
        aligned("platform", width, edges);
    }
}
