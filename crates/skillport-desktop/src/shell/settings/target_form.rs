//! Transient forms. Typed passwords stay inside the masked editor until
//! submitted to the SecretStore-backed command, never in page state.
use gpui::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Window,
};
use skillport_core::targets::{SshAuthMethod, TargetKind, TargetSummary};

use super::{
    connections::{result, Model},
    shared::*,
};
use crate::i18n::{
    keys::{common, settingsPage as page, targets as k},
    t, t_with,
};
use crate::ui::{
    close_dialog, ActionFeedback, Button, Dialog, DialogAction, InputEvent, InputState, Segmented,
    Select,
};
use crate::views::settings::targets::{SshForm, WslForm};

const EDIT: &str = "target-edit";
const REPAIR: &str = "target-password";
type Input = Entity<InputState>;

struct Editor {
    source: Model,
    id: Option<String>,
    label: Input,
    fields: Fields,
    feedback: ActionFeedback,
}

enum Fields {
    Ssh {
        host: Input,
        user: Input,
        port: Input,
        password: Input,
        path: Input,
        auth: SshAuthMethod,
    },
    Wsl {
        distribution: Input,
    },
    Password(Input),
}

fn input(value: String, masked: bool, window: &mut Window, cx: &mut Context<Editor>) -> Input {
    let field = cx.new(|cx| {
        InputState::new(window, cx)
            .masked(masked)
            .default_value(value)
    });
    cx.subscribe(&field, |editor, _, event, cx| {
        if matches!(event, InputEvent::Change) {
            editor.source.update(cx, |s, cx| s.forget_test(EDIT, cx));
            cx.notify();
        }
    })
    .detach();
    field
}

pub(super) fn open(
    source: Model,
    kind: TargetKind,
    target: Option<&TargetSummary>,
    window: &mut Window,
    cx: &mut App,
) {
    let title = target
        .map(|s| t_with(k::editLabel, &[("label", &s.label)]))
        .unwrap_or_else(|| {
            t(if kind == TargetKind::Ssh {
                k::addSshTitle
            } else {
                k::addWslTitle
            })
        });
    source.update(cx, |m, cx| m.forget_test(EDIT, cx));
    let editor = cx.new(|cx| {
        let label = input(
            target.map(|s| s.label.clone()).unwrap_or_default(),
            false,
            window,
            cx,
        );
        let fields = if kind == TargetKind::Ssh {
            let initial = target.map(SshForm::from_target).unwrap_or_default();
            Fields::Ssh {
                host: input(initial.host, false, window, cx),
                user: input(initial.username, false, window, cx),
                port: input(initial.port, false, window, cx),
                password: input(String::new(), true, window, cx),
                path: input(initial.key_path, false, window, cx),
                auth: initial.auth,
            }
        } else {
            let initial = target.map(WslForm::from_target).unwrap_or_default();
            Fields::Wsl {
                distribution: input(initial.distribution, false, window, cx),
            }
        };
        cx.observe(&source, |_, _, cx| cx.notify()).detach();
        Editor {
            source,
            id: target.map(|t| t.id.clone()),
            label,
            fields,
            feedback: ActionFeedback::default(),
        }
    });
    let test = editor.clone();
    Dialog::new(EDIT, title)
        .body(editor.clone())
        .action(DialogAction::cancel())
        .action(
            DialogAction::new("test", t(k::test), move |w, cx| {
                test.update(cx, |v, cx| v.submit(true, w, cx))
            })
            .keep_open(),
        )
        .action(
            DialogAction::new("save", t(common::save), move |w, cx| {
                editor.update(cx, |v, cx| v.submit(false, w, cx))
            })
            .primary()
            .keep_open(),
        )
        .open(window, cx);
}

pub(super) fn password(source: Model, target: &TargetSummary, window: &mut Window, cx: &mut App) {
    let editor = cx.new(|cx| {
        let password = input(String::new(), true, window, cx);
        Editor {
            source,
            id: Some(target.id.clone()),
            label: password.clone(),
            fields: Fields::Password(password),
            feedback: ActionFeedback::default(),
        }
    });
    Dialog::new(
        REPAIR,
        t_with(k::updatePasswordFor, &[("label", &target.label)]),
    )
    .body(editor.clone())
    .action(DialogAction::cancel())
    .action(
        DialogAction::new("save", t(k::updatePassword), move |w, cx| {
            editor.update(cx, |v, cx| v.submit(false, w, cx))
        })
        .primary()
        .keep_open(),
    )
    .open(window, cx);
}

impl Editor {
    fn submit(&mut self, test: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.feedback.is_submitting()
            || matches!(self.source.read(cx).test(EDIT), Some(TargetTest::Testing))
        {
            return;
        }
        self.feedback.reset();
        cx.notify();
        let id = self.id.clone();
        let value = |field: &Input| field.read(cx).value().to_string();
        match &self.fields {
            Fields::Password(password) => {
                let password = value(password);
                if password.trim().is_empty() {
                    self.feedback.fail(t(k::passwordRequired));
                    return;
                }
                if let Some(id) = id {
                    self.source
                        .update(cx, |m, cx| m.update_password(&id, password, cx));
                    close_dialog(REPAIR, window, cx);
                }
            }
            Fields::Ssh {
                host,
                user,
                port,
                path,
                password,
                auth,
            } => {
                let form = SshForm {
                    label: value(&self.label),
                    host: value(host),
                    username: value(user),
                    port: value(port),
                    key_path: value(path),
                    password: value(password),
                    auth: *auth,
                };
                if !form.is_complete() {
                    self.feedback.fail(t(page::invalidSsh));
                    return;
                }
                if form.auth == SshAuthMethod::Password
                    && id.is_none()
                    && form.password.trim().is_empty()
                {
                    self.feedback.fail(t(k::passwordRequired));
                    return;
                }
                if test {
                    self.source
                        .update(cx, |m, cx| m.test_ssh(EDIT, id, &form, cx));
                } else {
                    self.feedback.begin();
                    let done = completion(EDIT, window, cx, |s| &mut s.feedback);
                    self.source
                        .update(cx, |m, cx| m.save_ssh(id, &form, done, cx));
                }
            }
            Fields::Wsl { distribution } => {
                let form = WslForm {
                    label: value(&self.label),
                    distribution: value(distribution),
                };
                if !form.is_complete() {
                    self.feedback.fail(t(page::invalidWsl));
                    return;
                }
                if test {
                    self.source
                        .update(cx, |m, cx| m.test_wsl(EDIT, id, &form, cx));
                } else {
                    self.feedback.begin();
                    let done = completion(EDIT, window, cx, |s| &mut s.feedback);
                    self.source
                        .update(cx, |m, cx| m.save_wsl(id, &form, done, cx));
                }
            }
        }
    }
}

use crate::models::settings_data::TargetTest;

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let source = self.source.clone();
        let model = source.read(cx);
        let body = match &self.fields {
            Fields::Password(input) => {
                stack().child(field("password", k::updatePasswordPlaceholder, input))
            }
            Fields::Ssh {
                host,
                user,
                port,
                path,
                password,
                auth,
            } => {
                let editor = cx.entity();
                let credential = if *auth == SshAuthMethod::Key {
                    field("path", k::keyPathPlaceholder, path)
                } else {
                    field(
                        "password",
                        if self.id.is_some() {
                            k::passwordOptionalPlaceholder
                        } else {
                            k::passwordPlaceholder
                        },
                        password,
                    )
                };
                stack()
                    .debug_selector(|| "target-ssh-form".into())
                    .child(field("alias", k::labelPlaceholder, &self.label))
                    .child(field("host", k::hostPlaceholder, host))
                    .child(field("user", k::usernamePlaceholder, user))
                    .child(field("port", k::portLabel, port))
                    .child(
                        Segmented::new("auth", t(k::authMethodLabel))
                            .items([t(k::authKey), t(k::authPassword)])
                            .selected((*auth == SshAuthMethod::Password) as usize)
                            .on_change(move |i, _, cx| {
                                editor.update(cx, |v, cx| {
                                    if let Fields::Ssh { auth, .. } = &mut v.fields {
                                        *auth = if i == 0 {
                                            SshAuthMethod::Key
                                        } else {
                                            SshAuthMethod::Password
                                        };
                                    }
                                    v.source.update(cx, |m, cx| m.forget_test(EDIT, cx));
                                    cx.notify();
                                })
                            }),
                    )
                    .child(credential)
                    .child(note(t(k::sshHint), false, cx))
            }
            Fields::Wsl { distribution } => {
                let refresh = source.clone();
                let mut body = stack()
                    .debug_selector(|| "target-wsl-form".into())
                    .child(field("alias", k::wslAliasLabel, &self.label))
                    .child(field("distribution", k::wslDistributionLabel, distribution))
                    .child(
                        Button::new("refresh-wsl", t(k::wslListRefresh))
                            .loading(model.distributions_loading())
                            .on_click(move |_, _, cx| {
                                refresh.update(cx, |m, cx| m.refresh_distributions(cx))
                            }),
                    );
                if !model.distributions().is_empty() {
                    let names: Vec<_> = model
                        .distributions()
                        .iter()
                        .map(|d| d.name.clone())
                        .collect();
                    let distribution = distribution.clone();
                    body = body.child(
                        Select::new("distro", t(k::wslDistributionLabel))
                            .placeholder(t(k::wslDistributionSelectPlaceholder))
                            .options(names.iter().cloned().map(Into::into))
                            .selected(
                                names
                                    .iter()
                                    .position(|n| n == distribution.read(cx).value().as_ref()),
                            )
                            .on_change(move |i, w, cx| {
                                distribution
                                    .update(cx, |s, cx| s.set_value(names[i].clone(), w, cx))
                            }),
                    );
                }
                body.child(note(t(k::wslHint), false, cx))
            }
        };
        body.children(
            self.feedback
                .error()
                .cloned()
                .map(|msg| note(msg, true, cx)),
        )
        .children(
            self.feedback
                .is_submitting()
                .then(|| note(t(common::loading), false, cx)),
        )
        .children(result(model.test(EDIT), cx))
    }
}
