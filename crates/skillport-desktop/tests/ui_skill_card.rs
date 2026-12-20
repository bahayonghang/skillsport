//! SkillCard / CardList interaction (W2-01): actions reveal on hover and on
//! keyboard focus without the row changing width, checkbox and Shift ranges
//! join the selection bar, and the keyboard moves, selects and opens cards.

mod support;

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    point, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable as _, IntoElement,
    Modifiers, ParentElement as _, Pixels, Render, SharedString, Styled as _, Subscription,
    TestAppContext, VisualTestContext, Window,
};
use skillport_desktop::ui::skill_card::{
    CardCore, CardList, CardListEvent, CentralCard, PlatformRef, PlatformToggle, Presentation,
};
use skillport_desktop::ui::PlatformIconState;
use support::ui::{focus, is_focused, mount, press, redraw};

struct Harness {
    list: Entity<CardList<CentralCard>>,
    events: Rc<RefCell<Vec<String>>>,
    _subscription: Subscription,
}

impl Render for Harness {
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
    let (view, cx) = mount(cx, move |_, cx: &mut Context<Harness>| {
        let list = cx.new(|cx| {
            let mut list = CardList::new("test-list", presentation, cx).selectable();
            list.set_cards(cards(8), cx);
            list
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        let sink = events.clone();
        let subscription = cx.subscribe(&list, move |_, _, event, _| {
            sink.borrow_mut().push(match event {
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

fn list(view: &Entity<Harness>, cx: &mut VisualTestContext) -> Entity<CardList<CentralCard>> {
    cx.update(|_, cx| view.read(cx).list.clone())
}

fn list_focus(view: &Entity<Harness>, cx: &mut VisualTestContext) -> FocusHandle {
    let list = list(view, cx);
    cx.update(|_, cx| list.focus_handle(cx))
}

fn events(view: &Entity<Harness>, cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|_, cx| view.read(cx).events.borrow().clone())
}

fn selected(view: &Entity<Harness>, cx: &mut VisualTestContext) -> Vec<SharedString> {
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
fn hover_reveals_the_actions_without_moving_the_row(cx: &mut TestAppContext) {
    let (_view, cx) = harness(cx, Presentation::List);
    assert!(!revealed(cx, "k1"), "only the primary action at rest");
    assert!(
        find(cx, "skill-card-action-k1-0".into()).is_some(),
        "primary always shown"
    );
    let area = get(cx, "skill-card-actions-k1".into());
    let name = get(cx, "skill-card-k1".into());

    let row = get(cx, "skill-card-k1".into());
    cx.simulate_mouse_move(
        point(row.center().x, row.center().y),
        None,
        Modifiers::default(),
    );
    assert!(revealed(cx, "k1"), "hover reveals the secondary actions");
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
