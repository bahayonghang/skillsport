//! A font preference applied at runtime reaches the type ramp and the
//! gpui-kit theme (spec D12). Its own test binary: the font set is
//! process-wide, so no other test may observe the scaled values.

use gpui::{px, SharedString, TestAppContext};
use gpui_component::Theme;
use skillport_desktop::platform::material::Backdrop;
use skillport_desktop::theme::tokens::Mode;
use skillport_desktop::theme::typography::{self, FontPreference, FontScale, TextRole};
use skillport_desktop::theme::{self};

#[gpui::test]
fn the_preference_rescales_the_ramp_and_the_kit_rem_and_reverts(cx: &mut TestAppContext) {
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
