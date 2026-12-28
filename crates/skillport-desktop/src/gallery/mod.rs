//! `--gallery`: a debug-build window that shows every `ui` component in every
//! state, for review and screenshots (W1-02). It skips the single-instance
//! lock, protocol registration and the database: nothing here reads or writes
//! app data.
//!
//! Flags (all optional):
//!
//! | flag | values | default |
//! | --- | --- | --- |
//! | `--gallery-theme` | `light`, `dark` | the system mode |
//! | `--gallery-material` | `mica`, `opaque` | the resolved backdrop |
//! | `--gallery-page` | `0` buttons, `1` inputs, `2` feedback and lists, `3` overlays, `4` skill cards (list), `5` skill cards (grid) | `0` |
//! | `--gallery-open` | `menu`, `select`, `dialog`, `details`, `toast` | none |
//! | `--gallery-lang` | `en`, `zh` | the system language |
//!
//! The theme / material toggles in the header flip the token chain
//! ([`theme::set_appearance`]) and this window's backdrop and DWM dark mode
//! ([`platform::apply_window_command`]) without `AppearanceModel`, which would
//! read and write stored settings; they never touch system settings. The
//! `SKILLPORT_DEBUG_*` overrides apply to the default material.

mod controls;
mod feedback;
mod overlays;
mod skill_cards;

use gpui::{
    size, AnyElement, AppContext as _, Context, Div, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    TaskExt as _, TitlebarOptions, Window, WindowBounds, WindowOptions,
};

use crate::i18n::{self, keys, t, Language};
use crate::platform::material::{resolve_backdrop, Backdrop, BackdropPreference};
use crate::platform::{self, SystemOverrides, WindowCommand};
use crate::shell::title_bar::TitleBar;
use crate::theme::tokens::{radius, size as metrics, spacing, Mode};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::theme::{self, Appearance};
use crate::ui::skill_card::Presentation;
use crate::ui::{self, Dialog, DialogAction, FixedRows, InputState, Segmented, Toast};

pub const FLAG: &str = "--gallery";
const LAST_PAGE: usize = 5;

/// An overlay to open on start, for screenshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenOnStart {
    Menu,
    Select,
    Dialog,
    Details,
    Toast,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GalleryOptions {
    pub mode: Option<Mode>,
    pub backdrop: Option<Backdrop>,
    pub page: usize,
    pub open: Option<OpenOnStart>,
    pub language: Option<Language>,
}

impl GalleryOptions {
    /// `Some` when `--gallery` is among `args`; unknown values are ignored.
    pub fn from_args<S: AsRef<str>>(args: impl IntoIterator<Item = S>) -> Option<Self> {
        let mut enabled = false;
        let mut options = Self::default();
        for arg in args {
            let arg = arg.as_ref();
            if arg == FLAG {
                enabled = true;
                continue;
            }
            let Some((name, value)) = arg.split_once('=') else {
                continue;
            };
            match (name, value) {
                ("--gallery-theme", "light") => options.mode = Some(Mode::Light),
                ("--gallery-theme", "dark") => options.mode = Some(Mode::Dark),
                ("--gallery-material", "mica") => options.backdrop = Some(Backdrop::Mica),
                ("--gallery-material", "opaque") => options.backdrop = Some(Backdrop::Opaque),
                ("--gallery-page", page) => options.page = page.parse().unwrap_or(0).min(LAST_PAGE),
                ("--gallery-open", "menu") => options.open = Some(OpenOnStart::Menu),
                ("--gallery-open", "select") => options.open = Some(OpenOnStart::Select),
                ("--gallery-open", "dialog") => options.open = Some(OpenOnStart::Dialog),
                ("--gallery-open", "details") => options.open = Some(OpenOnStart::Details),
                ("--gallery-open", "toast") => options.open = Some(OpenOnStart::Toast),
                ("--gallery-lang", code) => options.language = Language::from_code(code),
                _ => {}
            }
        }
        enabled.then_some(options)
    }
}

/// Run the gallery instead of the app.
pub fn run(options: GalleryOptions) {
    let language = options
        .language
        .unwrap_or_else(|| i18n::resolve_language(None, i18n::system_language()));
    let backdrop = options.backdrop.unwrap_or_else(|| {
        let system = SystemOverrides::from_env().apply(platform::system_settings());
        resolve_backdrop(system.material_inputs(BackdropPreference::Mica))
    });
    crate::platform::application()
        .with_assets(crate::ui::AppAssets)
        .run(move |cx| {
            i18n::switch_language(language, cx);
            gpui_kit::init(cx);
            let mode = options
                .mode
                .unwrap_or_else(|| theme::mode_for(cx.window_appearance()));
            theme::init(backdrop, mode, cx);
            ui::init(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let window_size = size(metrics::WINDOW_W, metrics::WINDOW_H);
            let window_options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, window_size, cx)),
                window_min_size: Some(size(metrics::WINDOW_MIN_W, metrics::WINDOW_MIN_H)),
                titlebar: Some(TitlebarOptions {
                    title: Some(t(keys::gallery::title)),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                window_background: backdrop.window_background(),
                ..Default::default()
            };
            gpui_kit::open_window(window_options, cx, move |window, cx| {
                cx.new(|cx| Gallery::new(options, window, cx))
            })
            .detach_and_log_err(cx);
        });
}

/// Sample state the controls edit, so the live states can be tried by hand.
pub(crate) struct Samples {
    pub checked: bool,
    pub radio: usize,
    pub switch_on: bool,
    pub sort: usize,
    pub view: usize,
    pub tab: usize,
    pub name: Entity<InputState>,
    pub focused_name: Entity<InputState>,
    pub invalid_name: Entity<InputState>,
    pub disabled_name: Entity<InputState>,
    pub search: Entity<InputState>,
    pub rows: FixedRows,
}

pub struct Gallery {
    page: usize,
    open: Option<OpenOnStart>,
    opened: bool,
    pub(crate) samples: Samples,
    pub(crate) cards: skill_cards::CardSamples,
}

impl Gallery {
    fn new(options: GalleryOptions, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = t(keys::gallery::inputPlaceholder);
        let input = |window: &mut Window, cx: &mut Context<Self>| {
            ui::input_state(placeholder.clone(), window, cx)
        };
        let samples = Samples {
            checked: true,
            radio: 0,
            switch_on: true,
            sort: 0,
            view: 0,
            tab: 0,
            name: input(window, cx),
            focused_name: input(window, cx),
            invalid_name: input(window, cx),
            disabled_name: input(window, cx),
            search: ui::input_state(t(keys::gallery::searchPlaceholder), window, cx),
            rows: FixedRows::new(metrics::LIST_ROW),
        };
        // GPUI writes the *system* mode to DWM; match the gallery's own.
        sync_window(window, None, cx);
        Self {
            page: options.page,
            open: options.open,
            opened: false,
            samples,
            cards: skill_cards::CardSamples::new(cx),
        }
    }

    fn set_mode(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let current = *cx.global::<Appearance>();
        theme::set_appearance(Appearance { mode, ..current }, cx);
        sync_window(window, None, cx);
        cx.notify();
    }

    fn set_backdrop(&mut self, backdrop: Backdrop, window: &mut Window, cx: &mut Context<Self>) {
        let current = *cx.global::<Appearance>();
        theme::set_appearance(
            Appearance {
                backdrop,
                ..current
            },
            cx,
        );
        sync_window(window, Some(backdrop), cx);
        cx.notify();
    }

    /// Open the requested overlay once, after the first frame.
    fn open_on_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.opened {
            return;
        }
        self.opened = true;
        let Some(open) = self.open else {
            return;
        };
        cx.defer_in(window, move |_, window, cx| match open {
            OpenOnStart::Dialog => sample_dialog().open(window, cx),
            OpenOnStart::Details => sample_details().open(window, cx),
            OpenOnStart::Toast => {
                Toast::success(t(keys::gallery::toastSuccess))
                    .persistent()
                    .push(window, cx);
                Toast::error(t(keys::gallery::toastError))
                    .persistent()
                    .push(window, cx);
            }
            OpenOnStart::Menu | OpenOnStart::Select => {}
        });
    }

    pub(crate) fn opens(&self, open: OpenOnStart) -> bool {
        self.open == Some(open)
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let appearance = *cx.global::<Appearance>();
        let view = cx.entity();
        let (mode_view, backdrop_view) = (view.clone(), view.clone());
        let toggles = gpui::div()
            .flex()
            .flex_row()
            .items_center()
            .gap(spacing::LG)
            .child(labelled(
                t(keys::gallery::theme),
                Segmented::new("gallery-theme", t(keys::gallery::theme))
                    .items([t(keys::gallery::light), t(keys::gallery::dark)])
                    .selected(usize::from(appearance.mode == Mode::Dark))
                    .on_change(move |index, window, cx| {
                        let mode = if index == 1 { Mode::Dark } else { Mode::Light };
                        mode_view.update(cx, |gallery, cx| gallery.set_mode(mode, window, cx));
                    }),
            ))
            .child(labelled(
                t(keys::gallery::material),
                Segmented::new("gallery-material", t(keys::gallery::material))
                    .items([t(keys::gallery::mica), t(keys::gallery::opaque)])
                    .selected(usize::from(appearance.backdrop == Backdrop::Opaque))
                    .on_change(move |index, window, cx| {
                        let backdrop = if index == 1 {
                            Backdrop::Opaque
                        } else {
                            Backdrop::Mica
                        };
                        backdrop_view
                            .update(cx, |gallery, cx| gallery.set_backdrop(backdrop, window, cx));
                    }),
            ));
        gpui::div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(spacing::MD)
            .px(spacing::PAGE)
            .pt(spacing::LG)
            .child(
                gpui::div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(spacing::LG)
                    .child(
                        gpui::div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(
                                gpui::div()
                                    .text_role(TextRole::Section)
                                    .child(t(keys::gallery::title)),
                            )
                            .child(
                                gpui::div()
                                    .text_role(TextRole::Meta)
                                    .text_color(tokens.muted)
                                    .child(t(keys::gallery::debugNote)),
                            ),
                    )
                    .child(toggles),
            )
            .child(
                Segmented::tabs("gallery-pages", t(keys::gallery::pages))
                    .items([
                        t(keys::gallery::pageControls),
                        t(keys::gallery::pageInputs),
                        t(keys::gallery::pageFeedback),
                        t(keys::gallery::overlays),
                        cards_tab(t(keys::skillCard::list)),
                        cards_tab(t(keys::skillCard::grid)),
                    ])
                    .selected(self.page)
                    .on_change(move |index, _, cx| {
                        view.update(cx, |gallery, cx| {
                            gallery.page = index;
                            cx.notify();
                        })
                    }),
            )
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.open_on_start(window, cx);
        let tokens = theme::tokens(cx);
        let page = match self.page {
            1 => controls::render_inputs(self, window, cx),
            2 => feedback::render(self, window, cx),
            3 => overlays::render(self, window, cx),
            4 => skill_cards::render(self, Presentation::List, window, cx),
            5 => skill_cards::render(self, Presentation::Grid, window, cx),
            _ => controls::render_buttons(self, window, cx),
        };
        gpui::div()
            .id("gallery")
            .flex()
            .flex_col()
            .size_full()
            .child(TitleBar::bare())
            .child(crate::ui::workspace(
                gpui::div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .bg(tokens.content_bg)
                    .border_t_1()
                    .border_color(tokens.divider)
                    .child(self.render_header(cx))
                    .child(
                        gpui::div()
                            .id("gallery-page")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .p(spacing::PAGE)
                            .child(page),
                    ),
                self.page as u64,
                window,
                cx,
            ))
    }
}

/// "Skill cards · List" / "Skill cards · Grid".
fn cards_tab(presentation: SharedString) -> SharedString {
    format!("{} · {presentation}", t(keys::gallery::pageSkillCards)).into()
}

/// The sample destructive confirmation.
pub(crate) fn sample_dialog() -> Dialog {
    Dialog::new("gallery-dialog", t(keys::gallery::dialogTitle))
        .text(t(keys::gallery::dialogBody))
        .alert(true)
        .action(DialogAction::cancel())
        .action(DialogAction::new("delete", t(keys::common::delete), |_, _| {}).destructive())
}

pub(crate) fn sample_details() -> Dialog {
    Dialog::new("gallery-details", t(keys::gallery::detailsTitle))
        .closable()
        .dismiss_on_backdrop()
        .text(t(keys::gallery::detailsBody))
        .action(DialogAction::cancel())
        .action(DialogAction::new("save", t(keys::common::save), |_, _| {}).primary())
}

/// A bordered card with a title, for one component family.
pub(crate) fn card(id: &'static str, title: SharedString, cx: &gpui::App) -> gpui::Stateful<Div> {
    let tokens = theme::tokens(cx);
    gpui::div()
        .id(id)
        .flex()
        .flex_col()
        .gap(spacing::MD)
        .p(spacing::LG)
        .bg(tokens.card_bg)
        .border_1()
        .border_color(tokens.border)
        .rounded(radius::CARD)
        .child(gpui::div().text_role(TextRole::Title).child(title))
}

/// A labelled row: a fixed label column and the samples.
pub(crate) fn row(label: SharedString, items: impl IntoIterator<Item = AnyElement>) -> Div {
    gpui::div()
        .flex()
        .flex_row()
        .items_center()
        .gap(spacing::MD)
        .child(
            gpui::div()
                .w(metrics::GALLERY_CELL)
                .flex_shrink_0()
                .text_role(TextRole::Meta)
                .child(label),
        )
        .children(items)
}

/// Make this window show the current mode in DWM and, when given, the new
/// material.
fn sync_window(window: &Window, background: Option<Backdrop>, cx: &gpui::App) {
    let dark = cx.global::<Appearance>().mode == Mode::Dark;
    platform::apply_window_command(window, WindowCommand { dark, background });
}

fn labelled(label: SharedString, control: impl IntoElement) -> impl IntoElement {
    gpui::div()
        .flex()
        .flex_row()
        .items_center()
        .gap(spacing::SM)
        .child(gpui::div().text_role(TextRole::Meta).child(label))
        .child(control)
}

#[cfg(test)]
mod tests {
    use super::{GalleryOptions, OpenOnStart};
    use crate::i18n::Language;
    use crate::platform::material::Backdrop;
    use crate::theme::tokens::Mode;

    #[test]
    fn only_the_gallery_flag_enables_it() {
        assert_eq!(GalleryOptions::from_args(["--data-dir", "x"]), None);
        let options = GalleryOptions::from_args(["--gallery"]).expect("enabled");
        assert_eq!(options, GalleryOptions::default());
    }

    #[test]
    fn flags_pick_theme_material_page_overlay_and_language() {
        let options = GalleryOptions::from_args([
            "--gallery",
            "--gallery-theme=dark",
            "--gallery-material=opaque",
            "--gallery-page=3",
            "--gallery-open=dialog",
            "--gallery-lang=zh",
        ])
        .expect("enabled");
        assert_eq!(options.mode, Some(Mode::Dark));
        assert_eq!(options.backdrop, Some(Backdrop::Opaque));
        assert_eq!(options.page, 3);
        assert_eq!(options.open, Some(OpenOnStart::Dialog));
        assert_eq!(options.language, Some(Language::Zh));
    }

    #[test]
    fn unknown_values_are_ignored() {
        let options =
            GalleryOptions::from_args(["--gallery", "--gallery-theme=blue", "--gallery-page=9"])
                .expect("enabled");
        assert_eq!(options.mode, None);
        assert_eq!(options.page, 5, "clamped to the last page");
    }
}
