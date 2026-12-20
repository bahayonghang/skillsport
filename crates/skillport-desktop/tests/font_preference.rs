//! A font preference applied at runtime reaches the type ramp and the
//! gpui-kit theme (spec D12). Its own test binary: the font set is
//! process-wide, so no other test may observe the scaled values.

mod support;

use std::sync::Mutex;

use gpui::{px, SharedString, TestAppContext};
use gpui_component::Theme;
use skillport_desktop::platform::material::Backdrop;
use skillport_desktop::theme::tokens::Mode;
use skillport_desktop::theme::typography::{self, FontPreference, FontScale, TextRole};
use skillport_desktop::theme::{self};
use skillport_desktop::ui::skill_card::{CardCore, CardList, CentralCard, Presentation};
use support::ui::{bounds, mount, redraw};

static FONT_LOCK: Mutex<()> = Mutex::new(());

#[gpui::test]
fn the_preference_rescales_the_ramp_and_the_kit_rem_and_reverts(cx: &mut TestAppContext) {
    let _guard = FONT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::init(Backdrop::Opaque, Mode::Light, cx);
        assert_eq!(Theme::global(cx).font_size, px(13.), "100 % rem");
        // Which code face the test text system reports varies by host.
        let code_family = TextRole::Code.font().family;

        theme::set_font_preference(
            FontPreference {
                family: Some(SharedString::from("Fira Sans")),
                fallback: Some(SharedString::from("LXGW WenKai")),
                scale: FontScale::from_percent(150).unwrap(),
            },
            cx,
        );
        let kit = Theme::global(cx);
        assert_eq!(kit.font_size, px(19.5), "rem follows the scale");
        assert_eq!(kit.mono_font_size, px(18.), "code follows the scale");
        assert_eq!(kit.font_family.as_ref(), "Fira Sans");
        assert_eq!(typography::rem(), px(19.5));
        assert_eq!(TextRole::Display.scaled_size(), px(36.));
        assert_eq!(TextRole::Body.font().family.as_ref(), "Fira Sans");
        assert_eq!(
            TextRole::Code.font().family,
            code_family,
            "code keeps its chain"
        );
        assert!(TextRole::Body
            .font()
            .fallbacks
            .unwrap()
            .fallback_list()
            .iter()
            .any(|name| name == "LXGW WenKai"));
        // A later `theme::init` / re-probe keeps the preference.
        typography::install_fonts(cx);
        assert_eq!(typography::fonts().scale.percent(), 150);

        theme::set_font_preference(FontPreference::default(), cx);
        assert_eq!(Theme::global(cx).font_size, px(13.));
        assert_eq!(TextRole::Body.scaled_size(), px(13.));
        assert_eq!(
            TextRole::Body.font().family.as_ref(),
            "Segoe UI Variable Text"
        );
    });
}

#[gpui::test]
fn skill_card_grid_repacks_virtual_rows_when_font_scale_changes(cx: &mut TestAppContext) {
    let _guard = FONT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let cards: Vec<CentralCard> = (0..8)
        .map(|i| {
            CentralCard::new(
                CardCore::new(format!("k{i}"), format!("skill-{i}"))
                    .description("A multi-line description to verify vertical packing at 150%."),
            )
        })
        .collect();
    let (_view, cx) = mount(cx, move |_, cx| {
        let mut list = CardList::new("scale-grid", Presentation::Grid, cx).selectable();
        list.set_cards(cards, cx);
        list
    });
    redraw(cx);
    let base_first = bounds(cx, "skill-card-k0");
    let cols = (0..8)
        .take_while(|i| {
            let selector: &'static str = Box::leak(format!("skill-card-k{i}").into_boxed_str());
            bounds(cx, selector).top() == base_first.top()
        })
        .count();
    let second_selector: &'static str = Box::leak(format!("skill-card-k{cols}").into_boxed_str());
    let base_second = bounds(cx, second_selector);
    let base_pitch = base_second.top() - base_first.top();

    cx.update(|_, cx| {
        theme::set_font_preference(
            FontPreference {
                scale: FontScale::from_percent(150).unwrap(),
                ..Default::default()
            },
            cx,
        );
    });
    redraw(cx);
    let large_first = bounds(cx, "skill-card-k0");
    let large_second = bounds(cx, second_selector);
    let large_pitch = large_second.top() - large_first.top();

    cx.update(|_, cx| {
        theme::set_font_preference(FontPreference::default(), cx);
    });
    redraw(cx);

    assert!(
        large_first.size.height > base_first.size.height,
        "150% card height {:?} should exceed 100% {:?}",
        large_first.size.height,
        base_first.size.height
    );
    assert!(
        large_pitch > base_pitch,
        "virtual row pitch at 150% {:?} should repack above 100% {:?}",
        large_pitch,
        base_pitch
    );
    assert!(
        large_second.top() >= large_first.bottom(),
        "scaled grid cards must not overlap vertically: row0={large_first:?}, row1={large_second:?}"
    );
}

#[gpui::test]
fn skill_card_badges_scale_in_grid_and_stay_within_list_column_at_150_percent(
    cx: &mut TestAppContext,
) {
    use skillport_desktop::ui::skill_card::{UpdateState, UpdateStatus};
    let _guard = FONT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let make_card = || {
        let mut card = CentralCard::new(
            CardCore::new("k-150", "audit-invoice-00118")
                .description("Verifies band 3 badges scale cleanly without regressing List."),
        );
        card.update = Some(UpdateState::new(UpdateStatus::UpdateAvailable));
        card.tags = vec!["design".into(), "testing".into()];
        card
    };
    let (list, cx) = mount(cx, move |_, cx| {
        let mut list = CardList::new("scale-badges", Presentation::Grid, cx).selectable();
        list.set_cards(vec![make_card()], cx);
        list
    });

    cx.update(|_, cx| {
        theme::set_font_preference(
            FontPreference {
                scale: FontScale::from_percent(150).unwrap(),
                ..Default::default()
            },
            cx,
        );
    });
    redraw(cx);
    let grid_status = cx.debug_bounds("skill-card-status-k-150");

    list.update(cx, |list, cx| list.set_presentation(Presentation::List, cx));
    redraw(cx);
    let list_status = cx.debug_bounds("skill-card-status-k-150");

    // Always restore default font preference before any assertion can panic.
    cx.update(|_, cx| theme::set_font_preference(FontPreference::default(), cx));
    redraw(cx);

    let grid_status = grid_status.expect("grid status chip should render");
    assert!(
        f32::from(grid_status.size.height) > 22.0,
        "grid status badge must grow above 20 px at 150% font scale: {grid_status:?}"
    );
    assert!(
        f32::from(grid_status.size.width) > 132.0,
        "grid status badge max width must expand above 132 px at 150% scale: {grid_status:?}"
    );

    let list_status = list_status.expect("list status chip should render");
    assert!(
        f32::from(list_status.size.width) <= 132.5,
        "list status chip must stay within its 132 px column at 150% scale: {list_status:?}"
    );
}
