//! Page header (56 px) and command bar (44 px), `DESIGN.md` "App Shell".
//!
//! [`PageHeader`]: `section` title, optional `meta` subtitle, actions on the
//! right (at most one primary button).
//!
//! [`CommandBar`]: page tools under the header. An optional `leading` element
//! (search, filters) takes the free space; the [`CommandItem`]s sit on the
//! right and degrade with the bar's *measured* width, not the window's:
//! full label -> short label -> icon + tooltip -> overflow menu
//! ([`command_tier`]). The bar measures itself after layout and re-renders
//! once when its width changes.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TextRun, Window,
};

use gpui_base::{A11yDisabledExt as _, Selectable};

use super::button::{button_palette, Button, ButtonPalette, ButtonVariant, IconButton};
use super::external_link::apply_external_link_semantics;
use super::icon::{Icon, IconName, UiGlyph};
use super::menu::{Menu, MenuItem};
use super::state;
use super::tooltip::flat_tooltip;
use crate::i18n::{keys, t};
use crate::theme;
use crate::theme::tokens::{radius, size, spacing, Tokens};
use crate::theme::typography::{TextRole, TypographyExt as _};

type ResponsiveActions = Box<dyn FnOnce(Option<Pixels>, &mut Window, &mut App) -> Vec<AnyElement>>;

/// The 56 px page header.
#[derive(IntoElement)]
pub struct PageHeader {
    id: ElementId,
    title: SharedString,
    subtitle: Option<SharedString>,
    stacked: bool,
    path: Option<SharedString>,
    actions: Vec<AnyElement>,
    responsive_actions: Option<ResponsiveActions>,
    stack_below: Option<Pixels>,
}

impl PageHeader {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: None,
            stacked: false,
            path: None,
            actions: Vec::new(),
            responsive_actions: None,
            stack_below: None,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Reserve the title's full width for counters that must stay readable.
    pub fn stacked_subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.stacked = true;
        self.subtitle(subtitle)
    }

    /// A path after the subtitle. It only gets the room the actions leave, and
    /// is shown in full as a tooltip.
    pub fn path(mut self, path: impl Into<SharedString>) -> Self {
        self.path = Some(path.into());
        self
    }

    /// A right-side action. Use at most one primary button per header.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// Build right-side actions from the header's measured available width
    /// (inner header width minus the shaped heading width and gap). Passes
    /// `None` only on the first unmeasured frame before layout settles.
    pub fn responsive_actions(
        mut self,
        build: impl FnOnce(Option<Pixels>, &mut Window, &mut App) -> Vec<AnyElement> + 'static,
    ) -> Self {
        self.responsive_actions = Some(Box::new(build));
        self
    }

    /// Stack right-side actions onto a full-width row below the title whenever
    /// measured space beside the title falls below `min_width`.
    pub fn stack_actions_below(mut self, min_width: Pixels) -> Self {
        self.stack_below = Some(min_width);
        self
    }

    /// Shape a `Body`-role button label using the active scaled typography.
    pub fn measure_text_width(text: &SharedString, window: &Window, cx: &App) -> Pixels {
        shaped_width(text, TextRole::Body, window, cx)
    }

    /// Square 32 px icon-only button builder using a [`UiGlyph`]
    /// (matching `ButtonVariant`, flat tooltip, accessible name, and focus ring).
    pub fn glyph_icon_button(
        id: impl Into<ElementId>,
        glyph: impl Into<UiGlyph>,
        label: impl Into<SharedString>,
    ) -> GlyphIconButton {
        GlyphIconButton {
            id: id.into(),
            glyph: glyph.into(),
            label: label.into(),
            variant: ButtonVariant::Ghost,
            disabled: false,
            selected: false,
            on_click: None,
        }
    }
}

/// Square 32 px icon-only button for [`UiGlyph`] actions in responsive headers.
#[derive(IntoElement)]
pub struct GlyphIconButton {
    id: ElementId,
    glyph: UiGlyph,
    label: SharedString,
    variant: ButtonVariant,
    disabled: bool,
    selected: bool,
    on_click: Option<super::button::ClickHandler>,
}

impl GlyphIconButton {
    /// Shared colour palette for one [`ButtonVariant`], delegated directly to
    /// [`button_palette`] so header glyph buttons never diverge from `ui::Button`.
    pub fn palette(variant: ButtonVariant, tokens: &Tokens) -> ButtonPalette {
        button_palette(variant, tokens)
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

/// Selected while the menu it opens is shown.
impl Selectable for GlyphIconButton {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.selected
    }
}

impl RenderOnce for GlyphIconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let focus = state::keyed_focus(&self.id, None, window, cx);
        let palette = Self::palette(self.variant, &tokens);
        let fill = if self.disabled {
            palette.disabled_bg
        } else if self.selected {
            palette.active
        } else {
            palette.bg
        };
        let ink = if self.disabled {
            palette.disabled_fg
        } else {
            palette.fg
        };
        let edge = if self.disabled {
            palette.disabled_edge
        } else {
            palette.edge
        };
        let show_ring = !self.disabled && state::focus_visible(&focus, window);
        let tooltip_text = self.label.clone();
        let mut root = gpui::div().id(self.id);
        root = if self.variant == ButtonVariant::ExternalLink {
            apply_external_link_semantics(root, !self.disabled)
        } else {
            root.role(Role::Button)
        };
        root = root
            .aria_label(self.label)
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .h(size::CONTROL_H)
            .w(size::CONTROL_H)
            .rounded(radius::CONTROL)
            .bg(fill)
            .text_color(ink)
            .tooltip(move |window, cx| flat_tooltip(tooltip_text.clone(), window, cx))
            .child(Icon::new(self.glyph).size(size::ICON));
        if let Some(edge) = edge {
            root = root.border_1().border_color(edge);
        }
        if !self.disabled {
            let hover = palette.hover;
            let active = palette.active;
            root = root
                .track_focus(&focus.clone().tab_stop(true))
                .hover(move |style| style.bg(hover))
                .active(move |style| style.bg(active));
            if let Some(on_click) = self.on_click {
                root = root.on_click(move |event, window, cx| on_click(event, window, cx));
            }
        }
        if show_ring {
            root = root.shadow(state::ring(palette.ring));
        }
        root.a11y_disabled(self.disabled)
    }
}

/// The subtitle in full, then as much of the path as fits.
fn summary_with_path(
    subtitle: SharedString,
    path: SharedString,
    tokens: &theme::tokens::Tokens,
) -> AnyElement {
    let tip = path.clone();
    gpui::div()
        .id("page-header-path")
        .role(Role::Label)
        .aria_value(SharedString::from(format!("{subtitle} · {path}")))
        .debug_selector(|| "page-header-summary".into())
        .tooltip(move |window, cx| flat_tooltip(tip.clone(), window, cx))
        .flex()
        .flex_row()
        .gap(spacing::SM)
        .w_full()
        .min_w_0()
        .text_role(TextRole::Meta)
        .text_color(tokens.muted)
        .whitespace_nowrap()
        .child(gpui::div().flex_shrink_0().child(subtitle))
        .child(
            gpui::div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .child(path),
        )
        .into_any_element()
}

impl RenderOnce for PageHeader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let mut actions = self.actions;
        let mut probe_canvas = None;
        let mut stack_actions = false;
        if self.responsive_actions.is_some() || self.stack_below.is_some() {
            let measured: Entity<Measured> =
                window.use_keyed_state(self.id.clone(), cx, |_, _| Measured(None));
            let available = measured.read(cx).0.map(|width| {
                let inner = (width - spacing::PAGE * 2.0).max(Pixels::ZERO);
                let title_w = shaped_width(&self.title, TextRole::Section, window, cx);
                let sub_w = self.subtitle.as_ref().map_or(Pixels::ZERO, |s| {
                    shaped_width(s, TextRole::Meta, window, cx)
                });
                let heading_min = if self.stacked {
                    title_w.max(sub_w)
                } else if self.subtitle.is_some() {
                    title_w + spacing::SM + sub_w.min(size::COMMAND_ICON_W + spacing::LG)
                } else {
                    title_w
                };
                (inner - heading_min - spacing::LG).max(Pixels::ZERO)
            });
            stack_actions = self
                .stack_below
                .is_some_and(|min_w| available.is_some_and(|avail| avail < min_w));
            if let Some(build) = self.responsive_actions {
                actions.extend(build(available, window, cx));
            }
            let probe = measured.clone();
            probe_canvas = Some(
                gpui::canvas(
                    move |bounds, window, cx| {
                        let width = bounds.size.width;
                        let changed = probe.update(cx, |state, cx| {
                            if state.0 != Some(width) {
                                state.0 = Some(width);
                                cx.notify();
                                true
                            } else {
                                false
                            }
                        });
                        if changed {
                            window.refresh();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            );
        }
        let heading = if self.stacked {
            gpui::div().flex().flex_col().items_start()
        } else {
            gpui::div()
                .flex()
                .flex_row()
                .items_baseline()
                .gap(spacing::SM)
        };
        let header_selector = self.id.to_string();
        let mut root = gpui::div()
            .id(self.id)
            .debug_selector(move || header_selector.clone())
            .relative()
            .flex()
            .flex_shrink_0()
            .min_h(size::PAGE_HEADER)
            .px(spacing::PAGE);
        root = if stack_actions {
            root.flex_col()
                .items_stretch()
                .gap(spacing::SM)
                .py(spacing::SM)
        } else {
            root.flex_row()
                .items_center()
                .justify_between()
                .gap(spacing::LG)
                .py(spacing::XS)
        };
        let mut title_box = heading
            .id("page-title")
            .role(Role::Heading)
            .aria_label(self.title.clone())
            .min_w_0()
            .overflow_hidden();
        if !stack_actions {
            title_box = title_box.flex_1();
        }
        let mut actions_box = gpui::div()
            .flex()
            .flex_row()
            .items_center()
            .gap(spacing::SM);
        actions_box = if stack_actions {
            actions_box.w_full().min_w_0()
        } else {
            actions_box.flex_shrink_0()
        };
        root.children(probe_canvas)
            .child(
                title_box
                    .child(
                        gpui::div()
                            .debug_selector(|| "page-header-title".into())
                            .flex_shrink_0()
                            .text_role(TextRole::Section)
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(self.title),
                    )
                    .children(match (self.subtitle, self.path) {
                        (Some(subtitle), Some(path)) => {
                            Some(summary_with_path(subtitle, path, &tokens))
                        }
                        (Some(text), None) | (None, Some(text)) => Some(
                            gpui::div()
                                .id("page-header-summary")
                                .role(Role::Label)
                                .aria_value(text.clone())
                                .debug_selector(|| "page-header-summary".into())
                                .min_w_0()
                                .overflow_hidden()
                                .text_role(TextRole::Meta)
                                .text_color(tokens.muted)
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(text)
                                .into_any_element(),
                        ),
                        (None, None) => None,
                    }),
            )
            .child(actions_box.children(actions))
    }
}

/// One command-bar tool.
#[derive(Clone)]
pub struct CommandItem {
    pub id: SharedString,
    pub label: SharedString,
    /// Shown when the full label no longer fits; defaults to the label.
    pub short_label: SharedString,
    pub icon: IconName,
    pub disabled: bool,
    pub on_click: CommandHandler,
}

/// What a command item runs when chosen.
pub type CommandHandler = Rc<dyn Fn(&mut Window, &mut App)>;

impl CommandItem {
    pub fn new(
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        icon: IconName,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        let label = label.into();
        Self {
            id: id.into(),
            short_label: label.clone(),
            label,
            icon,
            disabled: false,
            on_click: Rc::new(on_click),
        }
    }

    pub fn short_label(mut self, short: impl Into<SharedString>) -> Self {
        self.short_label = short.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// How the command items are drawn at a given width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandTier {
    Full,
    Short,
    /// Icon buttons with the label in the tooltip.
    Icon,
    /// The first `visible` items as icons, the rest in a "More" menu.
    Overflow {
        visible: usize,
    },
}

/// The widths the items need in each tier, gaps included.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CommandWidths {
    pub full: Pixels,
    pub short: Pixels,
    /// One icon button plus its gap.
    pub icon_each: Pixels,
    pub count: usize,
}

/// The richest tier whose items fit in `available`.
pub fn command_tier(available: Pixels, widths: CommandWidths) -> CommandTier {
    if widths.full <= available {
        return CommandTier::Full;
    }
    if widths.short <= available {
        return CommandTier::Short;
    }
    let icons = widths.icon_each * widths.count as f32;
    if icons <= available {
        return CommandTier::Icon;
    }
    // Room for the "More" button first, then as many icons as fit.
    let room = (available - widths.icon_each).max(Pixels::ZERO);
    let visible = if widths.icon_each > Pixels::ZERO {
        ((room / widths.icon_each).floor() as usize).min(widths.count)
    } else {
        0
    };
    CommandTier::Overflow { visible }
}

/// The bar's last measured width, kept across frames.
struct Measured(Option<Pixels>);

/// The 44 px command bar.
#[derive(IntoElement)]
pub struct CommandBar {
    id: ElementId,
    leading: Option<AnyElement>,
    items: Vec<CommandItem>,
    /// Tests and the gallery: skip measuring and use this tier.
    forced: Option<CommandTier>,
}

impl CommandBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            leading: None,
            items: Vec::new(),
            forced: None,
        }
    }

    pub fn leading(mut self, element: impl IntoElement) -> Self {
        self.leading = Some(element.into_any_element());
        self
    }

    pub fn item(mut self, item: CommandItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn force_tier(mut self, tier: CommandTier) -> Self {
        self.forced = Some(tier);
        self
    }
}

fn shaped_width(text: &SharedString, role: TextRole, window: &Window, cx: &App) -> Pixels {
    let run = TextRun {
        len: text.len(),
        font: role.font(),
        color: theme::tokens(cx).ink.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(text.clone(), role.scaled_size(), &[run], None)
        .width
}

fn text_width(text: &SharedString, window: &Window, cx: &App) -> Pixels {
    shaped_width(text, TextRole::Body, window, cx)
}

/// What each tier needs, from the shaped label widths.
fn widths(items: &[CommandItem], window: &Window, cx: &App) -> CommandWidths {
    // Button: padding on both sides, icon, gap, label; a gap between buttons.
    let chrome = spacing::MD * 2.0 + size::ICON + spacing::SM;
    let sum = |label: fn(&CommandItem) -> &SharedString| -> Pixels {
        items
            .iter()
            .map(|item| chrome + text_width(label(item), window, cx) + spacing::SM)
            .fold(Pixels::ZERO, |total, width| total + width)
    };
    CommandWidths {
        full: sum(|item| &item.label),
        short: sum(|item| &item.short_label),
        icon_each: size::COMMAND_ICON_W + spacing::XS,
        count: items.len(),
    }
}

fn item_id(bar: &ElementId, item: &CommandItem) -> ElementId {
    ElementId::from(SharedString::from(format!("{bar}-{}", item.id)))
}

fn render_item(bar: &ElementId, item: CommandItem, tier: CommandTier) -> AnyElement {
    let id = item_id(bar, &item);
    let on_click = item.on_click.clone();
    let click = move |_: &ClickEvent, window: &mut Window, cx: &mut App| on_click(window, cx);
    match tier {
        CommandTier::Full | CommandTier::Short => {
            let text = if tier == CommandTier::Full {
                item.label.clone()
            } else {
                item.short_label.clone()
            };
            Button::new(id, text)
                .ghost()
                .icon(item.icon)
                .accessible_name(item.label)
                .disabled(item.disabled)
                .on_click(click)
                .into_any_element()
        }
        CommandTier::Icon | CommandTier::Overflow { .. } => {
            IconButton::new(id, item.icon, item.label)
                .disabled(item.disabled)
                .on_click(click)
                .into_any_element()
        }
    }
}

impl RenderOnce for CommandBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let measured: Entity<Measured> =
            window.use_keyed_state(self.id.clone(), cx, |_, _| Measured(None));
        let tier = self.forced.unwrap_or_else(|| {
            match measured.read(cx).0 {
                // First frame: draw full labels, measure, then settle.
                None => CommandTier::Full,
                Some(width) => {
                    let leading = if self.leading.is_some() {
                        size::COMMAND_LEADING_MIN
                    } else {
                        Pixels::ZERO
                    };
                    let available = (width - spacing::PAGE * 2.0 - leading).max(Pixels::ZERO);
                    command_tier(available, widths(&self.items, window, cx))
                }
            }
        });
        let bar_id = self.id.clone();
        let mut items = self.items;
        let overflow = match tier {
            CommandTier::Overflow { visible } => items.split_off(visible.min(items.len())),
            _ => Vec::new(),
        };
        let more = (!overflow.is_empty()).then(|| {
            let menu_items = overflow
                .into_iter()
                .map(|item| {
                    let on_click = item.on_click.clone();
                    MenuItem::new(item_id(&bar_id, &item), item.label, move |window, cx| {
                        on_click(window, cx)
                    })
                    .icon(item.icon)
                    .disabled(item.disabled)
                })
                .collect();
            let label = t(keys::shell::moreActions);
            let menu = Menu::new(
                ElementId::from(SharedString::from(format!("{bar_id}-more-menu"))),
                IconButton::new(
                    ElementId::from(SharedString::from(format!("{bar_id}-more"))),
                    IconName::Ellipsis,
                    label.clone(),
                ),
                menu_items,
            )
            .label(label);
            let selector = format!("{bar_id}-more");
            gpui::div().debug_selector(move || selector).child(menu)
        });
        let items_selector = format!("{bar_id}-items");

        let probe = measured.clone();
        gpui::div()
            .id(self.id)
            .role(Role::Toolbar)
            .relative()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(spacing::SM)
            .min_h(size::COMMAND_BAR)
            .py(spacing::XS)
            .px(spacing::PAGE)
            .child(
                gpui::canvas(
                    move |bounds, _, cx| {
                        let width = bounds.size.width;
                        probe.update(cx, |state, cx| {
                            if state.0 != Some(width) {
                                state.0 = Some(width);
                                cx.notify();
                            }
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(
                gpui::div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .children(self.leading),
            )
            .children((!items.is_empty() || more.is_some()).then(|| {
                gpui::div()
                    .debug_selector(move || items_selector)
                    .flex()
                    .flex_row()
                    .flex_shrink_0()
                    .items_center()
                    .gap(spacing::XS)
                    .children(items.into_iter().map(|item| {
                        let selector = format!("{bar_id}-{}", item.id);
                        gpui::div()
                            .debug_selector(move || selector)
                            .child(render_item(&bar_id, item, tier))
                    }))
                    .children(more)
            }))
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::{command_tier, CommandTier, CommandWidths};

    fn widths() -> CommandWidths {
        CommandWidths {
            full: px(400.),
            short: px(260.),
            icon_each: px(36.),
            count: 4,
        }
    }

    #[test]
    fn tiers_degrade_with_the_available_width() {
        assert_eq!(command_tier(px(400.), widths()), CommandTier::Full);
        assert_eq!(command_tier(px(399.), widths()), CommandTier::Short);
        assert_eq!(command_tier(px(260.), widths()), CommandTier::Short);
        assert_eq!(command_tier(px(200.), widths()), CommandTier::Icon);
        assert_eq!(command_tier(px(144.), widths()), CommandTier::Icon);
        // 143 px: the More button (36) leaves room for two icons.
        assert_eq!(
            command_tier(px(143.), widths()),
            CommandTier::Overflow { visible: 2 }
        );
        assert_eq!(
            command_tier(px(20.), widths()),
            CommandTier::Overflow { visible: 0 }
        );
    }
}
