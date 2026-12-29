//! Gallery pages 0 (buttons, status chips) and 1 (inputs, selection controls).

use gpui::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, Window};

use super::{card, row, Gallery};
use crate::i18n::{keys, t};
use crate::theme::tokens::{size, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::{
    search_input, Badge, Button, ButtonVariant, Checkbox, IconButton, IconName, Preview, Radio,
    Segmented, Select, StatusChip, Switch, TextInput, Tone,
};

/// Static looks shown for each control, left to right.
const LOOKS: [Preview; 4] = [
    Preview::Live,
    Preview::Hover,
    Preview::FocusVisible,
    Preview::Active,
];

/// Page 0: buttons and status chips.
pub(super) fn render_buttons(
    _: &mut Gallery,
    _: &mut Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    gpui::div()
        .flex()
        .flex_col()
        .gap(spacing::LG)
        .child(buttons(cx))
        .child(status(cx))
        .into_any_element()
}

/// Page 1: inputs and selection controls.
pub(super) fn render_inputs(
    gallery: &mut Gallery,
    _: &mut Window,
    cx: &mut Context<Gallery>,
) -> AnyElement {
    gpui::div()
        .flex()
        .flex_col()
        .gap(spacing::LG)
        .child(inputs(gallery, cx))
        .child(selection(gallery, cx))
        .into_any_element()
}

fn state_labels() -> Vec<gpui::SharedString> {
    vec![
        t(keys::gallery::stateDefault),
        t(keys::gallery::stateHover),
        t(keys::gallery::stateFocus),
        t(keys::gallery::statePressed),
        t(keys::gallery::stateDisabled),
        t(keys::gallery::stateLoading),
    ]
}

fn buttons(cx: &mut Context<Gallery>) -> impl IntoElement {
    let variants = [
        (
            "button-primary",
            ButtonVariant::Primary,
            t(keys::gallery::primary),
        ),
        (
            "button-secondary",
            ButtonVariant::Secondary,
            t(keys::gallery::secondary),
        ),
        (
            "button-ghost",
            ButtonVariant::Ghost,
            t(keys::gallery::ghost),
        ),
        (
            "button-destructive",
            ButtonVariant::Destructive,
            t(keys::gallery::destructive),
        ),
        (
            "button-danger-ghost",
            ButtonVariant::DangerGhost,
            t(keys::gallery::dangerGhost),
        ),
        (
            "button-external-link",
            ButtonVariant::ExternalLink,
            t(keys::gallery::externalLink),
        ),
    ];
    let header = row(
        gpui::SharedString::default(),
        state_labels().into_iter().map(|label| {
            gpui::div()
                .w(size::GALLERY_CELL)
                .child(label)
                .into_any_element()
        }),
    );
    let mut card = card("gallery-buttons", t(keys::gallery::buttons), cx).child(header);
    for (id, variant, label) in variants {
        let mut items: Vec<AnyElement> = LOOKS
            .iter()
            .enumerate()
            .map(|(index, look)| {
                cell(
                    Button::new((id, index), label.clone())
                        .variant(variant)
                        .preview(*look),
                )
            })
            .collect();
        items.push(cell(
            Button::new((id, 4usize), label.clone())
                .variant(variant)
                .disabled(true),
        ));
        items.push(cell(
            Button::new((id, 5usize), label.clone())
                .variant(variant)
                .loading(true),
        ));
        card = card.child(row(label, items));
    }
    let icons = [
        (IconName::RefreshCw, t(keys::common::refresh)),
        (IconName::Ellipsis, t(keys::common::skillCardMoreActions)),
    ];
    for (index, (icon, label)) in icons.into_iter().enumerate() {
        let mut items: Vec<AnyElement> = LOOKS
            .iter()
            .enumerate()
            .map(|(look_index, look)| {
                cell(
                    IconButton::new(
                        ("icon-button", index * 10 + look_index),
                        icon.clone(),
                        label.clone(),
                    )
                    .preview(*look),
                )
            })
            .collect();
        items.push(cell(
            IconButton::new(("icon-button", index * 10 + 4), icon.clone(), label.clone())
                .disabled(true),
        ));
        items.push(cell(
            IconButton::new(("icon-button", index * 10 + 5), icon, label.clone()).loading(true),
        ));
        let row_label = if index == 0 {
            t(keys::gallery::iconButtons)
        } else {
            gpui::SharedString::default()
        };
        card = card.child(row(row_label, items));
    }
    card
}

/// A fixed-width slot so the state columns line up.
fn cell(element: impl IntoElement) -> AnyElement {
    gpui::div()
        .w(size::GALLERY_CELL)
        .flex()
        .flex_row()
        .child(element)
        .into_any_element()
}

fn inputs(gallery: &Gallery, cx: &mut Context<Gallery>) -> impl IntoElement {
    let samples = &gallery.samples;
    let fields = [
        (
            t(keys::gallery::stateDefault),
            TextInput::new("input-default", &samples.name).label(t(keys::gallery::inputLabel)),
        ),
        (
            t(keys::gallery::stateFocus),
            TextInput::new("input-focus", &samples.focused_name)
                .label(t(keys::gallery::inputLabel))
                .preview(Preview::FocusVisible),
        ),
        (
            t(keys::gallery::stateError),
            TextInput::new("input-error", &samples.invalid_name)
                .label(t(keys::gallery::inputLabel))
                .error(Some(t(keys::gallery::inputError))),
        ),
        (
            t(keys::gallery::stateDisabled),
            TextInput::new("input-disabled", &samples.disabled_name)
                .label(t(keys::gallery::inputLabel))
                .disabled(true),
        ),
        (
            t(keys::common::search),
            search_input("input-search", &samples.search),
        ),
    ];
    card("gallery-inputs", t(keys::gallery::inputs), cx).child(
        gpui::div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(spacing::LG)
            .children(fields.into_iter().map(|(caption, field)| {
                gpui::div()
                    .w(size::GALLERY_CELL * 4.)
                    .flex()
                    .flex_col()
                    .gap(spacing::XS)
                    .child(gpui::div().text_role(TextRole::Meta).child(caption))
                    .child(field)
            })),
    )
}

fn status(cx: &mut Context<Gallery>) -> impl IntoElement {
    let chips = [
        (Tone::Success, t(keys::gallery::chipSuccess)),
        (Tone::Warning, t(keys::gallery::chipWarning)),
        (Tone::Danger, t(keys::gallery::chipDanger)),
        (Tone::Info, t(keys::gallery::chipInfo)),
        (Tone::Secondary, t(keys::gallery::chipSecondary)),
        (Tone::Neutral, t(keys::gallery::chipNeutral)),
    ];
    let badges = [Tone::Neutral, Tone::Success, Tone::Danger, Tone::Info];
    card("gallery-status", t(keys::gallery::status), cx)
        .child(
            gpui::div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(spacing::SM)
                .children(
                    chips
                        .into_iter()
                        .map(|(tone, label)| StatusChip::new(tone, label)),
                ),
        )
        .child(
            gpui::div().flex().flex_row().gap(spacing::SM).children(
                badges
                    .into_iter()
                    .enumerate()
                    .map(|(index, tone)| Badge::count(index * 7 + 3).tone(tone)),
            ),
        )
}

fn selection(gallery: &Gallery, cx: &mut Context<Gallery>) -> impl IntoElement {
    let samples = &gallery.samples;
    let view = cx.entity();
    let update = move |apply: fn(&mut Gallery, usize)| {
        let view = view.clone();
        move |value: usize, _: &mut Window, cx: &mut gpui::App| {
            view.update(cx, |gallery, cx| {
                apply(gallery, value);
                cx.notify();
            })
        }
    };
    let toggle = |apply: fn(&mut Gallery, bool)| {
        let view = cx.entity();
        move |value: bool, _: &mut Window, cx: &mut gpui::App| {
            view.update(cx, |gallery, cx| {
                apply(gallery, value);
                cx.notify();
            })
        }
    };

    let checkboxes: Vec<AnyElement> = vec![
        cell(
            Checkbox::new("check-live", samples.checked)
                .label(t(keys::gallery::checkbox))
                .on_change(toggle(|g, v| g.samples.checked = v)),
        ),
        cell(Checkbox::new("check-off", false).label(t(keys::gallery::checkbox))),
        cell(
            Checkbox::new("check-focus", true)
                .label(t(keys::gallery::checkbox))
                .preview(Preview::FocusVisible),
        ),
        cell(
            Checkbox::new("check-disabled", true)
                .label(t(keys::gallery::checkbox))
                .disabled(true),
        ),
    ];
    let radios: Vec<AnyElement> = vec![
        cell(
            Radio::new("radio-symlink", samples.radio == 0)
                .label(t(keys::gallery::radioSymlink))
                .on_change(toggle(|g, _| g.samples.radio = 0)),
        ),
        cell(
            Radio::new("radio-copy", samples.radio == 1)
                .label(t(keys::gallery::radioCopy))
                .on_change(toggle(|g, _| g.samples.radio = 1)),
        ),
        cell(
            Radio::new("radio-focus", true)
                .label(t(keys::gallery::stateFocus))
                .preview(Preview::FocusVisible),
        ),
        cell(
            Radio::new("radio-disabled", false)
                .label(t(keys::gallery::stateDisabled))
                .disabled(true),
        ),
    ];
    let switches: Vec<AnyElement> = vec![
        cell(
            Switch::new("switch-live", samples.switch_on)
                .label(t(keys::gallery::switchLabel))
                .on_change(toggle(|g, v| g.samples.switch_on = v)),
        ),
        cell(Switch::new("switch-off", false).label(t(keys::gallery::switchLabel))),
        cell(
            Switch::new("switch-focus", true)
                .label(t(keys::gallery::stateFocus))
                .preview(Preview::FocusVisible),
        ),
        cell(
            Switch::new("switch-disabled", true)
                .label(t(keys::gallery::stateDisabled))
                .disabled(true),
        ),
    ];
    let sort_options = vec![
        t(keys::gallery::sortName),
        t(keys::gallery::sortUpdated),
        t(keys::gallery::sortSource),
    ];
    let selects: Vec<AnyElement> = vec![
        Select::new("select-live", t(keys::gallery::sortBy))
            .options(sort_options.clone())
            .selected(Some(samples.sort))
            .on_change(update(|g, v| g.samples.sort = v))
            .into_any_element(),
        Select::new("select-disabled", t(keys::gallery::sortBy))
            .options(sort_options)
            .selected(Some(0))
            .disabled(true)
            .into_any_element(),
    ];
    let views = [
        t(keys::gallery::viewList),
        t(keys::gallery::viewGrid),
        t(keys::gallery::viewTable),
    ];
    let segmented: Vec<AnyElement> = vec![
        Segmented::new("segmented-live", t(keys::gallery::viewLabel))
            .items(views.clone())
            .selected(samples.view)
            .on_change(update(|g, v| g.samples.view = v))
            .into_any_element(),
        Segmented::new("segmented-preview", t(keys::gallery::viewLabel))
            .items(views.clone())
            .selected(0)
            .preview(1, Preview::Hover)
            .into_any_element(),
        Segmented::new("segmented-focus", t(keys::gallery::viewLabel))
            .items(views.clone())
            .selected(2)
            .preview(2, Preview::FocusVisible)
            .into_any_element(),
        Segmented::new("segmented-disabled", t(keys::gallery::viewLabel))
            .items(views)
            .selected(0)
            .disabled(true)
            .into_any_element(),
    ];
    let tabs = Segmented::tabs("tabs-live", t(keys::gallery::tabsLabel))
        .items([
            t(keys::gallery::tabOverview),
            t(keys::gallery::tabFiles),
            t(keys::gallery::tabHistory),
        ])
        .selected(samples.tab)
        .on_change(update(|g, v| g.samples.tab = v))
        .into_any_element();

    card("gallery-selection", t(keys::gallery::selection), cx)
        .child(row(t(keys::gallery::checkbox), checkboxes))
        .child(row(t(keys::gallery::radioSymlink), radios))
        .child(row(t(keys::gallery::switchLabel), switches))
        .child(row(t(keys::gallery::sortBy), selects))
        .child(row(t(keys::gallery::viewLabel), segmented))
        .child(row(t(keys::gallery::tabsLabel), [tabs]))
}
