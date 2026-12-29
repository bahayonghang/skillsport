//! Custom platform editor and category / tool visibility.
use super::{shared::*, SettingsPage};
use crate::i18n::{
    keys::{common, platformDialog as dialog, platformTargets, settings as k, sidebar},
    t, t_with,
};
use crate::models::{
    platforms::{PlatformModel, PlatformPhase},
    settings_data::{PlatformSettingsModel, SettingsDataSource},
};
use crate::theme::{
    self,
    tokens::{radius, settings as geo, spacing},
    typography::{TextRole, TypographyExt as _},
};
use crate::ui::{
    input_state, search_input, ActionFeedback, Button, Dialog, DialogAction, InputEvent,
    InputState, Select, SettingExpander, SettingRow, Switch,
};
use crate::views::settings::{
    catalog::{
        expander::{CUSTOM_PLATFORMS, PLATFORM_VISIBILITY},
        section::PLATFORMS,
    },
    platforms::{group, suggested_path},
};
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window,
};
use skillport_core::services::agents::{
    AgentWithStatus, CustomAgentConfig, UpdateCustomAgentConfig,
};
use std::sync::Arc;

type Model = Entity<PlatformSettingsModel>;

pub(super) struct State {
    pub model: Model,
    filter: Option<Entity<InputState>>,
    collapsed: [bool; 2],
}

impl State {
    pub fn new(
        source: Arc<dyn SettingsDataSource>,
        platforms: Entity<PlatformModel>,
        cx: &mut App,
    ) -> Self {
        Self {
            model: PlatformSettingsModel::create(source, platforms, cx),
            filter: None,
            collapsed: [false; 2],
        }
    }
}

fn platforms_heading(page: &SettingsPage, cx: &App) -> AnyElement {
    let tokens = theme::tokens(cx);
    let title = t(k::pages::platforms::title);
    let mut heading = gpui::div()
        .id("setting-platforms")
        .debug_selector(|| "setting-platforms".into())
        .role(Role::Heading)
        .aria_label(title.clone())
        .pt(spacing::SM)
        .pb(spacing::XS)
        .flex()
        .flex_col()
        .child(
            gpui::div()
                .text_role(TextRole::Title)
                .text_color(tokens.ink)
                .child(title),
        )
        .child(
            gpui::div()
                .text_role(TextRole::Meta)
                .text_color(tokens.muted)
                .child(t(k::pages::platforms::description)),
        );
    if page.is_highlighted(PLATFORMS) {
        heading = heading
            .rounded(radius::CARD)
            .px(spacing::SM)
            .bg(tokens.selection)
            .border_1()
            .border_color(tokens.accent);
    }
    page.anchor(PLATFORMS, heading)
}

pub(super) fn render(
    page: &mut SettingsPage,
    window: &mut Window,
    cx: &mut Context<SettingsPage>,
) -> Vec<AnyElement> {
    let mut body = vec![platforms_heading(page, cx)];
    body.extend(render_panel(page, window, cx));
    body
}

/// Both hosts share the editor, category constraints and visibility switches.
/// Only Settings participates in the settings index and search highlights.
trait Host: 'static + Sized {
    fn state(&mut self) -> &mut State;
    fn platforms(&self) -> &State;
    fn section(&self, id: &'static str, cx: &Context<Self>) -> SettingExpander;
    fn wide(&self) -> bool {
        false
    }
    fn switch_columns(&self) -> usize {
        1
    }
    fn item(&self, _: &'static str, row: SettingRow) -> AnyElement {
        row.into_any_element()
    }
    fn anchor(&self, _: &'static str, section: SettingExpander) -> AnyElement {
        section.into_any_element()
    }
}

impl Host for SettingsPage {
    fn state(&mut self) -> &mut State {
        &mut self.platforms
    }
    fn platforms(&self) -> &State {
        &self.platforms
    }
    fn section(&self, id: &'static str, cx: &Context<Self>) -> SettingExpander {
        SettingsPage::section(self, id, cx)
    }
    fn wide(&self) -> bool {
        self.is_wide()
    }
    fn switch_columns(&self) -> usize {
        crate::views::settings::platform_switch_columns(self.detail_width())
    }
    fn item(&self, id: &'static str, row: SettingRow) -> AnyElement {
        SettingsPage::item(self, id, row)
    }
    fn anchor(&self, id: &'static str, section: SettingExpander) -> AnyElement {
        SettingsPage::anchor(self, id, section)
    }
}

const PANEL: &str = "central-platforms";

pub(crate) fn open_platform_drawer(
    source: Arc<dyn SettingsDataSource>,
    platforms: Entity<PlatformModel>,
    w: &mut Window,
    cx: &mut App,
) {
    use crate::i18n::keys::central;
    let drawer = cx.new(|cx: &mut Context<Drawer>| {
        let state = State::new(source, platforms, cx);
        cx.observe(&state.model, |_, _, cx| cx.notify()).detach();
        Drawer {
            state,
            expanded: [true; 2],
        }
    });
    Dialog::new(PANEL, t(central::platformManageTitle))
        .closable()
        .dismiss_on_backdrop()
        .width(crate::theme::tokens::palette::PALETTE_W)
        .text(t(central::platformManageDesc))
        .body(drawer)
        .open(w, cx);
}

pub(crate) fn close_platform_drawer(w: &mut Window, cx: &mut App) {
    for id in [EDIT, "settings-confirm", PANEL] {
        crate::ui::close_dialog(id, w, cx);
    }
}

struct Drawer {
    state: State,
    expanded: [bool; 2],
}

impl Host for Drawer {
    fn state(&mut self) -> &mut State {
        &mut self.state
    }
    fn platforms(&self) -> &State {
        &self.state
    }
    fn section(&self, id: &'static str, cx: &Context<Self>) -> SettingExpander {
        let meta = crate::views::settings::entry(id).expect("registered settings section");
        let index = usize::from(id == PLATFORM_VISIBILITY);
        let drawer = cx.weak_entity();
        SettingExpander::new(id, t(meta.title), t(meta.title), self.expanded[index])
            .icon(super::glyph(meta.category))
            .on_toggle(move |open, _, cx| {
                drawer
                    .update(cx, |panel, cx| {
                        panel.expanded[index] = open;
                        cx.notify();
                    })
                    .ok();
            })
    }
}

impl Render for Drawer {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        gpui::div()
            .id("platform-settings")
            .max_h(w.viewport_size().height - crate::theme::tokens::size::PAGE_HEADER * 4.)
            .overflow_y_scroll()
            .child(stack().children(render_panel(self, w, cx)))
    }
}

fn render_panel<V: Host>(
    page: &mut V,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Vec<AnyElement> {
    let filter = page
        .state()
        .filter
        .get_or_insert_with(|| {
            let input = input_state(t(k::platformSearchPlaceholder), window, cx);
            cx.subscribe(&input, |_, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
            .detach();
            input
        })
        .clone();
    let state = page.platforms();
    let model = state.model.read(cx);
    let platforms = model.platforms().read(cx);
    let mut body = Vec::new();
    if let Some(error) = model.last_error() {
        body.push(issue(error, cx));
    }
    match platforms.phase() {
        PlatformPhase::Failed(error) => {
            let platforms = model.platforms().clone();
            return vec![retry(
                RETRY_PLATFORMS,
                error,
                move |cx| platforms.update(cx, |p, cx| p.reload(cx)),
                cx,
            )];
        }
        PlatformPhase::Loading => {
            return vec![note(t(common::loading), false, cx).into_any_element()]
        }
        PlatformPhase::Ready => {}
    }
    let wide = page.wide();
    let switch_cols = page.switch_columns();
    let source = state.model.clone();
    let add = Button::new("custom-platform-add", t(common::add))
        .on_click(move |_, w, cx| open(source.clone(), None, w, cx));
    let mut custom = page.section(CUSTOM_PLATFORMS, cx).row(
        page.item(
            "platform-add",
            SettingRow::new("platform-add", t(k::addPlatform)).control(
                gpui::div()
                    .debug_selector(|| "custom-platform-add".into())
                    .child(add),
                geo::CONTROL_BUTTON_W,
            ),
        ),
    );
    let mut custom_rows = Vec::new();
    for agent in platforms
        .agents()
        .iter()
        .filter(|a| !a.is_builtin && a.id != "central")
    {
        let source = state.model.clone();
        let target = agent.clone();
        let edit = Button::new(
            SharedString::from(format!("edit-{}", agent.id)),
            t(common::edit),
        )
        .accessible_name(t_with(
            k::editPlatformLabel,
            &[("name", &agent.display_name)],
        ))
        .on_click(move |_, w, cx| open(source.clone(), Some(&target), w, cx));
        let source = state.model.clone();
        let label = t_with(k::removePlatformLabel, &[("name", &agent.display_name)]);
        let id = agent.id.clone();
        let selector_id = id.clone();
        let remove = gpui::div()
            .debug_selector(move || format!("custom-platform-remove-{selector_id}"))
            .child(
                Button::new(
                    SharedString::from(format!("remove-{id}")),
                    t(common::delete),
                )
                .danger_ghost()
                .disabled(model.is_busy(&id))
                .accessible_name(label.clone())
                .on_click(move |_, w, cx| {
                    let id = id.clone();
                    let source = source.clone();
                    confirm(
                        label.clone(),
                        common::delete,
                        move |cx| source.update(cx, |m, cx| m.remove(&id, cx)),
                        w,
                        cx,
                    )
                }),
            );
        custom_rows.push(
            SettingRow::new(format!("custom-{}", agent.id), agent.display_name.clone())
                .description(agent.global_skills_dir.clone())
                .control(actions().child(edit).child(remove), geo::CONTROL_SELECT_W),
        );
    }
    custom = custom.rows(layout_expander_rows(custom_rows, wide, cx));
    body.push(page.anchor(CUSTOM_PLATFORMS, custom));
    let query = filter.read(cx).value();
    let searching = !query.trim().is_empty();
    let mut section = page.section(PLATFORM_VISIBILITY, cx).row(
        page.item(
            "platform-filter",
            SettingRow::new("platform-filter", t(k::platformSearchLabel)).control(
                gpui::div()
                    .w(geo::CONTROL_SELECT_W)
                    .debug_selector(|| "settings-platform-search".into())
                    .child(
                        search_input("visibility-search", &filter).label(t(k::platformSearchLabel)),
                    ),
                geo::CONTROL_SELECT_W,
            ),
        ),
    );
    let visibility = platforms.visibility();
    let mut matched = false;
    for (index, (title, visible, other)) in [
        (
            sidebar::categoryCoding,
            visibility.coding,
            visibility.lobster,
        ),
        (
            sidebar::categoryLobster,
            visibility.lobster,
            visibility.coding,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let lobster = index == 1;
        let group = group(platforms.agents(), lobster, &query);
        if searching && group.universal.is_empty() && group.others.is_empty() {
            continue;
        }
        matched = true;
        let source = state.model.clone();
        let toggle = Switch::new(("show-category", index), visible)
            .accessible_name(t_with(
                k::toggleCategoryVisibilityLabel,
                &[("name", &t(title))],
            ))
            .disabled(visible && !other)
            .on_change(move |value, _, cx| {
                source.update(cx, |m, cx| m.set_category_visible(lobster, value, cx))
            });
        let settings = cx.entity();
        let collapsed = !searching && state.collapsed[index];
        let expand = Button::new(
            ("expand-category", index),
            t(if collapsed {
                common::expand
            } else {
                common::collapse
            }),
        )
        .ghost()
        .expanded(!collapsed)
        .disabled(searching)
        .on_click(move |_, _, cx| {
            settings.update(cx, |p, cx| {
                p.state().collapsed[index] = !collapsed;
                cx.notify();
            })
        });
        section = section.row(
            SettingRow::new(format!("category-{index}"), t(title))
                .description(t(if lobster {
                    k::platformGroupLobsterDesc
                } else {
                    k::platformGroupCodingDesc
                }))
                .control(actions().child(expand).child(toggle), geo::CONTROL_SELECT_W),
        );
        if collapsed {
            continue;
        }
        let switches = |list: Vec<&AgentWithStatus>| {
            let items: Vec<AnyElement> = list
                .into_iter()
                .map(|agent| {
                    let source = state.model.clone();
                    let id = agent.id.clone();
                    let label = t_with(
                        k::togglePlatformVisibilityLabel,
                        &[("name", &agent.display_name)],
                    );
                    let selector = format!("visibility-{id}");
                    gpui::div()
                        .debug_selector(move || selector)
                        .child(
                            Switch::new(SharedString::from(id.clone()), agent.is_enabled)
                                .label(agent.display_name.clone())
                                .accessible_name(label)
                                .disabled(model.is_busy(&id))
                                .on_change(move |enabled, _, cx| {
                                    source.update(cx, |m, cx| m.set_enabled(&id, enabled, cx))
                                }),
                        )
                        .into_any_element()
                })
                .collect();
            switch_grid(items, switch_cols)
        };
        if !group.universal.is_empty() {
            section = section.row(
                SettingRow::new("visibility-universal", t(platformTargets::universalLabel))
                    .body(switches(group.universal)),
            );
        }
        if !group.others.is_empty() {
            section = section.row(
                SettingRow::new(format!("visibility-{index}"), t(k::platformItemVisible))
                    .body(switches(group.others)),
            );
        }
    }
    if !matched {
        section = section.row(SettingRow::new(
            "visibility-none",
            t(k::platformSearchEmpty),
        ));
    }
    body.push(page.anchor(PLATFORM_VISIBILITY, section));
    body
}

const EDIT: &str = "edit-platform";
struct Editor {
    source: Model,
    id: Option<String>,
    name: Entity<InputState>,
    path: Entity<InputState>,
    lobster: bool,
    suggested: String,
    feedback: ActionFeedback,
}

fn open(source: Model, agent: Option<&AgentWithStatus>, window: &mut Window, cx: &mut App) {
    let editor = cx.new(|cx: &mut Context<Editor>| {
        let name = input_state(t(dialog::namePlaceholder), window, cx);
        let path = input_state(t(dialog::dirPlaceholder), window, cx);
        if let Some(agent) = agent {
            name.update(cx, |s, cx| {
                s.set_value(agent.display_name.clone(), window, cx)
            });
            path.update(cx, |s, cx| {
                s.set_value(agent.global_skills_dir.clone(), window, cx)
            });
        } else {
            cx.subscribe_in(&name, window, |editor, name, event, window, cx| {
                if matches!(event, InputEvent::Change)
                    && editor.path.read(cx).value().as_ref() == editor.suggested
                {
                    editor.suggested = suggested_path(&name.read(cx).value());
                    editor.path.update(cx, |s, cx| {
                        s.set_value(editor.suggested.clone(), window, cx)
                    });
                }
            })
            .detach();
        }
        Editor {
            source,
            id: agent.map(|a| a.id.clone()),
            name,
            path,
            lobster: agent.is_some_and(|a| a.category == "lobster"),
            suggested: String::new(),
            feedback: ActionFeedback::default(),
        }
    });
    Dialog::new(
        EDIT,
        t(if agent.is_some() {
            dialog::editTitle
        } else {
            dialog::addTitle
        }),
    )
    .body(editor.clone())
    .action(DialogAction::cancel())
    .action(
        DialogAction::new("save", t(common::save), move |w, cx| {
            editor.update(cx, |v, cx| v.save(w, cx))
        })
        .primary()
        .keep_open(),
    )
    .open(window, cx);
}

impl Editor {
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.feedback.begin() {
            return;
        }
        let display_name = self.name.read(cx).value().trim().to_string();
        let global_skills_dir = self.path.read(cx).value().trim().to_string();
        if display_name.is_empty() || global_skills_dir.is_empty() {
            self.feedback.fail(t(if display_name.is_empty() {
                dialog::nameRequired
            } else {
                dialog::dirRequired
            }));
            cx.notify();
            return;
        }
        let category = Some(if self.lobster { "lobster" } else { "coding" }.to_string());
        let done = completion(EDIT, window, cx, |s| &mut s.feedback);
        self.source.update(cx, |m, cx| match self.id.clone() {
            Some(id) => m.update(
                id,
                UpdateCustomAgentConfig {
                    display_name,
                    global_skills_dir,
                    category,
                },
                done,
                cx,
            ),
            None => m.add(
                CustomAgentConfig {
                    id: None,
                    display_name,
                    global_skills_dir,
                    category,
                },
                done,
                cx,
            ),
        });
        cx.notify();
    }
}
impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = cx.entity();
        stack()
            .debug_selector(|| "custom-platform-form".into())
            .child(field("platform-name", dialog::nameLabel, &self.name))
            .child(field("platform-path", dialog::dirLabel, &self.path))
            .child(t(dialog::categoryLabel))
            .child(
                Select::new("platform-category", t(dialog::categoryLabel))
                    .options([sidebar::categoryCoding, sidebar::categoryLobster].map(t))
                    .selected(Some(self.lobster as usize))
                    .on_change(move |i, _, cx| {
                        editor.update(cx, |v, cx| {
                            v.lobster = i == 1;
                            cx.notify();
                        })
                    }),
            )
            .children(self.feedback.error().map(|error| {
                note(error.clone(), true, cx)
                    .id("platform-error")
                    .role(gpui::Role::Alert)
                    .aria_label(error.clone())
            }))
            .children(
                self.feedback
                    .is_submitting()
                    .then(|| note(t(common::loading), false, cx)),
            )
    }
}
