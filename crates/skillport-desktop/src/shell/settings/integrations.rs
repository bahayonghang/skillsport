//! GitHub and provider operations use only credential status metadata.
//! Every secret is entered in a fresh masked field, dropped with the dialog.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window,
};
use skillport_core::secrets::SecretStorageState;

use super::{shared::*, SettingsPage};
use crate::i18n::{
    keys::{backendErrors, common, settings as k},
    t, t_with, Key,
};
use crate::models::settings_data::{AiTest, IntegrationsModel, Load, PatTest, SecretStatus};
use crate::theme::tokens::{settings as geo, spacing};
use crate::ui::{
    Button, Dialog, DialogAction, ExternalLink, InputState, Select, SettingRow, StatusChip, Switch,
    Tone,
};
use crate::views::settings::{
    ai::{self, Protocol, Region, TagPacing, PROVIDERS},
    catalog::expander::{AI_PROVIDER, GITHUB_PAT},
};

type Model = Entity<IntegrationsModel>;

pub(super) fn render(page: &SettingsPage, cx: &mut Context<SettingsPage>) -> Vec<AnyElement> {
    let source = page.integrations.clone();
    source.update(cx, |m, cx| m.ensure_loaded(cx));
    let model = source.read(cx);
    match model.load() {
        Load::Failed(error) => {
            let source = source.clone();
            return vec![retry(
                RETRY_INTEGRATIONS,
                error,
                move |cx| source.update(cx, |m, cx| m.reload(cx)),
                cx,
            )];
        }
        Load::Ready => {}
        _ => return vec![note(t(common::loading), false, cx).into_any_element()],
    }
    let mut body = Vec::new();
    if let Some(error) = model.last_error() {
        body.push(issue(error, cx));
    }
    let pat = page
        .section(GITHUB_PAT, cx)
        .row(secret_row(page, false, cx));
    body.push(page.anchor(GITHUB_PAT, pat));
    let form = model.form();
    let busy = model.ai_busy();
    let provider = ai::provider(&form.provider);
    let regions = provider.map_or(&[][..], |p| p.regions);
    let edit = source.clone();
    let select = Select::new("provider-choice", t(k::aiProviderLabel))
        .options(PROVIDERS.iter().map(|p| t(p.name)))
        .selected(PROVIDERS.iter().position(|p| p.id == form.provider))
        .disabled(busy)
        .on_change(move |i, _, cx| edit.update(cx, |m, cx| m.switch_provider(PROVIDERS[i].id, cx)));
    let edit = source.clone();
    let region = Select::new("region-choice", t(k::aiRegionLabel))
        .options(regions.iter().map(|r| {
            t(match r {
                Region::Cn => k::aiRegions::cn,
                Region::Intl => k::aiRegions::intl,
            })
        }))
        .selected(regions.iter().position(|r| *r == form.region))
        .disabled(busy || regions.len() < 2)
        .on_change(move |i, _, cx| {
            edit.update(cx, |m, cx| {
                let mut form = m.form().clone();
                form.region = regions[i];
                m.set_form(form, cx);
            })
        });
    let edit = source.clone();
    let custom = provider.is_some_and(|p| p.is_custom());
    let protocol = Select::new("protocol-choice", t(k::aiProtocolLabel))
        .options(
            [
                k::aiProtocolAuto,
                k::aiProtocolAnthropic,
                k::aiProtocolOpenAi,
            ]
            .map(t),
        )
        .selected(Protocol::ALL.iter().position(|p| *p == form.protocol))
        .disabled(!custom || busy)
        .on_change(move |i, _, cx| {
            edit.update(cx, |m, cx| {
                let mut form = m.form().clone();
                form.protocol = Protocol::ALL[i];
                m.set_form(form, cx);
            })
        });
    let wide = page.is_wide();
    let choice_row =
        |id, title, widget| SettingRow::new(id, t(title)).control(widget, geo::CONTROL_SELECT_W);
    let text_row = |id: &'static str, title: Key, value: String, editable: bool| {
        let mut row = SettingRow::new(id, t(title)).description(value.clone());
        if editable {
            let source = source.clone();
            row = row.control(
                Button::new(id, t(common::edit))
                    .disabled(busy)
                    .on_click(move |_, w, cx| {
                        open_value(title, Some(value.clone()), source.clone(), w, cx)
                    }),
                geo::CONTROL_BUTTON_W,
            );
        }
        row
    };
    let select_row = choice_row("ai-select", k::aiProviderLabel, select);
    let region_row = choice_row("ai-region", k::aiRegionLabel, region);
    let model_row = text_row("ai-model", k::aiModelLabel, form.model.clone(), true);
    let url_row = text_row(
        "ai-url",
        k::aiApiUrlLabel,
        if custom {
            form.custom_url.clone()
        } else {
            form.api_url()
        },
        custom,
    );
    let protocol_row = choice_row("ai-protocol", k::aiProtocolLabel, protocol);
    let ai = if wide {
        page.section(AI_PROVIDER, cx)
            .row(row_pair(
                page.item("ai-select", select_row.no_top_border().fill_height()),
                page.item(
                    "ai-region",
                    region_row.no_top_border().compact_indent().fill_height(),
                ),
                cx,
            ))
            .row(secret_row(page, true, cx))
            .row(row_pair(
                page.item("ai-model", model_row.no_top_border().fill_height()),
                page.item(
                    "ai-protocol",
                    protocol_row.no_top_border().compact_indent().fill_height(),
                ),
                cx,
            ))
            .row(page.item("ai-url", url_row))
            .row(page.item("ai-pace", pacing(&source, cx)))
    } else {
        page.section(AI_PROVIDER, cx)
            .row(page.item("ai-select", select_row))
            .row(page.item("ai-region", region_row))
            .row(secret_row(page, true, cx))
            .row(page.item("ai-model", model_row))
            .row(page.item("ai-url", url_row))
            .row(page.item("ai-protocol", protocol_row))
            .row(page.item("ai-pace", pacing(&source, cx)))
    };
    body.push(page.anchor(AI_PROVIDER, ai));
    body
}

fn pacing(source: &Model, cx: &App) -> SettingRow {
    let model = source.read(cx);
    let pace = model.pacing();
    let busy = model.ai_busy();
    let concurrency = source.clone();
    let interval = source.clone();
    let stop = source.clone();
    let choices = actions()
        .gap(spacing::LG)
        .child(
            gpui::div()
                .flex()
                .flex_row()
                .items_center()
                .gap(spacing::SM)
                .child(
                    Select::new("ai-concurrency", t(k::aiTagConcurrencyLabel))
                        .options(TagPacing::CONCURRENCY.map(|v| SharedString::from(v.to_string())))
                        .placeholder(SharedString::from(pace.concurrency.to_string()))
                        .selected(
                            TagPacing::CONCURRENCY
                                .iter()
                                .position(|v| *v == pace.concurrency),
                        )
                        .disabled(busy)
                        .on_change(move |i, _, cx| {
                            concurrency.update(cx, |m, cx| {
                                m.set_pacing(
                                    TagPacing {
                                        concurrency: TagPacing::CONCURRENCY[i],
                                        ..m.pacing()
                                    },
                                    cx,
                                )
                            })
                        }),
                )
                .child(t(k::aiTagConcurrencyLabel)),
        )
        .child(
            gpui::div()
                .flex()
                .flex_row()
                .items_center()
                .gap(spacing::SM)
                .child(
                    Select::new("ai-interval", t(k::aiTagIntervalLabel))
                        .options(TagPacing::INTERVALS_MS.map(|v| SharedString::from(v.to_string())))
                        .placeholder(SharedString::from(pace.interval_ms.to_string()))
                        .selected(
                            TagPacing::INTERVALS_MS
                                .iter()
                                .position(|v| *v == pace.interval_ms),
                        )
                        .disabled(busy)
                        .on_change(move |i, _, cx| {
                            interval.update(cx, |m, cx| {
                                m.set_pacing(
                                    TagPacing {
                                        interval_ms: TagPacing::INTERVALS_MS[i],
                                        ..m.pacing()
                                    },
                                    cx,
                                )
                            })
                        }),
                )
                .child(t(k::aiTagIntervalLabel)),
        )
        .child(
            Switch::new("ai-stop", pace.stop_on_rate_limit)
                .label(t(k::aiTagStopOn429Label))
                .disabled(busy)
                .on_change(move |active, _, cx| {
                    stop.update(cx, |m, cx| {
                        m.set_pacing(
                            TagPacing {
                                stop_on_rate_limit: active,
                                ..m.pacing()
                            },
                            cx,
                        )
                    })
                }),
        );
    SettingRow::new("ai-pace", t(k::aiTagRateTitle))
        .description(t(k::aiTagRateDesc))
        .body(choices)
}

fn status_badge(state: Option<&SecretStatus>, busy: bool) -> (Tone, SharedString) {
    use k::githubPatStorageState as s;
    match state {
        Some(st) => match st.storage {
            SecretStorageState::Stored => (Tone::Neutral, t(s::stored)),
            SecretStorageState::Session => (Tone::Info, t(s::session)),
            SecretStorageState::Missing => (Tone::Neutral, t(s::missing)),
            SecretStorageState::Unreadable => (Tone::Danger, t(s::unreadable)),
        },
        None if busy => (Tone::Neutral, t(common::loading)),
        None => (Tone::Neutral, t(common::unknown)),
    }
}

fn secret_row(page: &SettingsPage, ai_key: bool, cx: &App) -> AnyElement {
    let source = &page.integrations;
    let model = source.read(cx);
    let (id, editor, title, hint, clear_label, test_label, status, busy, testing) = if ai_key {
        (
            "ai-key",
            "edit-ai-key",
            k::aiApiKeyLabel,
            k::aiApiKeyUsageHint,
            k::aiApiKeyClear,
            k::aiTestConnection,
            model.ai_key(),
            model.ai_busy(),
            matches!(model.ai_test(), AiTest::Testing),
        )
    } else {
        (
            "github-token",
            "edit-github-token",
            k::githubPatLabel,
            k::githubPatRateLimitHint,
            k::githubPatClear,
            k::githubPatTest,
            model.pat(),
            model.pat_busy(),
            matches!(model.pat_test(), PatTest::Testing),
        )
    };
    let configured = status.is_some_and(|s| s.configured);
    let (badge_tone, badge_text) = status_badge(status, busy);
    let badge_selector = format!("{id}-status-badge");
    let badge_id = SharedString::from(badge_selector.clone());
    let mut meta_row = gpui::div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(spacing::SM)
        .child(
            gpui::div()
                .id(badge_id)
                .debug_selector(move || badge_selector)
                .role(Role::Status)
                .aria_label(badge_text.clone())
                .child(StatusChip::new(badge_tone, badge_text)),
        );
    let form = model.form();
    let provider = ai::provider(&form.provider);
    if ai_key {
        if let Some(fp) = status.and_then(|s| s.fingerprint.as_deref()) {
            meta_row = meta_row.child(note(
                t_with(k::aiApiKeyFingerprint, &[("fingerprint", fp)]),
                false,
                cx,
            ));
        }
    }

    let edit = source.clone();
    let clear = source.clone();
    let test = source.clone();
    let test_selector = format!("test-{id}");
    let clear_selector = format!("clear-{id}");
    let mut safe_buttons = actions()
        .child(
            gpui::div().debug_selector(move || editor.into()).child(
                Button::new(
                    editor,
                    t(if configured {
                        common::edit
                    } else {
                        common::add
                    }),
                )
                .disabled(busy)
                .on_click(move |_, w, cx| open_value(title, None, edit.clone(), w, cx)),
            ),
        )
        .child(
            gpui::div().debug_selector(move || test_selector).child(
                Button::new((id, 1usize), t(test_label))
                    .loading(testing)
                    .disabled((busy && !testing) || !configured)
                    .on_click(move |_, _, cx| {
                        test.update(cx, |m, cx| {
                            if ai_key {
                                m.test_ai(cx)
                            } else {
                                m.test_pat(cx)
                            }
                        })
                    }),
            ),
        );
    if ai_key {
        if let Some(url) = provider.and_then(|p| p.key_url(form.region)) {
            safe_buttons = safe_buttons.child(
                gpui::div()
                    .debug_selector(|| "ai-get-key".into())
                    .child(ExternalLink::new("ai-get-key", t(k::aiApiKeyGetLink), url)),
            );
        }
    }
    let clear_button = gpui::div().debug_selector(move || clear_selector).child(
        Button::new((id, 2usize), t(clear_label))
            .danger_ghost()
            .disabled(busy || !configured)
            .on_click(move |_, w, cx| {
                let source = clear.clone();
                confirm(
                    t(clear_label),
                    clear_label,
                    move |cx| {
                        source.update(cx, |m, cx| {
                            if ai_key {
                                m.clear_ai_key(cx)
                            } else {
                                m.clear_pat(cx)
                            }
                        })
                    },
                    w,
                    cx,
                );
            }),
    );
    let action_bar = gpui::div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(spacing::MD)
        .w_full()
        .child(safe_buttons)
        .child(clear_button);

    let mut content = stack().child(meta_row);
    if ai_key {
        if let AiTest::Done(result) = model.ai_test() {
            let name = provider.map(|p| t(p.name)).unwrap_or_default();
            let message = if result.ok {
                t_with(k::aiTestSuccess, &[("provider", &name)])
            } else {
                t(backendErrors::ai::request_failed)
            };
            content = content.child(note(message, !result.ok, cx));
        }
    } else if let PatTest::Done(result) = model.pat_test() {
        content = content.child(note(
            t(if result.ok {
                k::githubPatTestSuccess
            } else {
                k::githubPatTestFailure
            }),
            !result.ok,
            cx,
        ));
    }
    if status.is_some_and(|s| s.error.is_some()) {
        content = content.child(note(
            t(if ai_key {
                k::aiApiKeyMigrationWarning
            } else {
                k::githubPatMigrationWarning
            }),
            true,
            cx,
        ));
    }
    page.item(
        id,
        SettingRow::new(id, t(title))
            .description(t(hint))
            .body(content.child(action_bar)),
    )
}

struct ValueEditor {
    title: Key,
    field: Entity<InputState>,
    secret: bool,
    required: bool,
    source: Model,
}

impl ValueEditor {
    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let value = self.field.read(cx).value().to_string();
        if self.secret && value.trim().is_empty() {
            self.required = true;
            cx.notify();
            return;
        }
        self.source.update(cx, |m, cx| {
            if self.title == k::githubPatLabel {
                m.save_pat(value, cx);
            } else if self.title == k::aiApiKeyLabel {
                m.save_ai_key(value, cx);
            } else {
                let mut form = m.form().clone();
                if self.title == k::aiModelLabel {
                    form.model = value.trim().into();
                } else {
                    form.custom_url = value.trim().into();
                }
                m.set_form(form, cx);
            }
        });
        crate::ui::close_dialog("integration-value", w, cx);
    }
}

impl Render for ValueEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = if self.secret {
            "secret-entry"
        } else {
            "value-entry"
        };
        gpui::div()
            .debug_selector(move || id.into())
            .child(field(id, self.title, &self.field))
            .children(self.required.then(|| {
                note(t(crate::i18n::keys::settingsPage::secretRequired), true, cx)
                    .debug_selector(|| "secret-required".into())
            }))
    }
}

fn open_value(
    title: Key,
    initial: Option<String>,
    source: Model,
    window: &mut Window,
    cx: &mut App,
) {
    let secret = initial.is_none();
    let field = cx.new(|cx| {
        InputState::new(window, cx)
            .masked(secret)
            .default_value(initial.unwrap_or_default())
    });
    let model = source.read(cx);
    let configured = if title == k::githubPatLabel {
        model.pat()
    } else {
        model.ai_key()
    }
    .is_some_and(|s| s.configured);
    let editor = cx.new(|cx: &mut Context<ValueEditor>| {
        cx.subscribe_in(&field, window, |editor, _, event, w, cx| match event {
            crate::ui::InputEvent::PressEnter { .. } => editor.submit(w, cx),
            crate::ui::InputEvent::Change => {
                editor.required = false;
                cx.notify();
            }
            _ => {}
        })
        .detach();
        ValueEditor {
            title,
            field,
            secret,
            source,
            required: false,
        }
    });
    let mut dialog = Dialog::new("integration-value", t(title)).body(editor.clone());
    if secret && configured {
        dialog = dialog.text(t(if title == k::githubPatLabel {
            k::githubPatConfiguredNoReveal
        } else {
            k::aiApiKeyConfiguredNoReveal
        }));
    }
    dialog
        .action(DialogAction::cancel())
        .action(
            DialogAction::new("save", t(common::save), move |w, cx| {
                editor.update(cx, |v, cx| v.submit(w, cx));
            })
            .primary()
            .keep_open(),
        )
        .open(window, cx);
}
