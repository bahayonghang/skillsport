//! Central update policy and user-configured scan directories.
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Window,
};

use super::{shared::*, SettingsPage};
use crate::i18n::{
    keys::{addDir as dir, common, settings as k},
    t, t_with,
};
use crate::models::settings_data::{Load, SkillSourcesModel, UpdateCheckMode};
use crate::theme::tokens::settings as geo;
use crate::ui::{
    input_state, settings_icon, ActionFeedback, Button, Dialog, DialogAction, InputState, Select,
    SettingCard, SettingRow, Switch,
};
use crate::views::settings::catalog::expander::SCAN_DIRECTORIES;

pub(super) fn create(
    source: std::sync::Arc<dyn crate::models::settings_data::SettingsDataSource>,
    cx: &mut Context<SettingsPage>,
) -> Entity<SkillSourcesModel> {
    use crate::models::settings_data::DirectoriesChanged;
    let source = SkillSourcesModel::create(source, cx);
    cx.observe(&source, |_, _, cx| cx.notify()).detach();
    cx.subscribe(&source, |page, _, _: &DirectoriesChanged, cx| {
        page.deps.platforms.update(cx, |p, cx| p.rescan(cx));
    })
    .detach();
    source
}

pub(crate) fn update_mode_select(
    id: &'static str,
    sources: &Entity<SkillSourcesModel>,
    cx: &App,
) -> Select {
    let model = sources.read(cx);
    let source = sources.clone();
    Select::new(id, t(k::centralUpdateCheckModeTitle))
        .options([
            t(k::centralUpdateCheckModeRegular),
            t(k::centralUpdateCheckModeSync),
        ])
        .selected(UpdateCheckMode::ALL.iter().position(|v| *v == model.mode()))
        .disabled(!model.load().is_ready() || model.saving_mode())
        .on_change(move |index, _, cx| {
            source.update(cx, |m, cx| m.set_mode(UpdateCheckMode::ALL[index], cx))
        })
}
const MODE: &str = "central-update-check-mode";
const ADD: &str = "settings-add-directory";

pub(super) fn render(page: &SettingsPage, cx: &mut Context<SettingsPage>) -> Vec<AnyElement> {
    let sources = page.sources.clone();
    sources.update(cx, |m, cx| m.ensure_loaded(cx));
    let model = sources.read(cx);
    let mut body = Vec::new();
    if let Load::Failed(error) = model.load() {
        let source = sources.clone();
        body.push(retry(
            RETRY_SOURCES,
            error,
            move |cx| source.update(cx, |m, cx| m.reload(cx)),
            cx,
        ));
    }
    if let Some(error) = model.last_error() {
        body.push(issue(error, cx));
    }
    let ready = model.load().is_ready();
    let choices = update_mode_select("settings-update-mode", &sources, cx);
    let mode = SettingCard::new(MODE, t(k::centralUpdateCheckModeTitle))
        .icon(settings_icon(MODE).expect("central-update-check-mode icon"))
        .description(t(match model.mode() {
            UpdateCheckMode::Regular => k::centralUpdateCheckModeRegularDesc,
            UpdateCheckMode::Sync => k::centralUpdateCheckModeSyncDesc,
        }))
        .control(choices, geo::CONTROL_SEGMENTED_W)
        .highlighted(page.is_highlighted(MODE));
    let source = sources.clone();
    let scan_add = SettingRow::new("scan-add", t(k::addDirectory)).control(
        gpui::div().debug_selector(|| ADD.into()).child(
            Button::new(ADD, t(common::add))
                .disabled(!ready || model.is_adding())
                .on_click(move |_, w, cx| open_add(source.clone(), w, cx)),
        ),
        geo::CONTROL_BUTTON_W,
    );
    let has_builtins = model.directories().iter().any(|d| d.is_builtin);
    let mut section = page
        .section(SCAN_DIRECTORIES, cx)
        .row(page.item("scan-add", scan_add));
    if !ready {
        if matches!(model.load(), Load::Loading) {
            section = section.row(SettingRow::new("directory-loading", t(common::loading)));
        }
    } else if model.directories().is_empty() {
        section = section.row(SettingRow::new("directory-empty", t(k::noDirs)));
    }
    let user_rows: Vec<SettingRow> = model
        .directories()
        .iter()
        .filter(|d| !d.is_builtin)
        .map(|dir| {
            let dir_id = dir.id as usize;
            let path = dir.path.clone();
            let source = sources.clone();
            let toggle = Switch::new(("scan-toggle", dir_id), dir.is_active)
                .accessible_name(path.clone())
                .on_change(move |active, _, cx| {
                    source.update(cx, |m, cx| m.set_active(&path, active, cx))
                });
            let path = dir.path.clone();
            let source = sources.clone();
            let label = t_with(k::removeDirLabel, &[("path", &path)]);
            let remove = gpui::div()
                .debug_selector(move || format!("scan-remove-{dir_id}"))
                .child(
                    Button::new(("scan-remove", dir_id), t(common::delete))
                        .danger_ghost()
                        .accessible_name(label.clone())
                        .on_click(move |_, window, cx| {
                            let source = source.clone();
                            let path = path.clone();
                            confirm(
                                label.clone(),
                                common::delete,
                                move |cx| source.update(cx, |m, cx| m.remove(&path, cx)),
                                window,
                                cx,
                            );
                        }),
                );
            SettingRow::new(format!("directory-{}", dir.id), dir.path.clone())
                .control(actions().child(toggle).child(remove), geo::CONTROL_BUTTON_W)
        })
        .collect();
    section = section.rows(user_rows.into_iter().map(IntoElement::into_any_element));
    if has_builtins {
        let settings = cx.entity();
        section = section.row(
            SettingRow::new("scan-builtins", t(k::builtinDir)).control(
                Button::new(
                    "builtin-toggle",
                    t(if page.show_builtin {
                        common::collapse
                    } else {
                        common::expand
                    }),
                )
                .expanded(page.show_builtin)
                .on_click(move |_, _, cx| {
                    settings.update(cx, |p, cx| {
                        p.show_builtin = !p.show_builtin;
                        cx.notify();
                    })
                }),
                geo::CONTROL_BUTTON_W,
            ),
        );
        if page.show_builtin {
            let builtin_rows: Vec<SettingRow> = model
                .directories()
                .iter()
                .filter(|d| d.is_builtin)
                .map(|dir| SettingRow::new(format!("directory-{}", dir.id), dir.path.clone()))
                .collect();
            section = section.rows(builtin_rows.into_iter().map(IntoElement::into_any_element));
        }
    }
    let mode_el = page.anchor(MODE, mode);
    let scan_el = page.anchor(SCAN_DIRECTORIES, section);
    // Keep Scan Directories full-width below Central update check mode so the
    // single-row policy card never creates an empty pit beneath it on wide views.
    body.push(mode_el);
    body.push(scan_el);
    body
}

struct AddDirectory {
    source: Entity<SkillSourcesModel>,
    input: Entity<InputState>,
    feedback: ActionFeedback,
}

fn open_add(source: Entity<SkillSourcesModel>, window: &mut Window, cx: &mut App) {
    let form = cx.new(|cx| AddDirectory {
        source,
        input: input_state(t(dir::pathPlaceholder), window, cx),
        feedback: ActionFeedback::default(),
    });
    Dialog::new(ADD, t(dir::title))
        .body(form.clone())
        .action(DialogAction::cancel())
        .action(
            DialogAction::new("add", t(dir::add), move |window, cx| {
                form.update(cx, |form, cx| form.submit(window, cx))
            })
            .primary()
            .keep_open(),
        )
        .open(window, cx);
}

impl AddDirectory {
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.feedback.begin() {
            return;
        }
        let path = self.input.read(cx).value().trim().to_string();
        if path.is_empty() {
            self.feedback.fail(t(dir::pathRequired));
            cx.notify();
            return;
        }
        let done = completion(ADD, window, cx, |s| &mut s.feedback);
        self.source.update(cx, |m, cx| m.add(path, done, cx));
        cx.notify();
    }
}
impl Render for AddDirectory {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stack()
            .child(field("directory-path", dir::pathLabel, &self.input))
            .children(
                self.feedback
                    .error()
                    .cloned()
                    .map(|msg| note(msg, true, cx)),
            )
            .children(
                self.feedback
                    .is_submitting()
                    .then(|| note(t(dir::adding), false, cx)),
            )
    }
}
