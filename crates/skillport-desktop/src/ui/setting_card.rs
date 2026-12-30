//! Setting cards (`DESIGN.md` "Layout", `desktop-shell-settings.md` §3).
//!
//! - [`SettingCard`]: 64 px minimum, `card-bg` + 1 px `border`, 8 px radius,
//!   18 px leading icon, title (`body` 600) over description (`meta`
//!   `muted`), trailing control. When the label stack would get less than
//!   120 px next to the control, the control moves onto its own row under the
//!   label (measured per card, so a narrow pane or a 150 % text scale wraps
//!   instead of truncating the title).
//! - [`SettingExpander`]: the same header, where the whole row is the
//!   disclosure button (`aria-expanded`, `Enter` / `Space`, chevron turned by
//!   a transform). Open, it shows a divider and its [`SettingRow`]s inside the
//!   same card (no nested card), indented 56 px, 48 px minimum each.
//!
//! A highlighted card or row (a search jump) gets the `selection` fill and
//! the 2 px `accent` ring. Debug selectors: `setting-{id}` on every card and
//! row, `setting-{id}-toggle` on an expander header.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
};

use gpui_component::IconNamed as _;

use super::icon::{Glyph, Icon, UiGlyph};
use super::state;
use crate::theme;
use crate::theme::tokens::{radius, settings as geo, size, spacing, Tokens};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::views::settings::control_wraps;

/// Toggle callback of an expander: the new open state.
pub type ExpandHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// The last measured inner width of a card or row.
struct Measured(Option<Pixels>);

fn selector(id: &str) -> String {
    format!("setting-{id}")
}

/// Measure the element's width into keyed state; returns the last value.
fn measured_width(
    id: &str,
    window: &mut Window,
    cx: &mut App,
) -> (Entity<Measured>, Option<Pixels>) {
    let key = SharedString::from(format!("{}-width", selector(id)));
    let state = window.use_keyed_state(key, cx, |_, _| Measured(None));
    let width = state.read(cx).0;
    (state, width)
}

fn width_probe(state: Entity<Measured>) -> impl IntoElement {
    gpui::canvas(
        move |bounds, _, cx| {
            let width = bounds.size.width;
            state.update(cx, |state, cx| {
                if state.0 != Some(width) {
                    state.0 = Some(width);
                    cx.notify();
                }
            });
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

fn label_stack(
    title: SharedString,
    description: Option<SharedString>,
    tokens: &Tokens,
) -> impl IntoElement {
    gpui::div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .child(
            gpui::div()
                .text_role(TextRole::Body)
                .semibold()
                .text_color(tokens.ink)
                .child(title),
        )
        .children(description.map(|text| {
            gpui::div()
                .text_role(TextRole::Meta)
                .text_color(tokens.muted)
                .child(text)
        }))
}

/// The content row of a card or child row: optional icon, labels, control,
/// with the control wrapped under the labels when it would squeeze them.
fn content(
    id: &str,
    icon: Option<UiGlyph>,
    title: SharedString,
    description: Option<SharedString>,
    control: Option<(AnyElement, Pixels)>,
    width: Option<Pixels>,
    tokens: &Tokens,
) -> AnyElement {
    let control_width = control.as_ref().map_or(Pixels::ZERO, |(_, w)| *w);
    let control = control.map(|(element, _)| element);
    let leading = if icon.is_some() {
        geo::CARD_ICON + geo::CARD_ICON_GAP
    } else {
        Pixels::ZERO
    };
    let text_scale =
        (f32::from(TextRole::Body.scaled_size()) / f32::from(TextRole::Body.size())).max(1.0);
    let effective_control_w = f32::from(control_width) * text_scale;
    let wraps = control.is_some()
        && width.is_some_and(|width| {
            control_wraps(f32::from(width), f32::from(leading), effective_control_w)
        });
    let icon = icon.map(|glyph| {
        let icon_selector = format!("{}-icon:{}", selector(id), glyph.path());
        gpui::div()
            .debug_selector(move || icon_selector)
            .flex_shrink_0()
            .text_color(tokens.ink)
            .child(Icon::new(glyph).size(geo::CARD_ICON))
    });
    let head = gpui::div()
        .flex()
        .flex_row()
        .items_center()
        .gap(geo::CARD_ICON_GAP)
        .w_full()
        .children(icon)
        .child(label_stack(title, description, tokens));
    let Some(control) = control else {
        return head.into_any_element();
    };
    let control_selector = format!("{}-control", selector(id));
    let control = gpui::div()
        .debug_selector(move || control_selector)
        .flex()
        .flex_row()
        .items_center()
        .gap(spacing::SM)
        .child(control);
    if wraps {
        gpui::div()
            .flex()
            .flex_col()
            .gap(spacing::SM)
            .w_full()
            .min_w_0()
            .child(head)
            .child(control.w_full().min_w_0().pl(leading).flex_wrap())
            .into_any_element()
    } else {
        head.child(control.flex_shrink_0()).into_any_element()
    }
}

/// A standalone setting card.
#[derive(IntoElement)]
pub struct SettingCard {
    id: SharedString,
    icon: Option<UiGlyph>,
    title: SharedString,
    description: Option<SharedString>,
    control: Option<AnyElement>,
    control_width: Pixels,
    highlighted: bool,
    fill_height: bool,
}

impl SettingCard {
    /// `id` is the catalog entry id.
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon: None,
            title: title.into(),
            description: None,
            control: None,
            control_width: geo::CONTROL_SELECT_W,
            highlighted: false,
            fill_height: false,
        }
    }

    pub fn icon(mut self, glyph: impl Into<UiGlyph>) -> Self {
        self.icon = Some(glyph.into());
        self
    }

    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// The trailing control and the width it needs (`settings::CONTROL_*`).
    pub fn control(mut self, control: impl IntoElement, width: Pixels) -> Self {
        self.control = Some(control.into_any_element());
        self.control_width = width;
        self
    }

    pub fn highlighted(mut self, highlighted: bool) -> Self {
        self.highlighted = highlighted;
        self
    }

    /// Stretch to match a peer card's height inside a multi-column row.
    pub fn fill_height(mut self) -> Self {
        self.fill_height = true;
        self
    }

    /// Wrap a [`SettingRow`] (which may carry a full-width `body`) in the
    /// standard standalone card frame.
    pub fn row_card(row: SettingRow) -> SettingRowCard {
        SettingRowCard(row)
    }
}

fn card_frame(
    id: &str,
    title: SharedString,
    highlighted: bool,
    tokens: &Tokens,
) -> gpui::Stateful<gpui::Div> {
    let selector = selector(id);
    let mut frame = gpui::div()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .role(Role::Group)
        .aria_label(title)
        .relative()
        .flex()
        .flex_col()
        .w_full()
        .rounded(radius::CARD)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.card_bg)
        .overflow_hidden();
    if highlighted {
        frame = frame
            .bg(tokens.selection)
            .shadow(state::ring(tokens.accent));
    }
    frame
}

impl RenderOnce for SettingCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let (probe, width) = measured_width(&self.id, window, cx);
        let inner = width.map(|width| width - geo::CARD_PAD_X * 2.);
        let mut frame = card_frame(&self.id, self.title.clone(), self.highlighted, &tokens);
        if let Some(description) = self.description.as_ref() {
            frame = frame.aria_description(description.clone());
        }
        let mut body = gpui::div()
            .relative()
            .flex()
            .items_center()
            .min_h(geo::CARD_MIN_H)
            .px(geo::CARD_PAD_X)
            .py(geo::CARD_PAD_Y)
            .child(width_probe(probe))
            .child(content(
                &self.id,
                self.icon,
                self.title,
                self.description,
                self.control.map(|c| (c, self.control_width)),
                inner,
                &tokens,
            ));
        if self.fill_height {
            frame = frame.flex_1();
            body = body.flex_1();
        }
        frame.child(body)
    }
}

/// One row inside an open [`SettingExpander`].
#[derive(IntoElement)]
pub struct SettingRow {
    id: SharedString,
    title: SharedString,
    description: Option<SharedString>,
    control: Option<AnyElement>,
    control_width: Pixels,
    body: Option<AnyElement>,
    highlighted: bool,
    top_border: bool,
    compact_indent: bool,
    fill_height: bool,
}

impl SettingRow {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: None,
            control: None,
            control_width: geo::CONTROL_SELECT_W,
            body: None,
            highlighted: false,
            top_border: true,
            compact_indent: false,
            fill_height: false,
        }
    }

    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        self.description = Some(text.into());
        self
    }

    pub fn control(mut self, control: impl IntoElement, width: Pixels) -> Self {
        self.control = Some(control.into_any_element());
        self.control_width = width;
        self
    }

    /// Full-width content under the labels (a list, a form).
    pub fn body(mut self, body: impl IntoElement) -> Self {
        self.body = Some(body.into_any_element());
        self
    }

    pub fn highlighted(mut self, highlighted: bool) -> Self {
        self.highlighted = highlighted;
        self
    }

    /// Omit the leading top divider (when an enclosing wide row already draws it).
    pub fn no_top_border(mut self) -> Self {
        self.top_border = false;
        self
    }

    /// Use standard card horizontal padding instead of expander child indent
    /// (for right-hand cells or side-by-side preview panes).
    pub fn compact_indent(mut self) -> Self {
        self.compact_indent = true;
        self
    }

    /// Stretch vertically to match a peer row inside a wide multi-column split.
    pub fn fill_height(mut self) -> Self {
        self.fill_height = true;
        self
    }
}

impl RenderOnce for SettingRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let (probe, width) = measured_width(&self.id, window, cx);
        let left_pad = if self.compact_indent {
            geo::CARD_PAD_X
        } else {
            geo::CHILD_INDENT
        };
        let inner = width.map(|width| width - left_pad - geo::CARD_PAD_X);
        let selector = selector(&self.id);
        let mut row = gpui::div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .role(Role::Group)
            .aria_label(self.title.clone())
            .relative()
            .flex()
            .flex_col()
            .justify_center()
            .gap(spacing::SM)
            .w_full()
            .min_w_0()
            .min_h(geo::CHILD_MIN_H)
            .pl(left_pad)
            .pr(geo::CARD_PAD_X)
            .py(spacing::SM)
            .child(width_probe(probe))
            .child(content(
                &self.id,
                None,
                self.title,
                self.description,
                self.control.map(|c| (c, self.control_width)),
                inner,
                &tokens,
            ))
            .children(self.body);
        if self.top_border {
            row = row.border_t_1().border_color(tokens.divider);
        }
        if self.fill_height {
            row = row.flex_1();
        }
        if self.highlighted {
            row = row.bg(tokens.selection).shadow(state::ring(tokens.accent));
        }
        row
    }
}

/// A [`SettingRow`] rendered inside the standard standalone setting card frame.
#[derive(IntoElement)]
pub struct SettingRowCard(SettingRow);

impl SettingRowCard {
    /// Stretch to match a peer card's height inside a multi-column row.
    pub fn fill_height(mut self) -> Self {
        self.0.fill_height = true;
        self
    }
}

impl RenderOnce for SettingRowCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let row = self.0;
        let tokens = theme::tokens(cx);
        let (probe, width) = measured_width(&row.id, window, cx);
        let inner = width.map(|width| width - geo::CARD_PAD_X * 2.);
        let mut frame = card_frame(&row.id, row.title.clone(), row.highlighted, &tokens).min_w_0();
        let mut body = gpui::div()
            .relative()
            .flex()
            .flex_col()
            .justify_center()
            .gap(spacing::SM)
            .w_full()
            .min_w_0()
            .min_h(geo::CARD_MIN_H)
            .px(geo::CARD_PAD_X)
            .py(spacing::SM)
            .child(width_probe(probe))
            .child(content(
                &row.id,
                None,
                row.title,
                row.description,
                row.control.map(|c| (c, row.control_width)),
                inner,
                &tokens,
            ))
            .children(row.body);
        if row.fill_height {
            frame = frame.flex_1();
            body = body.flex_1();
        }
        frame.child(body)
    }
}

/// A card whose whole header row opens and closes its child rows.
#[derive(IntoElement)]
pub struct SettingExpander {
    id: SharedString,
    icon: Option<UiGlyph>,
    title: SharedString,
    description: Option<SharedString>,
    summary: Option<SharedString>,
    toggle_label: SharedString,
    open: bool,
    highlighted: bool,
    rows: Vec<AnyElement>,
    on_toggle: Option<ExpandHandler>,
}

impl SettingExpander {
    /// `toggle_label` is the header's accessible name (title plus state).
    pub fn new(
        id: impl Into<SharedString>,
        title: impl Into<SharedString>,
        toggle_label: impl Into<SharedString>,
        open: bool,
    ) -> Self {
        Self {
            id: id.into(),
            icon: None,
            title: title.into(),
            description: None,
            summary: None,
            toggle_label: toggle_label.into(),
            open,
            highlighted: false,
            rows: Vec::new(),
            on_toggle: None,
        }
    }

    pub fn icon(mut self, glyph: impl Into<UiGlyph>) -> Self {
        self.icon = Some(glyph.into());
        self
    }

    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// Read-only current value shown before the chevron (not a control, so
    /// it never competes with the toggle).
    pub fn summary(mut self, text: impl Into<SharedString>) -> Self {
        self.summary = Some(text.into());
        self
    }

    pub fn highlighted(mut self, highlighted: bool) -> Self {
        self.highlighted = highlighted;
        self
    }

    pub fn row(mut self, row: impl IntoElement) -> Self {
        self.rows.push(row.into_any_element());
        self
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = AnyElement>) -> Self {
        self.rows.extend(rows);
        self
    }

    pub fn on_toggle(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for SettingExpander {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let toggle_id =
            gpui::ElementId::from(SharedString::from(format!("{}-toggle", selector(&self.id))));
        let focus = state::keyed_focus(&toggle_id, None, window, cx);
        let ring = state::focus_visible(&focus, window);
        let chevron = Icon::new(Glyph::ChevronDown)
            .size(size::ICON)
            .text_color(tokens.muted)
            .rotate(gpui::radians(if self.open {
                std::f32::consts::PI
            } else {
                0.0
            }));
        let card_selector = selector(&self.id);
        let toggle_selector = format!("{card_selector}-toggle");
        let open = self.open;
        let mut header = gpui::div()
            .id(toggle_id)
            .debug_selector(move || toggle_selector)
            .role(Role::Button)
            .aria_label(self.toggle_label)
            .aria_expanded(open)
            .track_focus(&focus.tab_stop(true))
            .flex()
            .flex_row()
            .items_center()
            .gap(geo::CARD_ICON_GAP)
            .min_h(geo::CARD_MIN_H)
            .px(geo::CARD_PAD_X)
            .py(geo::CARD_PAD_Y)
            .hover(move |style| style.bg(tokens.hover))
            .active(move |style| style.bg(tokens.pressed))
            .children(self.icon.map(|glyph| {
                let icon_selector = format!("{card_selector}-icon:{}", glyph.path());
                gpui::div()
                    .debug_selector(move || icon_selector)
                    .flex_shrink_0()
                    .text_color(tokens.ink)
                    .child(Icon::new(glyph).size(geo::CARD_ICON))
            }))
            .child(label_stack(self.title.clone(), self.description, &tokens))
            .children(self.summary.map(|summary| {
                gpui::div()
                    .flex_shrink_0()
                    .text_role(TextRole::Meta)
                    .text_color(tokens.muted)
                    .child(summary)
            }))
            .child(gpui::div().flex_shrink_0().child(chevron));
        if ring {
            header = header.shadow(state::ring(tokens.accent));
        }
        if let Some(handler) = self.on_toggle {
            header = header.on_click(move |_, window, cx| handler(!open, window, cx));
        }
        let mut card = card_frame(&self.id, self.title, self.highlighted, &tokens).child(header);
        if open {
            card = card.children(self.rows);
        }
        card
    }
}
