//! Application start-up: GPUI, theme, material, the skeleton window.

use gpui::{size, AppContext as _, TaskExt as _, TitlebarOptions, WindowBounds, WindowOptions};

use crate::bridge;
use crate::data_dir;
use crate::i18n::{self, t};
use crate::models::central::{core_source, CentralModel};
use crate::platform::{self, material::resolve_backdrop};
use crate::shell::skeleton::SkeletonView;
use crate::theme::{self, tokens::size as metrics};

/// Same identifier as 1.x (spec §6.1).
pub const APP_ID: &str = "com.bahayonghang.skillport";

pub fn run() {
    i18n::init(i18n::system_language());
    let data_dir = data_dir::resolve();
    let backdrop = resolve_backdrop(platform::material_inputs());

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::init(backdrop, theme::mode_for(cx.window_appearance()), cx);
            bridge::install_quit_hook(cx);

            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let window_size = size(metrics::WINDOW_W, metrics::WINDOW_H);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, window_size, cx)),
                window_min_size: Some(size(metrics::WINDOW_MIN_W, metrics::WINDOW_MIN_H)),
                titlebar: Some(TitlebarOptions {
                    title: Some(t("app.name")),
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
