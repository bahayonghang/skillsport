//! Application start-up: GPUI, theme, material, the skeleton window.

use gpui::{px, size, AppContext as _, TaskExt as _, TitlebarOptions, WindowBounds, WindowOptions};
use gpui_component::Theme;

use crate::bridge;
use crate::data_dir;
use crate::i18n::{self, keys, t};
use crate::models::central::{core_source, CentralModel};
use crate::platform::{self, material::resolve_backdrop};
use crate::shell::skeleton::SkeletonView;
use crate::theme::{self, typography, Appearance};

/// Same identifier as 1.x (spec §6.1).
pub const APP_ID: &str = "com.bahayonghang.skillport";

pub fn run() {
    // W1-06 passes the stored `ui_language_v2` setting here.
    let language = i18n::resolve_language(None, i18n::system_language());
    let data_dir = data_dir::resolve();
    let backdrop = resolve_backdrop(platform::material_inputs());

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            i18n::switch_language(language, cx);
            gpui_kit::init(cx);
            theme::register_root_plugin(cx);
            bridge::install_quit_hook(cx);

            let system_appearance = cx.window_appearance();
            cx.set_global(Appearance {
                backdrop,
                mode: theme::mode_for(system_appearance),
            });
            Theme::change(system_appearance, None, cx);
            Theme::update(cx, |theme| {
                theme.shadow = false;
                theme.font_size = px(13.);
                theme.font_family = typography::ui_family();
                theme.radius = px(6.);
                theme.radius_lg = px(8.);
            });

            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let window_size = size(px(1200.), px(800.));
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, window_size, cx)),
                window_min_size: Some(size(px(760.), px(480.))),
                titlebar: Some(TitlebarOptions {
                    title: Some(t(keys::app::name)),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                window_background: backdrop.window_background(),
                app_id: Some(APP_ID.to_string()),
                ..Default::default()
            };
            let database = data_dir.database();
            gpui_kit::open_window(options, cx, move |window, cx| {
                let central = cx.new(|cx| CentralModel::new(core_source(database), cx));
                cx.new(|cx| SkeletonView::new(central, window, cx))
            })
            .detach_and_log_err(cx);
        });
}
