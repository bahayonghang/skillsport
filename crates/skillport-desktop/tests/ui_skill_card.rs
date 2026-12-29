//! SkillCard / CardList interaction (W2-01): actions reveal on hover and on
//! keyboard focus without the row changing width, checkbox and Shift ranges
//! join the selection bar, and the keyboard moves, selects and opens cards.

#[path = "ui_skill_card/columns.rs"]
mod columns;
#[path = "ui_skill_card/platform.rs"]
mod platform;
mod support;

use gpui::{
    point, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable as _, IntoElement,
    Modifiers, MouseButton, ParentElement as _, Pixels, Render, SharedString, Styled as _,
    Subscription, TestAppContext, VisualTestContext, Window,
};
use skillport_desktop::ui::skill_card::{
    CardCore, CardList, CardListEvent, CentralCard, PlatformRef, PlatformToggle, Presentation,
    Scenario, SelectableScenario,
};
use skillport_desktop::ui::PlatformIconState;
use support::ui::{focus, is_focused, mount, press, redraw, Log};

struct Harness<S: Scenario = CentralCard> {
    list: Entity<CardList<S>>,
    events: Log,
    _subscription: Subscription,
}

impl<S: Scenario> Render for Harness<S> {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div().size_full().child(self.list.clone())
    }
}

fn cards(count: usize) -> Vec<CentralCard> {
    (0..count)
        .map(|i| {
            let mut card = CentralCard::new(
                CardCore::new(format!("k{i}"), format!("skill-{i}")).description("A test skill"),
            );
            card.installed = vec![PlatformRef::new("claude", "Claude Code")];
            card
        })
        .collect()
}

fn harness(
    cx: &mut TestAppContext,
    presentation: Presentation,
) -> (Entity<Harness>, &mut VisualTestContext) {
    mount_cards(cx, presentation, cards(8), CardList::selectable)
}

fn mount_cards<S: Scenario>(
    cx: &mut TestAppContext,
    presentation: Presentation,
    cards: Vec<S>,
    configure: impl FnOnce(CardList<S>) -> CardList<S>,
) -> (Entity<Harness<S>>, &mut VisualTestContext) {
    let (view, cx) = mount(cx, move |_, cx: &mut Context<Harness<S>>| {
        let list = cx.new(|cx| {
            let mut list = configure(CardList::new("test-list", presentation, cx));
            list.set_cards(cards, cx);
            list
        });
        let events = Log::default();
        let sink = events.clone();
        let subscription = cx.subscribe(&list, move |_, _, event, _| {
            sink.push(match event {
                CardListEvent::Action { key, action } => format!("{key}:{action:?}"),
                CardListEvent::PlatformToggle { key, platform_id } => {
                    format!("{key}:platform:{platform_id}")
                }
                CardListEvent::SelectionChanged => "selection".into(),
                CardListEvent::PresentationChanged(p) => format!("presentation:{p:?}"),
            });
        });
        Harness {
            list,
            events,
            _subscription: subscription,
        }
    });
    redraw(cx);
    (view, cx)
}

fn list<S: Scenario>(view: &Entity<Harness<S>>, cx: &mut VisualTestContext) -> Entity<CardList<S>> {
    cx.update(|_, cx| view.read(cx).list.clone())
}

fn list_focus(view: &Entity<Harness>, cx: &mut VisualTestContext) -> FocusHandle {
    let list = list(view, cx);
    cx.update(|_, cx| list.focus_handle(cx))
}

fn events<S: Scenario>(view: &Entity<Harness<S>>, cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|_, cx| view.read(cx).events.entries())
}

fn click_expect<S: Scenario>(
    view: &Entity<Harness<S>>,
    cx: &mut VisualTestContext,
    target: &'static str,
    expected: &[&str],
) {
    let at = support::ui::bounds(cx, target);
    click_with(cx, at, Modifiers::default());
    let actual = cx.update(|_, cx| view.read(cx).events.take());
    assert_eq!(actual, expected, "{target}");
}

fn selected<S: SelectableScenario>(
    view: &Entity<Harness<S>>,
    cx: &mut VisualTestContext,
) -> Vec<SharedString> {
    let list = list(view, cx);
    cx.update(|_, cx| list.read(cx).selected_keys())
}

fn find(cx: &mut VisualTestContext, selector: String) -> Option<Bounds<Pixels>> {
    redraw(cx);
    let selector: &'static str = Box::leak(selector.into_boxed_str());
    cx.debug_bounds(selector)
}

fn get(cx: &mut VisualTestContext, selector: String) -> Bounds<Pixels> {
    find(cx, selector.clone()).unwrap_or_else(|| panic!("no element tagged {selector:?}"))
}

fn revealed(cx: &mut VisualTestContext, key: &str) -> bool {
    let shown = (1..4).all(|i| find(cx, format!("skill-card-action-{key}-{i}")).is_some());
    let hidden = (1..4).any(|i| find(cx, format!("skill-card-hidden-{key}-{i}")).is_some());
    assert_ne!(shown, hidden, "{key}: every slot is either shown or hidden");
    shown
}

fn click_with(cx: &mut VisualTestContext, at: Bounds<Pixels>, modifiers: Modifiers) {
    redraw(cx);
    cx.simulate_click(at.center(), modifiers);
    redraw(cx);
}

#[gpui::test]
fn platform_selection_skips_plugins_and_read_only_rows(cx: &mut TestAppContext) {
    use skillport_desktop::ui::skill_card::{PlatformCard, SourceKind};
    let rows = || {
        let make = |id| {
            PlatformCard::new(
                CardCore::new(id, "same"),
                PlatformRef::new("claude", "Claude"),
            )
        };
        let mut plugin = make("plugin");
        plugin.source_kind = SourceKind::Plugin;
        let mut locked = make("locked");
        locked.read_only = true;
        vec![make("user"), plugin, locked, make("last")]
    };
    let (list, cx) = mount(cx, |_, cx| {
        let mut list = CardList::new("platform-list", Presentation::List, cx).selectable();
        list.set_cards(rows(), cx);
        list
    });
    let selected = |cx: &mut VisualTestContext| cx.update(|_, cx| list.read(cx).selected_keys());
    let handle = cx.update(|_, cx| list.focus_handle(cx));
    focus(cx, &handle);
    press(cx, "home down space down space");
    assert!(selected(cx).is_empty());
    let plugin = get(cx, "skill-card-plugin".into());
    let secondary = cx.update(|_, cx| Modifiers::secondary_key(cx));
    click_with(cx, plugin, secondary);
    assert!(selected(cx).is_empty());
    press(cx, "home space shift-end");
    assert_eq!(selected(cx), ["user", "last"]);
    press(cx, "escape secondary-a");
    assert_eq!(selected(cx), ["user", "last"]);
    list.update(cx, |list, cx| {
        let mut changed = rows();
        changed[0].read_only = true;
        list.set_cards(changed, cx);
    });
    assert_eq!(selected(cx), ["last"]);
    list.update(cx, |list, cx| list.select_all(cx));
    assert_eq!(selected(cx), ["last"]);
}

#[gpui::test]
fn grouped_cards_share_selection_across_tags_and_repack_after_collapse(cx: &mut TestAppContext) {
    use skillport_desktop::ui::skill_card::CardGroup;
    let (view, cx) = harness(cx, Presentation::Grid);
    let list = list(&view, cx);
    let mut other = cards(3);
    other.remove(1);
    list.update(cx, |list, cx| {
        list.set_groups(
            vec![
                CardGroup::new("one", "One", cards(2)),
                CardGroup::new("two", "Two", other),
            ],
            cx,
        )
    });
    let first = get(cx, "skill-card-k1".into());
    let second = get(cx, "skill-card-k2".into());
    assert!(second.top() > first.bottom());
    let handle = list_focus(&view, cx);
    focus(cx, &handle);
    press(cx, "right right down enter");
    assert_eq!(events(&view, cx).last().unwrap(), "k2:Detail");
    press(cx, "secondary-a");
    assert_eq!(selected(&view, cx), ["k0", "k1", "k2"]);
    let header = get(cx, "skill-group-one".into());
    click_with(cx, header, Modifiers::default());
    assert!(find(cx, "skill-card-k1".into()).is_none());
    assert!(get(cx, "skill-card-k2".into()).top() < second.top());
    assert_eq!(selected(&view, cx), ["k0", "k2"]);
    list.update(cx, |list, cx| list.set_presentation(Presentation::List, cx));
    let header = get(cx, "skill-group-one".into());
    click_with(cx, header, Modifiers::default());
    assert!(find(cx, "skill-card-k1".into()).is_some());
    click_with(cx, header, Modifiers::default());
    list.update(cx, |list, cx| list.select_all(cx));
    assert_eq!(
        selected(&view, cx),
        ["k0", "k1", "k2"],
        "Select results includes collapsed matches"
    );
    assert!(find(cx, "skill-card-k1".into()).is_some());
}

#[gpui::test]
fn a_group_without_cards_says_why_and_can_stay_folded(cx: &mut TestAppContext) {
    use gpui::InteractiveElement as _;
    use skillport_desktop::ui::skill_card::CardGroup;
    let groups = |away: bool| {
        let note = CardGroup::new("one", "One", vec![]).note(|_, _| {
            gpui::div()
                .debug_selector(|| "why-empty".into())
                .size_full()
                .into_any_element()
        });
        let other = CardGroup::new("two", "Two", cards(2));
        if away {
            vec![note]
        } else {
            vec![note, other]
        }
    };
    for remember in [true, false] {
        let (view, cx) = mount_cards(cx, Presentation::List, vec![], move |list| {
            if remember {
                list.remember_folds()
            } else {
                list
            }
        });
        let list = list(&view, cx);
        let show = |cx: &mut VisualTestContext, away| {
            list.update(cx, |list, cx| list.set_groups(groups(away), cx));
            redraw(cx);
        };
        show(cx, false);
        let (heading, note) = (
            get(cx, "skill-group-one".into()),
            get(cx, "why-empty".into()),
        );
        assert_eq!(note.top(), heading.bottom());
        assert!(get(cx, "skill-group-two".into()).top() >= note.bottom());
        // The keyboard only knows cards.
        let handle = list_focus(&view, cx);
        focus(cx, &handle);
        press(cx, "home enter");
        assert_eq!(events(&view, cx).last().unwrap(), "k0:Detail");

        click_with(cx, heading, Modifiers::default());
        assert!(find(cx, "why-empty".into()).is_none());
        let second = get(cx, "skill-group-two".into());
        click_with(cx, second, Modifiers::default());
        assert!(find(cx, "skill-card-k0".into()).is_none());
        show(cx, true);
        show(cx, false);
        let folded = find(cx, "skill-card-k0".into()).is_none();
        assert_eq!(folded, remember, "after the group was away");
    }
}

#[gpui::test]
fn hover_reveals_the_actions_without_moving_the_row(cx: &mut TestAppContext) {
    let (_view, cx) = harness(cx, Presentation::List);
    assert!(!revealed(cx, "k1"), "only the primary action at rest");
    let primary = get(cx, "skill-card-action-k1-0".into());
    let area = get(cx, "skill-card-actions-k1".into());
    let name = get(cx, "skill-card-k1".into());

    let row = get(cx, "skill-card-k1".into());
    cx.simulate_mouse_move(
        point(row.center().x, row.center().y),
        None,
        Modifiers::default(),
    );
    assert!(revealed(cx, "k1"), "hover reveals the secondary actions");
    assert_eq!(
        get(cx, "skill-card-action-k1-0".into()),
        primary,
        "revealing secondary actions must not move the primary under the pointer"
    );
    assert!(!revealed(cx, "k2"), "only on the hovered row");
    assert_eq!(
        get(cx, "skill-card-actions-k1".into()),
        area,
        "width reserved"
    );
    assert_eq!(get(cx, "skill-card-k1".into()), name);

    let other = get(cx, "skill-card-k4".into());
    cx.simulate_mouse_move(other.center(), None, Modifiers::default());
    assert!(!revealed(cx, "k1"), "leaving hides them again");
    assert!(revealed(cx, "k4"));
}

/// A refresh under a mouse that does not move must not hide the actions it is
/// about to click: GPUI only reports hover when it changes.
#[gpui::test]
fn new_cards_keep_the_actions_under_a_resting_mouse(cx: &mut TestAppContext) {
    let (view, cx) = harness(cx, Presentation::List);
    let row = get(cx, "skill-card-k1".into());
    cx.simulate_mouse_move(row.center(), None, Modifiers::default());
    assert!(revealed(cx, "k1"));
    let list = list(&view, cx);
    list.update(cx, |list, cx| list.set_cards(cards(8), cx));
    assert!(revealed(cx, "k1"), "the mouse is still there");
    cx.simulate_mouse_move(
        row.center() + point(gpui::px(3.), gpui::px(0.)),
        None,
        Modifiers::default(),
    );
    assert!(revealed(cx, "k1"));
    // Also when the row was away between two frames only.
    list.update(cx, |list, cx| {
        list.set_cards(vec![], cx);
        list.set_cards(cards(8), cx);
    });
    assert!(revealed(cx, "k1"), "no frame was drawn without it");
    // It leaves as usual, and comes back with a row that was not drawn.
    let next = get(cx, "skill-card-k2".into()).center();
    cx.simulate_mouse_move(next, None, Modifiers::default());
    assert!(!revealed(cx, "k1") && revealed(cx, "k2"));
    list.update(cx, |list, cx| list.set_cards(cards(2), cx));
    redraw(cx);
    list.update(cx, |list, cx| list.set_cards(cards(8), cx));
    redraw(cx);
    assert!(revealed(cx, "k2"), "GPUI reports a row that is drawn anew");
}

#[gpui::test]
fn keyboard_focus_reveals_the_active_card_and_tabs_into_its_actions(cx: &mut TestAppContext) {
    let (view, cx) = harness(cx, Presentation::List);
    let handle = list_focus(&view, cx);
    focus(cx, &handle);
    press(cx, "down down");
    let list = list(&view, cx);
    assert_eq!(cx.update(|_, cx| list.read(cx).active()), Some(1));
    assert!(revealed(cx, "k1"), "the focused card shows its actions");
    assert!(!revealed(cx, "k0"));

    press(cx, "tab");
    assert!(!is_focused(cx, &handle), "Tab moves into the active card");
    assert!(cx.update(|window, cx| handle.contains_focused(window, cx)));
    assert!(revealed(cx, "k1"), "focus within keeps them revealed");
    press(cx, "enter");
    assert_eq!(
        events(&view, cx),
        ["k1:InstallTo"],
        "the focused primary action ran"
    );
}

#[gpui::test]
fn checkbox_and_shift_click_select_a_joined_range(cx: &mut TestAppContext) {
    let (view, cx) = harness(cx, Presentation::List);
    let box1 = get(cx, "skill-card-select-k1".into());
    click_with(cx, box1, Modifiers::default());
    assert_eq!(selected(&view, cx), ["k1"]);
    let single = get(cx, "skill-card-bar-k1".into());
    let row1 = get(cx, "skill-card-k1".into());
    assert!(
        single.top() > row1.top() && single.bottom() < row1.bottom(),
        "pill inset"
    );

    let box3 = get(cx, "skill-card-select-k3".into());
    click_with(cx, box3, Modifiers::shift());
    assert_eq!(selected(&view, cx), ["k1", "k2", "k3"]);
    let (first, middle, last) = (
        get(cx, "skill-card-bar-k1".into()),
        get(cx, "skill-card-bar-k2".into()),
        get(cx, "skill-card-bar-k3".into()),
    );
    let (row1, row2, row3) = (
        get(cx, "skill-card-k1".into()),
        get(cx, "skill-card-k2".into()),
        get(cx, "skill-card-k3".into()),
    );
    assert!(first.top() > row1.top(), "first keeps its top inset");
    assert_eq!(first.bottom(), row1.bottom(), "first joins downward");
    assert_eq!((middle.top(), middle.bottom()), (row2.top(), row2.bottom()));
    assert_eq!(last.top(), row3.top(), "last joins upward");
    assert!(last.bottom() < row3.bottom(), "last keeps its bottom inset");
    assert!(find(cx, "skill-card-bar-k0".into()).is_none());
    assert!(revealed(cx, "k2"), "selected rows show their actions");

    let row5 = get(cx, "skill-card-k5".into());
    let ctrl = cx.update(|_, cx| Modifiers::secondary_key(cx));
    click_with(cx, row5, ctrl);
    assert_eq!(selected(&view, cx), ["k1", "k2", "k3", "k5"]);
    assert!(events(&view, cx).iter().all(|e| e == "selection"));
}

#[gpui::test]
fn keyboard_moves_selects_and_opens(cx: &mut TestAppContext) {
    let (view, cx) = harness(cx, Presentation::List);
    let handle = list_focus(&view, cx);
    focus(cx, &handle);
    press(cx, "down space");
    assert_eq!(selected(&view, cx), ["k0"]);
    press(cx, "down down shift-down");
    assert_eq!(
        selected(&view, cx),
        ["k0", "k1", "k2", "k3"],
        "Shift extends from the anchor"
    );
    press(cx, "escape");
    assert!(selected(&view, cx).is_empty());
    press(cx, "end shift-up");
    assert_eq!(
        selected(&view, cx),
        ["k6", "k7"],
        "a new range starts at the active card"
    );
    press(cx, "secondary-a");
    assert_eq!(selected(&view, cx).len(), 8);
    press(cx, "home enter");
    assert_eq!(
        events(&view, cx).last().map(String::as_str),
        Some("k0:Detail")
    );
    assert!(is_focused(cx, &handle), "the list keeps focus");
}

#[gpui::test]
fn grid_navigation_follows_columns(cx: &mut TestAppContext) {
    let (view, cx) = harness(cx, Presentation::Grid);
    redraw(cx);
    let first = get(cx, "skill-card-k0".into());
    assert!(
        first.size.width >= gpui::px(320.),
        "cards keep the 320 px minimum, got {:?}",
        first.size.width
    );
    assert!(
        first.size.height >= gpui::px(216.) && first.size.height <= gpui::px(240.),
        "grid card height at 100% scale should be 216-240 px, got {:?}",
        first.size.height
    );
    let same_row = (0..8)
        .take_while(|i| get(cx, format!("skill-card-k{i}")).top() == first.top())
        .count();
    assert!(
        (2..=4).contains(&same_row),
        "the test window fits 2-4 columns, got {same_row}"
    );

    let handle = list_focus(&view, cx);
    focus(cx, &handle);
    press(cx, "right right down");
    let list = list(&view, cx);
    let expected = if same_row > 1 { 1 + same_row } else { 1 };
    assert_eq!(
        cx.update(|_, cx| list.read(cx).active()),
        Some(expected.min(7)),
        "{same_row} columns"
    );
    assert!(revealed_grid(cx, &format!("k{}", expected.min(7))));

    // A row that is not full keeps the columns of the others.
    let cards = |n: usize| (0..n).map(|i| CentralCard::new(CardCore::new(format!("s{i}"), "s")));
    list.update(cx, |list, cx| {
        list.set_cards(cards(same_row + 1).collect(), cx)
    });
    redraw(cx);
    let (above, last) = (
        get(cx, "skill-card-s0".into()),
        format!("skill-card-s{same_row}"),
    );
    let last = get(cx, last);
    assert!(last.top() > above.top());
    assert_eq!((last.left(), last.right()), (above.left(), above.right()));

    list.update(cx, |list, cx| list.set_presentation(Presentation::List, cx));
    assert_eq!(events(&view, cx), ["presentation:List"]);
}

fn revealed_grid(cx: &mut VisualTestContext, key: &str) -> bool {
    find(cx, format!("skill-card-action-{key}-1")).is_some()
}

#[gpui::test]
fn grid_card_four_band_layout_and_inline_interactions(cx: &mut TestAppContext) {
    let (view, cx) = harness(cx, Presentation::Grid);
    let list = list(&view, cx);
    let mut card = CentralCard::new(
        CardCore::new("k0", "comprehensive-code-review").description(
            "Reviews pull requests across multiple files and suggests concrete improvements.",
        ),
    );
    card.tags = vec!["review".into(), "git".into()];
    card.repository = Some("anthropics/skills".into());
    card.platform_toggles = vec![
        PlatformToggle::new(
            PlatformRef::new("claude-code", "Claude Code"),
            PlatformIconState::Installed,
        ),
        PlatformToggle::new(
            PlatformRef::new("codex", "Codex"),
            PlatformIconState::Uninstalled,
        ),
        PlatformToggle::new(
            PlatformRef::new("cursor", "Cursor"),
            PlatformIconState::Locked,
        ),
        PlatformToggle::new(PlatformRef::new("kiro", "Kiro"), PlatformIconState::Busy),
    ];
    list.update(cx, |list, cx| list.set_cards(vec![card], cx));
    redraw(cx);

    let name = get(cx, "skill-card-name-k0".into());
    let summary = get(cx, "skill-card-summary-k0".into());
    let add_tag = get(cx, "skill-card-add-tag-k0".into());
    let source = get(cx, "skill-card-source-k0".into());
    let claude = get(cx, "skill-card-platform-k0-claude-code".into());
    let codex = get(cx, "skill-card-platform-k0-codex".into());
    let cursor = get(cx, "skill-card-platform-k0-cursor".into());
    let kiro = get(cx, "skill-card-platform-k0-kiro".into());

    assert!(
        name.size.width >= gpui::px(120.),
        "title must not be squeezed by source chip: {name:?}"
    );
    assert!(
        summary.top() >= name.bottom(),
        "band 2 below band 1: name={name:?}, summary={summary:?}"
    );
    assert!(
        add_tag.top() >= summary.bottom(),
        "band 3 below band 2: summary={summary:?}, add_tag={add_tag:?}"
    );
    assert!(
        source.top() > add_tag.bottom(),
        "band 4 footer below band 3: add_tag={add_tag:?}, source={source:?}"
    );
    assert!(
        claude.top() > add_tag.bottom() && claude.left() >= source.right(),
        "platform toggles sit on right side of band 4 footer: source={source:?}, claude={claude:?}"
    );

    click_with(cx, add_tag, Modifiers::default());
    assert_eq!(events(&view, cx), ["k0:Tags"]);
    assert!(selected(&view, cx).is_empty());

    click_with(cx, claude, Modifiers::default());
    click_with(cx, codex, Modifiers::default());
    click_with(cx, cursor, Modifiers::default());
    click_with(cx, kiro, Modifiers::default());
    assert_eq!(
        events(&view, cx),
        ["k0:Tags", "k0:platform:claude-code", "k0:platform:codex",],
        "locked and busy platform buttons must not emit toggle events"
    );
    assert!(selected(&view, cx).is_empty());
}

#[gpui::test]
fn grid_card_add_tag_button_stays_inside_320px_card_with_long_tags_and_meta_chips(
    cx: &mut TestAppContext,
) {
    let (view, cx) = harness(cx, Presentation::Grid);
    // Shrink viewport so a single Grid card sits right at its 320 px minimum width.
    cx.simulate_resize(gpui::size(gpui::px(352.), gpui::px(420.)));
    let list = list(&view, cx);
    let mut card = CentralCard::new(
        CardCore::new("k-narrow", "extremely-long-skill-name-for-narrow-grid-card")
            .description("Verifies that the quick add-tag button is never clipped at 320 px."),
    );
    card.tags = vec![
        "very-long-tag-one".into(),
        "very-long-tag-two".into(),
        "very-long-tag-three".into(),
    ];
    card.usage_30d = Some(42);
    card.linked_projects = vec![skillport_desktop::ui::skill_card::LinkedProject {
        project_id: "proj-1".into(),
        path: "/workspace/super-long-project-folder".into(),
    }];
    list.update(cx, |list, cx| list.set_cards(vec![card], cx));
    redraw(cx);

    let card_bounds = get(cx, "skill-card-k-narrow".into());
    let add_tag = get(cx, "skill-card-add-tag-k-narrow".into());
    assert!(
        f32::from(add_tag.size.width) > 0.0,
        "add-tag button must have non-zero width: {add_tag:?}"
    );
    assert!(
        add_tag.right() <= card_bounds.right(),
        "add-tag button {:?} must stay strictly inside card right edge {:?}",
        add_tag.right(),
        card_bounds.right()
    );
}

#[gpui::test]
fn grid_card_status_chip_sits_in_tag_band_preserving_full_title_width(cx: &mut TestAppContext) {
    use skillport_desktop::ui::skill_card::{UpdateState, UpdateStatus};
    let (view, cx) = harness(cx, Presentation::Grid);
    cx.simulate_resize(gpui::size(gpui::px(352.), gpui::px(420.)));
    let list = list(&view, cx);
    let mut plain = CentralCard::new(
        CardCore::new("k-plain", "audit-invoice-00118")
            .description("Baseline card without update status."),
    );
    plain.tags = vec!["workflow".into()];
    let mut card = CentralCard::new(
        CardCore::new("k-upd", "audit-invoice-00118")
            .description("Ensures update status pill does not truncate 4-column card titles."),
    );
    card.update = Some(UpdateState::new(UpdateStatus::UpdateAvailable));
    card.tags = vec!["workflow".into()];
    list.update(cx, |list, cx| list.set_cards(vec![plain, card], cx));
    redraw(cx);

    let baseline_title = get(cx, "skill-card-name-k-plain".into());
    let title = get(cx, "skill-card-name-k-upd".into());
    let summary = get(cx, "skill-card-summary-k-upd".into());
    let status = get(cx, "skill-card-status-k-upd".into());
    let add_tag = get(cx, "skill-card-add-tag-k-upd".into());
    assert!(
        f32::from(title.size.width) >= 170.0
            && (f32::from(title.size.width) - f32::from(baseline_title.size.width)).abs() <= 0.5,
        "update status must not steal width from band 1 title: plain={baseline_title:?}, with_status={title:?}, status={status:?}"
    );
    assert!(
        status.top() >= summary.bottom() && (f32::from(status.top()) - f32::from(add_tag.top())).abs() <= 6.0,
        "status chip must render in band 3 alongside tags/add-tag, not band 1: summary={summary:?}, status={status:?}, add_tag={add_tag:?}"
    );
}

fn card_body_point(
    cx: &mut VisualTestContext,
    key: &str,
    presentation: Presentation,
) -> gpui::Point<Pixels> {
    let card = get(cx, format!("skill-card-{key}"));
    let name = get(cx, format!("skill-card-name-{key}"));
    match presentation {
        Presentation::Grid => get(cx, format!("skill-card-summary-{key}")).center(),
        Presentation::List => {
            let actions = get(cx, format!("skill-card-actions-{key}"));
            let x = (name.right() + actions.left()) / 2.;
            assert!(
                x > name.right() && x < actions.left(),
                "expected free list body between name={name:?} and actions={actions:?}"
            );
            point(x, card.center().y)
        }
    }
}

fn hovered_cursor(cx: &mut VisualTestContext, at: gpui::Point<Pixels>) -> Option<String> {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    redraw(cx);
    let id = cx.update(|window, _| window.window_handle().window_id().as_u64());
    cx.read(|cx| {
        cx.debug_state()["windows"]
            .as_array()?
            .iter()
            .find(|w| w["id"].as_u64() == Some(id))?["cursor_style"]
            .as_str()
            .map(ToOwned::to_owned)
    })
}

fn assert_whole_card_opens_detail<S: Scenario>(
    cx: &mut TestAppContext,
    label: &str,
    presentation: Presentation,
    cards: Vec<S>,
    key: &str,
) {
    let (view, cx) = mount_cards(cx, presentation, cards, |list| list);
    let body = card_body_point(cx, key, presentation);
    let cursor = hovered_cursor(cx, body);
    assert!(
        matches!(cursor.as_deref(), None | Some("Arrow")),
        "{label} ({presentation:?}): desktop in-app card root must keep default Arrow cursor (DA15), got {cursor:?}"
    );
    cx.simulate_click(body, Modifiers::default());
    redraw(cx);
    let list = cx.update(|_, cx| view.read(cx).list.clone());
    let handle = cx.update(|_, cx| list.focus_handle(cx));
    assert_eq!(
        cx.update(|_, cx| list.read(cx).active()),
        Some(0),
        "{label} ({presentation:?}): plain click activates the card"
    );
    assert!(
        is_focused(cx, &handle),
        "{label} ({presentation:?}): plain click focuses the list"
    );
    assert_eq!(
        events(&view, cx),
        [format!("{key}:Detail")],
        "{label} ({presentation:?}): plain click on card body must emit Detail once"
    );
}

#[gpui::test]
fn whole_card_click_opens_detail_with_pointer_cursor_across_all_six_scenarios(
    cx: &mut TestAppContext,
) {
    use skillport_desktop::ui::skill_card::{
        CollectionCard, MarketplaceCard, PlatformCard, SkillsCliCard, VaultCard,
    };

    for presentation in Presentation::ALL {
        assert_whole_card_opens_detail(
            cx,
            "Central",
            presentation,
            vec![CentralCard::new(
                CardCore::new("c0", "Central Skill").description("Central body copy"),
            )],
            "c0",
        );
        assert_whole_card_opens_detail(
            cx,
            "Platform",
            presentation,
            vec![PlatformCard::new(
                CardCore::new("p0", "Platform Skill").description("Platform body copy"),
                PlatformRef::new("claude-code", "Claude Code"),
            )],
            "p0",
        );
        assert_whole_card_opens_detail(
            cx,
            "Collection",
            presentation,
            vec![CollectionCard::new(
                CardCore::new("col0", "Collection Skill").description("Collection body copy"),
            )],
            "col0",
        );
        assert_whole_card_opens_detail(
            cx,
            "Marketplace",
            presentation,
            vec![MarketplaceCard::new(
                CardCore::new("m0", "Marketplace Skill").description("Marketplace body copy"),
            )],
            "m0",
        );
        assert_whole_card_opens_detail(
            cx,
            "SkillsCli",
            presentation,
            vec![SkillsCliCard::new(
                CardCore::new("cli0", "CLI Skill").description("CLI body copy"),
            )],
            "cli0",
        );
        assert_whole_card_opens_detail(
            cx,
            "Obsidian",
            presentation,
            vec![VaultCard {
                core: CardCore::new("v0", "Vault Skill").description("Vault body copy"),
                vault: "notes".into(),
                central: false,
            }],
            "v0",
        );
    }
}

#[gpui::test]
fn project_card_plain_click_takes_focus_and_opens_its_detail_once(cx: &mut TestAppContext) {
    use skillport_desktop::ui::skill_card::{ProjectCard, ProjectOrigin};

    for presentation in Presentation::ALL {
        let card = ProjectCard::new(
            CardCore::new("proj0", "Project Skill").description("Project body copy"),
            ProjectOrigin::Project,
        );
        let (view, cx) = mount_cards(cx, presentation, vec![card], |list| list);
        let body = card_body_point(cx, "proj0", presentation);
        let cursor = hovered_cursor(cx, body);
        assert!(
            matches!(cursor.as_deref(), None | Some("Arrow")),
            "ProjectCard ({presentation:?}) keeps default Arrow cursor (DA15), got {cursor:?}"
        );
        let secondary = cx.update(|_, cx| Modifiers::secondary_key(cx));
        for modifiers in [Modifiers::shift(), secondary] {
            cx.simulate_click(body, modifiers);
            redraw(cx);
            assert!(events(&view, cx).is_empty(), "{presentation:?}");
        }
        cx.simulate_click(body, Modifiers::default());
        redraw(cx);
        let list = cx.update(|_, cx| view.read(cx).list.clone());
        let handle = cx.update(|_, cx| list.focus_handle(cx));
        assert_eq!(cx.update(|_, cx| list.read(cx).active()), Some(0));
        assert!(is_focused(cx, &handle));
        assert_eq!(events(&view, cx), ["proj0:Detail"], "{presentation:?}");
    }
}

#[gpui::test]
fn plain_card_click_opens_detail_while_preserving_existing_multi_selection(
    cx: &mut TestAppContext,
) {
    for presentation in Presentation::ALL {
        let (view, cx) = harness(cx, presentation);
        let box0 = get(cx, "skill-card-select-k0".into());
        click_with(cx, box0, Modifiers::default());
        let box2 = get(cx, "skill-card-select-k2".into());
        click_with(cx, box2, Modifiers::default());
        assert_eq!(selected(&view, cx), ["k0", "k2"]);

        let body = card_body_point(cx, "k4", presentation);
        cx.simulate_click(body, Modifiers::default());
        redraw(cx);
        assert_eq!(
            selected(&view, cx),
            ["k0", "k2"],
            "({presentation:?}) plain click must keep existing selection intact"
        );
        assert_eq!(
            events(&view, cx),
            ["selection", "selection", "k4:Detail"],
            "({presentation:?}) plain click must emit Detail for clicked card"
        );
        let list = list(&view, cx);
        assert_eq!(cx.update(|_, cx| list.read(cx).active()), Some(4));
    }
}

#[gpui::test]
fn metadata_and_list_install_dots_are_card_body(cx: &mut TestAppContext) {
    use skillport_desktop::theme::tokens::skill_card as geo;
    use skillport_desktop::ui::skill_card::{UpdateState, UpdateStatus};

    for presentation in Presentation::ALL {
        let mut rows = cards(1);
        rows[0].repository = Some("owner/repo".into());
        rows[0].tags = vec!["docs".into()];
        rows[0].update = Some(UpdateState {
            status: UpdateStatus::UpdateAvailable,
            updating: false,
            error: None,
        });
        let (view, cx) = mount_cards(cx, presentation, rows, CardList::selectable);
        click_expect(&view, cx, "skill-card-select-k0", &["selection"]);
        for target in [
            "skill-card-summary-k0",
            "skill-card-source-k0",
            "skill-card-status-k0",
            "skill-card-tag-k0-0",
        ] {
            click_expect(&view, cx, target, &["k0:Detail"]);
        }
        if presentation == Presentation::List {
            let dots = get(cx, "skill-card-dots-k0".into());
            support::ui::click(cx, dots.left() + geo::DOT / 2., dots.center().y);
            assert_eq!(events(&view, cx), ["k0:Detail"]);
        }
        assert_eq!(selected(&view, cx), ["k0"]);
        let focus = list_focus(&view, cx);
        assert!(is_focused(cx, &focus));
    }
}

#[gpui::test]
fn platform_and_cli_body_open_once_without_disturbing_selection(cx: &mut TestAppContext) {
    use skillport_desktop::ui::skill_card::{PlatformCard, SkillsCliCard};

    fn check<S: SelectableScenario>(
        cx: &mut TestAppContext,
        presentation: Presentation,
        make: impl Fn(CardCore) -> S,
    ) {
        let rows = ["one", "two", "three"]
            .map(|key| make(CardCore::new(key, key).description("Skill body")));
        let (view, cx) = mount_cards(cx, presentation, rows.into(), CardList::selectable);
        click_expect(&view, cx, "skill-card-select-one", &["selection"]);
        click_expect(&view, cx, "skill-card-select-two", &["selection"]);
        click_expect(&view, cx, "skill-card-summary-three", &["three:Detail"]);
        assert_eq!(selected(&view, cx), ["one", "two"]);
        let list = list(&view, cx);
        let handle = cx.update(|_, cx| list.focus_handle(cx));
        assert_eq!(cx.update(|_, cx| list.read(cx).active()), Some(2));
        assert!(is_focused(cx, &handle));
    }

    for presentation in Presentation::ALL {
        check(cx, presentation, |core| {
            PlatformCard::new(core, PlatformRef::new("codex", "Codex"))
        });
        check(cx, presentation, SkillsCliCard::new);
    }
}

#[gpui::test]
fn title_plain_click_emits_detail_once_preserves_link_a11y_and_selection(cx: &mut TestAppContext) {
    use skillport_desktop::i18n::{keys, t_with};

    for presentation in Presentation::ALL {
        let (view, cx) = harness(cx, presentation);
        cx.simulate_accessibility_activation();
        redraw(cx);
        let expected_label = t_with(keys::central::viewDetailsLabel, &[("name", "skill-1")]);
        let tree_json = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .expect("accessibility tree is active");
        let tree: serde_json::Value = serde_json::from_str(&tree_json).unwrap();
        let has_link = tree["nodes"].as_object().unwrap().values().any(|node| {
            let aria = &node["aria"];
            aria["role"].as_str() == Some("Link")
                && aria["label"].as_str() == Some(expected_label.as_ref())
                && aria["on_action"]
                    .as_array()
                    .is_some_and(|actions| actions.iter().any(|a| a.as_str() == Some("Click")))
        });
        assert!(
            has_link,
            "({presentation:?}) card title must keep Role::Link and accessible name {expected_label:?}"
        );

        let box0 = get(cx, "skill-card-select-k0".into());
        click_with(cx, box0, Modifiers::default());
        assert_eq!(selected(&view, cx), ["k0"]);

        let title = get(cx, "skill-card-name-k1".into());
        let cursor = hovered_cursor(cx, title.center());
        assert!(
            matches!(cursor.as_deref(), None | Some("Arrow")),
            "({presentation:?}) in-app card title keeps default Arrow cursor (DA15), got {cursor:?}"
        );
        click_with(cx, title, Modifiers::default());
        let recorded = events(&view, cx);
        assert_eq!(
            recorded.iter().filter(|e| *e == "k1:Detail").count(),
            1,
            "({presentation:?}) plain click on title must emit Detail exactly once, got {recorded:?}"
        );
        assert_eq!(
            selected(&view, cx),
            ["k0"],
            "({presentation:?}) plain click on title must preserve existing selection"
        );
        let list = list(&view, cx);
        assert_eq!(
            cx.update(|_, cx| list.read(cx).active()),
            Some(1),
            "({presentation:?}) plain click on title must activate the card"
        );
    }
}

#[gpui::test]
fn modified_click_on_card_title_updates_selection_without_emitting_detail(cx: &mut TestAppContext) {
    for presentation in Presentation::ALL {
        let (view, cx) = harness(cx, presentation);
        let secondary = cx.update(|_, cx| Modifiers::secondary_key(cx));

        let title1 = get(cx, "skill-card-name-k1".into());
        click_with(cx, title1, secondary);
        assert_eq!(selected(&view, cx), ["k1"]);
        assert!(
            !events(&view, cx).iter().any(|e| e.ends_with(":Detail")),
            "({presentation:?}) Ctrl/Cmd+click on title must never emit Detail: {:?}",
            events(&view, cx)
        );

        let title3 = get(cx, "skill-card-name-k3".into());
        click_with(cx, title3, Modifiers::shift());
        assert_eq!(selected(&view, cx), ["k1", "k2", "k3"]);
        assert!(
            !events(&view, cx).iter().any(|e| e.ends_with(":Detail")),
            "({presentation:?}) Shift+click on title must never emit Detail: {:?}",
            events(&view, cx)
        );

        let title2 = get(cx, "skill-card-name-k2".into());
        click_with(cx, title2, secondary);
        assert_eq!(selected(&view, cx), ["k1", "k3"]);
        assert!(
            !events(&view, cx).iter().any(|e| e.ends_with(":Detail")),
            "({presentation:?}) Ctrl/Cmd+click toggle-off on title must never emit Detail: {:?}",
            events(&view, cx)
        );
    }
}

#[gpui::test]
fn modified_body_clicks_and_keyboard_share_selection_and_focus(cx: &mut TestAppContext) {
    for presentation in Presentation::ALL {
        let (view, cx) = harness(cx, presentation);
        let secondary = cx.update(|_, cx| Modifiers::secondary_key(cx));
        let first = get(cx, "skill-card-summary-k0".into());
        let third = get(cx, "skill-card-summary-k2".into());
        click_with(cx, first, secondary);
        assert_eq!(selected(&view, cx), ["k0"]);
        click_with(cx, third, Modifiers::shift());
        assert_eq!(selected(&view, cx), ["k0", "k1", "k2"]);
        assert_eq!(events(&view, cx), ["selection", "selection"]);

        // No manual focus: keyboard commands must reach the list after the click.
        press(cx, "escape");
        assert!(selected(&view, cx).is_empty());
        press(cx, "home space");
        assert_eq!(selected(&view, cx), ["k0"]);
        press(cx, "end shift-space");
        assert_eq!(
            selected(&view, cx),
            ["k0", "k1", "k2", "k3", "k4", "k5", "k6", "k7"]
        );
        press(cx, "escape");
        assert!(selected(&view, cx).is_empty());
        press(cx, "secondary-a");
        assert_eq!(selected(&view, cx).len(), 8);
        assert!(events(&view, cx).iter().all(|event| event == "selection"));
        press(cx, "enter");
        assert_eq!(events(&view, cx).last().unwrap(), "k7:Detail");
    }
}

#[gpui::test]
fn modified_click_on_non_selectable_platform_title_never_selects_or_opens_detail(
    cx: &mut TestAppContext,
) {
    use skillport_desktop::ui::skill_card::{PlatformCard, SourceKind};

    let make_rows = || {
        let make = |id| {
            PlatformCard::new(
                CardCore::new(id, format!("name-{id}")).description("Platform row"),
                PlatformRef::new("claude-code", "Claude Code"),
            )
        };
        let mut plugin = make("plugin");
        plugin.source_kind = SourceKind::Plugin;
        let mut locked = make("locked");
        locked.read_only = true;
        vec![make("user"), plugin, locked, make("last")]
    };

    for presentation in Presentation::ALL {
        let (view, cx) = mount_cards(cx, presentation, make_rows(), CardList::selectable);
        let secondary = cx.update(|_, cx| Modifiers::secondary_key(cx));
        let sel = |cx: &mut VisualTestContext| selected(&view, cx);
        let recorded = |cx: &mut VisualTestContext| events(&view, cx);

        for key in ["plugin", "locked"] {
            let body = get(cx, format!("skill-card-summary-{key}"));
            click_with(cx, body, secondary);
            click_with(cx, body, Modifiers::shift());
            assert!(sel(cx).is_empty());
            assert!(recorded(cx).iter().all(|event| event == "selection"));
        }
        let plugin_title = get(cx, "skill-card-name-plugin".into());
        click_with(cx, plugin_title, secondary);
        let locked_title = get(cx, "skill-card-name-locked".into());
        click_with(cx, locked_title, secondary);
        assert!(
            sel(cx).is_empty(),
            "({presentation:?}) non-selectable rows must stay unselected"
        );
        assert!(
            !recorded(cx).iter().any(|e| e.ends_with(":Detail")),
            "({presentation:?}) modified title click on non-selectable row must never emit Detail: {:?}",
            recorded(cx)
        );

        let user_title = get(cx, "skill-card-name-user".into());
        click_with(cx, user_title, secondary);
        assert_eq!(sel(cx), ["user"]);

        let plugin_title = get(cx, "skill-card-name-plugin".into());
        click_with(cx, plugin_title, Modifiers::shift());
        assert_eq!(sel(cx), ["user"]);

        let last_title = get(cx, "skill-card-name-last".into());
        click_with(cx, last_title, Modifiers::shift());
        assert_eq!(sel(cx), ["user", "last"]);
        assert!(
            !recorded(cx).iter().any(|e| e.ends_with(":Detail")),
            "({presentation:?}) modified title clicks must never emit Detail: {:?}",
            recorded(cx)
        );
    }
}

fn seven_platforms() -> Vec<PlatformRef> {
    [
        ("claude-code", "Claude Code"),
        ("codex", "Codex"),
        ("cursor", "Cursor"),
        ("kiro", "Kiro"),
        ("windsurf", "Windsurf"),
        ("cline", "Cline"),
        ("gemini", "Gemini CLI"),
    ]
    .into_iter()
    .map(|(id, name)| PlatformRef::new(id, name))
    .collect()
}

#[gpui::test]
fn card_controls_disabled_busy_slots_and_more_menu_never_bubble_to_detail(cx: &mut TestAppContext) {
    use skillport_desktop::theme::tokens::{size, spacing};
    use skillport_desktop::ui::skill_card::{SkillsCliCard, UpdateState, UpdateStatus};

    // 1. List view: checkbox, enabled primary/secondary actions, disabled Update slot,
    //    busy Update slot, and card-level set_busy primary slot all block Detail.
    let (view, cx) = harness(cx, Presentation::List);
    let list_entity = list(&view, cx);
    let mut disabled_card =
        CentralCard::new(CardCore::new("k0", "disabled-update").description("desc"));
    disabled_card.update = None;
    let mut busy_update_card =
        CentralCard::new(CardCore::new("k1", "busy-update").description("desc"));
    busy_update_card.update = Some(UpdateState {
        status: UpdateStatus::UpdateAvailable,
        updating: true,
        error: None,
    });
    let busy_card = CentralCard::new(CardCore::new("k2", "busy-card").description("desc"));
    list_entity.update(cx, |list, cx| {
        list.set_cards(vec![disabled_card, busy_update_card, busy_card], cx);
        list.set_busy("k2".into(), true, cx);
    });
    redraw(cx);

    click_expect(&view, cx, "skill-card-select-k0", &["selection"]);
    assert_eq!(selected(&view, cx), ["k0"]);
    click_expect(&view, cx, "skill-card-action-k0-0", &["k0:InstallTo"]);
    click_expect(&view, cx, "skill-card-action-k0-1", &[]);
    click_expect(
        &view,
        cx,
        "skill-card-action-k0-2",
        &["k0:UninstallFromPlatforms"],
    );
    click_expect(&view, cx, "skill-card-select-k1", &["selection"]);
    assert_eq!(selected(&view, cx), ["k0", "k1"]);
    click_expect(&view, cx, "skill-card-action-k1-1", &[]);
    click_expect(&view, cx, "skill-card-action-k2-0", &[]);
    click_expect(&view, cx, "skill-card-summary-k0", &["k0:Detail"]);
    click_expect(&view, cx, "skill-card-summary-k1", &["k1:Detail"]);
    click_expect(&view, cx, "skill-card-summary-k2", &["k2:Detail"]);
    assert_eq!(selected(&view, cx), ["k0", "k1"]);

    // 2. Grid view: checkbox, enabled primary action, busy primary slot, `+` add-tag,
    //    `...` More trigger (plus disabled & enabled menu items), and all 4 platform toggle states.
    let (view, cx) = harness(cx, Presentation::Grid);
    let list_entity = list(&view, cx);
    let mut card0 = CentralCard::new(CardCore::new("k0", "grid-card-0").description("desc"));
    card0.platform_toggles = vec![
        PlatformToggle::new(
            PlatformRef::new("claude-code", "Claude Code"),
            PlatformIconState::Installed,
        ),
        PlatformToggle::new(
            PlatformRef::new("codex", "Codex"),
            PlatformIconState::Uninstalled,
        ),
        PlatformToggle::new(
            PlatformRef::new("cursor", "Cursor"),
            PlatformIconState::Locked,
        ),
        PlatformToggle::new(PlatformRef::new("kiro", "Kiro"), PlatformIconState::Busy),
    ];
    let card1 = CentralCard::new(CardCore::new("k1", "grid-busy-1").description("desc"));
    list_entity.update(cx, |list, cx| {
        list.set_cards(vec![card0, card1], cx);
        list.set_busy("k1".into(), true, cx);
    });
    redraw(cx);

    click_expect(&view, cx, "skill-card-select-k0", &["selection"]);
    assert_eq!(selected(&view, cx), ["k0"]);
    click_expect(&view, cx, "skill-card-action-k0-0", &["k0:InstallTo"]);
    click_expect(&view, cx, "skill-card-add-tag-k0", &["k0:Tags"]);
    click_expect(&view, cx, "skill-card-action-k1-0", &[]);
    click_expect(
        &view,
        cx,
        "skill-card-platform-k0-claude-code",
        &["k0:platform:claude-code"],
    );
    click_expect(
        &view,
        cx,
        "skill-card-platform-k0-codex",
        &["k0:platform:codex"],
    );
    click_expect(&view, cx, "skill-card-platform-k0-cursor", &[]);
    click_expect(&view, cx, "skill-card-platform-k0-kiro", &[]);
    click_expect(&view, cx, "skill-card-summary-k0", &["k0:Detail"]);
    click_expect(&view, cx, "skill-card-summary-k1", &["k1:Detail"]);

    cx.simulate_accessibility_activation();
    let menu_open = |cx: &mut VisualTestContext| {
        let json = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .any(|node| node["aria"]["role"] == "Menu")
    };
    let more_trigger = get(cx, "skill-card-action-k0-1".into());
    assert!(!menu_open(cx));
    click_expect(&view, cx, "skill-card-action-k0-1", &[]);
    assert!(menu_open(cx));

    // Disabled Update keeps the menu open. Tags chooses exactly once and closes it.
    let first_row = more_trigger.bottom() + spacing::XS + spacing::XS + size::NAV_ROW / 2.;
    let menu_x = more_trigger.left() + spacing::MD;
    support::ui::click(cx, menu_x, first_row);
    assert!(menu_open(cx));
    assert!(events(&view, cx).is_empty());
    support::ui::click(cx, menu_x, first_row + size::NAV_ROW * 2.);
    assert!(!menu_open(cx));
    assert_eq!(events(&view, cx), ["k0:Tags"]);
    assert_eq!(selected(&view, cx), ["k0"]);

    // 3. SkillsCli disabled Uninstall action slot (uninstall_lock) blocks Detail in List view.
    let mut locked_cli =
        SkillsCliCard::new(CardCore::new("cli0", "locked-cli").description("desc"));
    locked_cli.uninstall_lock = Some("Managed externally".into());
    let (cli_view, cx) = mount_cards(cx, Presentation::List, vec![locked_cli], |list| list);
    let body = card_body_point(cx, "cli0", Presentation::List);
    cx.simulate_mouse_move(body, None, Modifiers::default());
    click_expect(&cli_view, cx, "skill-card-action-cli0-1", &[]);
    cx.simulate_click(body, Modifiers::default());
    redraw(cx);
    assert_eq!(events(&cli_view, cx), ["cli0:Detail"]);
}

#[gpui::test]
fn busy_slot_blocks_both_ends_of_a_gesture_but_empty_slots_are_body(cx: &mut TestAppContext) {
    for presentation in Presentation::ALL {
        let (view, cx) = harness(cx, presentation);
        list(&view, cx).update(cx, |list, cx| list.set_busy("k1".into(), true, cx));
        let busy = get(cx, "skill-card-action-k1-0".into()).center();
        let body = card_body_point(cx, "k1", presentation);
        for (down, up) in [(busy, body), (body, busy)] {
            cx.simulate_mouse_down(down, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(up, MouseButton::Left, Modifiers::default());
            redraw(cx);
            assert!(
                events(&view, cx).is_empty(),
                "{presentation:?}: {down:?} -> {up:?}"
            );
        }
        cx.simulate_click(body, Modifiers::default());
        redraw(cx);
        assert_eq!(events(&view, cx), ["k1:Detail"]);
        let hidden = get(cx, "skill-card-hidden-k2-1".into());
        click_with(cx, hidden, Modifiers::default());
        assert_eq!(events(&view, cx), ["k1:Detail", "k2:Detail"]);
    }
}

#[gpui::test]
fn all_three_platform_overflow_badge_paths_never_bubble_to_detail(cx: &mut TestAppContext) {
    use skillport_desktop::ui::skill_card::{Placement, PlacementState, SkillsCliCard};

    let seven = seven_platforms();
    let seven_toggles = || {
        seven
            .iter()
            .cloned()
            .map(|p| PlatformToggle::new(p, PlatformIconState::Installed))
            .collect::<Vec<_>>()
    };

    // Path (a) interactive +N when primary action enabled, and Path (b1) non-interactive +N
    // when primary action is disabled via set_busy.
    let (view, cx) = harness(cx, Presentation::Grid);
    let list_entity = list(&view, cx);
    let mut enabled_card = CentralCard::new(CardCore::new("p-enabled", "enabled").description("d"));
    enabled_card.platform_toggles = seven_toggles();
    let mut busy_card = CentralCard::new(CardCore::new("p-busy", "busy").description("d"));
    busy_card.platform_toggles = seven_toggles();
    // Path (c) static platform strip +N on CentralCard (empty platform_toggles, 7 installed).
    let mut static_central =
        CentralCard::new(CardCore::new("p-static", "static-strip").description("d"));
    static_central.installed = seven.clone();

    list_entity.update(cx, |list, cx| {
        list.set_cards(vec![enabled_card, busy_card, static_central], cx);
        list.set_busy("p-busy".into(), true, cx);
    });
    redraw(cx);

    click_expect(
        &view,
        cx,
        "skill-card-platforms-more-p-enabled",
        &["p-enabled:InstallTo"],
    );
    click_expect(&view, cx, "skill-card-platforms-more-p-busy", &[]);
    click_expect(&view, cx, "skill-card-summary-p-busy", &["p-busy:Detail"]);
    click_expect(&view, cx, "skill-card-platforms-more-p-static", &[]);
    click_static_icon(&view, cx, "p-static");

    // Path (b2) non-interactive +N when primary action is missing (`detail_only`).
    let mut missing =
        CentralCard::new(CardCore::new("p-missing", "missing-primary").description("d"));
    missing.platform_toggles = seven_toggles();
    let (detail_only_view, cx) =
        mount_cards(cx, Presentation::Grid, vec![missing], CardList::detail_only);
    click_expect(
        &detail_only_view,
        cx,
        "skill-card-platforms-more-p-missing",
        &[],
    );
    click_expect(
        &detail_only_view,
        cx,
        "skill-card-summary-p-missing",
        &["p-missing:Detail"],
    );

    // Path (c) static platform strip +N on SkillsCliCard (7 ManagedLink placements).
    let mut cli_card = SkillsCliCard::new(CardCore::new("cli-static", "cli-7").description("d"));
    cli_card.placements = seven
        .into_iter()
        .map(|platform| Placement {
            platform,
            state: PlacementState::ManagedLink,
        })
        .collect();
    let (cli_view, cx) = mount_cards(cx, Presentation::Grid, vec![cli_card], |list| list);
    click_expect(&cli_view, cx, "skill-card-platforms-more-cli-static", &[]);
    click_static_icon(&cli_view, cx, "cli-static");
}

/// Hit the last circle immediately to the left of +N, not the gap or card padding.
fn click_static_icon<S: Scenario>(
    view: &Entity<Harness<S>>,
    cx: &mut VisualTestContext,
    key: &str,
) {
    use skillport_desktop::theme::tokens::{size, spacing};

    let badge = get(cx, format!("skill-card-platforms-more-{key}"));
    let icon = point(
        badge.left() - spacing::XS - size::PLATFORM_CIRCLE_SM / 2.,
        badge.center().y,
    );
    cx.simulate_click(icon, Modifiers::default());
    redraw(cx);
    assert_eq!(events(view, cx), [format!("{key}:Detail")]);
}

#[gpui::test]
fn opt_in_bottom_scroll_clearance_lifts_last_row_in_list_and_grid_and_clears_when_zero(
    cx: &mut TestAppContext,
) {
    use gpui::{px, ScrollDelta, ScrollEvent};
    let viewport_h = px(400.);
    let clearance = px(96.);

    for presentation in [Presentation::List, Presentation::Grid] {
        let (view, cx) = harness(cx, presentation);
        cx.simulate_resize(gpui::size(px(720.), viewport_h));
        let list = list(&view, cx);
        let mut items = cards(24);
        items[23].platform_toggles = vec![PlatformToggle::new(
            PlatformRef::new("claude", "Claude Code"),
            PlatformIconState::Uninstalled,
        )];
        list.update(cx, |list, cx| list.set_cards(items, cx));
        redraw(cx);
        redraw(cx);

        assert_eq!(
            cx.update(|_, cx| list.read(cx).bottom_clearance()),
            Pixels::ZERO
        );

        let scroll_bottom = |cx: &mut VisualTestContext| {
            for _ in 0..8 {
                cx.simulate_event(ScrollEvent {
                    position: point(px(200.), px(200.)),
                    delta: ScrollDelta::Lines(point(0., -100.)),
                    ..Default::default()
                });
                redraw(cx);
            }
            redraw(cx);
        };

        // Baseline: without clearance, last card sits right near viewport bottom.
        scroll_bottom(cx);
        let baseline = get(cx, "skill-card-k23".into());
        assert!(
            baseline.bottom() > viewport_h - px(48.),
            "{presentation:?}: baseline last card should reach bottom: {baseline:?}"
        );

        // With opt-in clearance: scrolling to the bottom lifts the last card completely above `clearance`.
        list.update(cx, |list, cx| list.set_bottom_clearance(clearance, cx));
        redraw(cx);
        scroll_bottom(cx);
        assert_eq!(
            cx.update(|_, cx| list.read(cx).bottom_clearance()),
            clearance
        );
        let lifted = get(cx, "skill-card-k23".into());
        assert!(
            lifted.bottom() <= viewport_h - clearance + px(1.),
            "{presentation:?}: last card bottom {:?} must sit at or above {:?} (viewport {viewport_h:?}, clearance {clearance:?})",
            lifted.bottom(),
            viewport_h - clearance
        );

        // Footer/inline control on the last card stays clickable above the dock clearance zone.
        match presentation {
            Presentation::Grid => {
                let toggle = get(cx, "skill-card-platform-k23-claude".into());
                assert!(toggle.bottom() <= viewport_h - clearance + px(1.));
                click_with(cx, toggle, Modifiers::default());
                assert!(
                    events(&view, cx).contains(&"k23:platform:claude".to_string()),
                    "last grid card footer toggle must fire above clearance"
                );
            }
            Presentation::List => {
                let box_bounds = get(cx, "skill-card-select-k23".into());
                assert!(box_bounds.bottom() <= viewport_h - clearance + px(1.));
                click_with(cx, box_bounds, Modifiers::default());
                assert!(selected(&view, cx).contains(&SharedString::from("k23")));
            }
        }

        // Clearing opt-in clearance removes the trailing bottom spacer.
        list.update(cx, |list, cx| list.set_bottom_clearance(Pixels::ZERO, cx));
        redraw(cx);
        scroll_bottom(cx);
        assert_eq!(
            cx.update(|_, cx| list.read(cx).bottom_clearance()),
            Pixels::ZERO
        );
        let restored = get(cx, "skill-card-k23".into());
        assert!(
            restored.bottom() > viewport_h - px(48.),
            "{presentation:?}: removing clearance must drop bottom spacer: {restored:?}"
        );
    }
}

fn left_right(cx: &mut VisualTestContext, selector: String) -> Option<(f32, f32)> {
    find(cx, selector).map(|b| (f32::from(b.left()), f32::from(b.right())))
}

/// Central keeps its column widths, measured before columns became declared
/// per scenario (2.6): the values are recorded, not derived.
#[gpui::test]
fn central_list_columns_keep_their_recorded_widths(cx: &mut TestAppContext) {
    use skillport_desktop::ui::skill_card::{UpdateState, UpdateStatus};
    let (view, cx) = harness(cx, Presentation::List);
    let list = list(&view, cx);
    let long = "A description long enough to fill whatever room the columns leave it, at any width this test uses, so its right edge marks the first column on the row.";
    let mut full = CentralCard::new(CardCore::new("full", "full-skill").description(long));
    full.tags = vec!["pdf".into()];
    full.installed = vec![PlatformRef::new("claude", "Claude Code")];
    full.update = Some(UpdateState::new(UpdateStatus::UpdateAvailable));
    let mut bare = CentralCard::new(CardCore::new("bare", "bare-skill").description(long));
    bare.installed = vec![PlatformRef::new("claude", "Claude Code")];
    list.update(cx, |list, cx| list.set_cards(vec![full, bare], cx));
    // (window, card, summary right, tag left, dots left, status left)
    let recorded = [
        (600., "full", 264., None, None, Some(272.)),
        (600., "bare", 332., None, Some(340.), None),
        (800., "full", 392., None, Some(400.), Some(472.)),
        (800., "bare", 392., None, Some(400.), None),
        (1200., "full", 608., Some(616.), Some(800.), Some(872.)),
        (1200., "bare", 608., None, Some(800.), None),
    ];
    for (width, key, summary, tag, dots, status) in recorded {
        cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(600.)));
        redraw(cx);
        let mut edges =
            |part: &str, suffix: &str| left_right(cx, format!("skill-card-{part}-{key}{suffix}"));
        assert_eq!(
            (
                edges("summary", "").map(|e| e.1),
                edges("tag", "-0").map(|e| e.0),
                edges("dots", "").map(|e| e.0),
                edges("status", "").map(|e| e.0),
                edges("actions", ""),
            ),
            (
                Some(summary),
                tag,
                dots,
                status,
                Some((width - 188., width - 12.))
            ),
            "{key} at {width}"
        );
    }
}
