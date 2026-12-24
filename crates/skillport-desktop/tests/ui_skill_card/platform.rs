//! Platform cards: calls, rank, source and the read-only mark in both
//! presentations.

use super::*;
use skillport_desktop::ui::skill_card::{LifetimeUsage, PlatformCard, SourceKind};

fn card(key: &'static str) -> PlatformCard {
    PlatformCard::new(
        CardCore::new(key, format!("{key}-skill")).description("Reviews a diff for bugs"),
        PlatformRef::new("claude-code", "Claude Code"),
    )
}

fn used(key: &'static str) -> PlatformCard {
    let mut card = card(key);
    card.usage_30d = Some(3);
    card.lifetime = Some(LifetimeUsage {
        rank: Some(2),
        count: 41,
    });
    card
}

#[gpui::test]
fn grid_footer_holds_the_source_and_both_figures_and_no_platform_switch(cx: &mut TestAppContext) {
    let mut repository = used("repo");
    repository.repository = Some("anthropics/skills".into());
    let (_view, cx) = mount_cards(
        cx,
        Presentation::Grid,
        vec![repository, used("plain")],
        CardList::selectable,
    );
    for key in ["repo", "plain"] {
        let part = |cx: &mut _, part: &str| get(cx, format!("skill-card-{part}-{key}"));
        let card = get(cx, format!("skill-card-{key}"));
        let summary = part(cx, "summary");
        let (source, recent, rank) = (part(cx, "source"), part(cx, "recent"), part(cx, "rank"));
        assert!(source.top() >= summary.bottom());
        assert!(
            source.right() <= recent.left() && recent.right() <= rank.left(),
            "{key}: source left, figures right: {source:?} {recent:?} {rank:?}"
        );
        assert!(
            card.right() - rank.right() <= gpui::px(17.),
            "{key}: figures end at the card padding"
        );
        assert!((source.center().y - rank.center().y).abs() <= gpui::px(1.));
        assert!(
            find(cx, format!("skill-card-platform-{key}-claude-code")).is_none()
                && find(cx, format!("skill-card-platforms-more-{key}")).is_none(),
            "{key}: no platform switch or placeholder"
        );
    }
    assert!(find(cx, "skill-card-source-dot-repo".into()).is_some());
    assert!(
        find(cx, "skill-card-source-dot-plain".into()).is_none(),
        "the category has no repository dot"
    );
}

#[gpui::test]
fn figures_stay_away_until_loaded_and_read_only_rows_say_so(cx: &mut TestAppContext) {
    for presentation in Presentation::ALL {
        let mut idle = card("idle");
        idle.usage_30d = Some(0);
        idle.lifetime = Some(LifetimeUsage {
            rank: None,
            count: 0,
        });
        let mut locked = used("locked");
        locked.read_only = true;
        let mut plugin = used("plugin");
        plugin.read_only = true;
        plugin.source_kind = SourceKind::Plugin;
        let (_view, cx) = mount_cards(
            cx,
            presentation,
            vec![card("pending"), idle, locked, plugin],
            CardList::selectable,
        );
        let mut has = |part: &str| find(cx, format!("skill-card-{part}")).is_some();
        assert!(!has("recent-pending") && !has("rank-pending"));
        assert!(has("recent-idle") && has("rank-idle"));
        assert!(has("read-only-locked") && has("recent-locked") && has("rank-locked"));
        assert!(!has("read-only-idle"));
        assert!(
            has("source-plugin") && !has("read-only-plugin"),
            "the plugin source is the read-only mark"
        );
    }
}

#[gpui::test]
fn a_narrow_list_gives_up_secondary_figures_before_name_selection_and_actions(
    cx: &mut TestAppContext,
) {
    let mut row = used("row");
    row.core.name = "a-rather-long-skill-name-that-needs-room".into();
    let (_view, cx) = mount_cards(
        cx,
        Presentation::List,
        vec![row, used("other")],
        CardList::selectable,
    );
    for (width, recent, rank) in [
        (900., true, true),
        (560., true, true),
        (500., false, true),
        (400., false, false),
        (320., false, false),
    ] {
        cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(400.)));
        redraw(cx);
        for key in ["row", "other"] {
            assert_eq!(
                (
                    find(cx, format!("skill-card-recent-{key}")).is_some(),
                    find(cx, format!("skill-card-rank-{key}")).is_some()
                ),
                (recent, rank),
                "{key} at {width}"
            );
            let select = get(cx, format!("skill-card-select-{key}"));
            let actions = get(cx, format!("skill-card-actions-{key}"));
            assert!(select.left() >= gpui::px(0.) && actions.right() <= gpui::px(width));
            assert_eq!(actions.size.width, gpui::px(68.));
        }
        let name = get(cx, "skill-card-name-row".into());
        assert!(
            name.size.width >= gpui::px(180.),
            "the name keeps its room at {width}: {name:?}"
        );
        cx.simulate_mouse_move(name.center(), None, Modifiers::default());
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        assert!(
            find(
                cx,
                "flat-tooltip:a-rather-long-skill-name-that-needs-room".into()
            )
            .is_some(),
            "hovering a cut-off name shows all of it"
        );
        cx.simulate_mouse_move(
            point(gpui::px(1.), gpui::px(390.)),
            None,
            Modifiers::default(),
        );
    }
}

/// The tooltip text, if any, that hovering `selector` brings up.
fn hover_tip(cx: &mut VisualTestContext, selector: String, tip: &str) -> Option<Bounds<Pixels>> {
    let at = get(cx, selector);
    cx.simulate_mouse_move(
        point(at.left() + gpui::px(20.), at.top() + gpui::px(4.)),
        None,
        Modifiers::default(),
    );
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    let shown = find(cx, format!("flat-tooltip:{tip}"));
    cx.simulate_mouse_move(
        point(gpui::px(1.), gpui::px(590.)),
        None,
        Modifiers::default(),
    );
    redraw(cx);
    shown
}

#[gpui::test]
fn hovering_a_description_shows_all_of_it_outside_central(cx: &mut TestAppContext) {
    let long = "Reviews a diff for bugs, then for style, then for tests. ".repeat(8);
    let long = long.trim();
    for presentation in Presentation::ALL {
        let mut plain = card("plain");
        plain.core.description = Some(long.to_string().into());
        let mut ai = card("ai");
        ai.core.ai_summary = Some(long.to_string().into());
        let (_view, cx) = mount_cards(cx, presentation, vec![plain, ai], CardList::selectable);
        let tip = hover_tip(cx, "skill-card-summary-plain".into(), long)
            .unwrap_or_else(|| panic!("{presentation:?}: the full description"));
        assert!(
            tip.size.width <= gpui::px(360.) && tip.size.height > gpui::px(60.),
            "{presentation:?}: it wraps: {tip:?}"
        );
        assert!(
            hover_tip(
                cx,
                "skill-card-summary-ai".into(),
                &format!("AI summary · {long}")
            )
            .is_some(),
            "{presentation:?}: an AI summary stays labelled as one"
        );

        let core = CardCore::new("k", "k-skill").description(long.to_string());
        let (_view, cx) = mount_cards(
            cx,
            presentation,
            vec![CentralCard::new(core)],
            CardList::selectable,
        );
        assert!(
            hover_tip(cx, "skill-card-summary-k".into(), long).is_none(),
            "{presentation:?}: Central is unchanged"
        );
    }
}
