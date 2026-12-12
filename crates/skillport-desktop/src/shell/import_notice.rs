//! Placeholder for the GitHub import flow until the W2 wizard lands: shows the
//! source an import intent opened and the pending FIFO, with the 1.x
//! open-next / discard / close actions. It never previews or imports.

use crate::i18n::{keys, t, t_with};
use crate::models::import_intent::ImportIntentModel;
use crate::theme;
use crate::theme::tokens::{radius, spacing};
use crate::theme::typography::{TextRole, TypographyExt as _};
use crate::ui::Button;
use gpui::{
    AnyElement, App, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _,
};

/// Locale keys this notice uses (all from the 1.x import-intent UI). The typed
/// `keys::` constants already fail the build when a key is missing in en; the
/// test below also requires each one in zh.
pub const KEYS: [&str; 6] = [
    "marketplace.githubImportTitle",
    "importIntent.pendingTitle",
    "importIntent.closeCurrentFirst",
    "importIntent.openPending",
    "importIntent.discard",
    "common.close",
];

/// `None` when there is nothing to show.
pub fn render(model: &Entity<ImportIntentModel>, cx: &App) -> Option<AnyElement> {
    let session = model.read(cx).session();
    let wizard_open = session.wizard_open();
    let source = session.source().to_string();
    let pending = session.pending().len();
    if !wizard_open && pending == 0 {
        return None;
    }
    let tokens = theme::tokens(cx);

    let mut notice = gpui::div()
        .debug_selector(|| "import-notice".into())
        .flex()
        .flex_col()
        .gap(spacing::SM)
        .mx(spacing::PAGE)
        .mb(spacing::MD)
        .p(spacing::MD)
        .rounded(radius::CARD)
        .border_1()
        .border_color(tokens.border)
        .text_role(TextRole::Body);

    if wizard_open {
        let dismiss = model.clone();
        notice = notice.child(
            gpui::div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(spacing::MD)
                .child(
                    gpui::div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(
                            gpui::div()
                                .semibold()
                                .child(t(keys::marketplace::githubImportTitle)),
                        )
                        .child(gpui::div().text_color(tokens.muted).child(source)),
                )
                .child(
                    Button::new("import-notice-close", t(keys::common::close))
                        .ghost()
                        .on_click(move |_, _, cx| {
                            dismiss.update(cx, |model, cx| model.dismiss(cx))
                        }),
                ),
        );
    }

    if pending > 0 {
        let count = pending.to_string();
        let mut row = gpui::div()
            .flex()
            .flex_row()
            .items_center()
            .gap(spacing::SM)
            .child(gpui::div().flex_1().child(t_with(
                keys::importIntent::pendingTitle,
                &[("count", count.as_str())],
            )));
        if wizard_open {
            row = row.child(
                gpui::div()
                    .text_color(tokens.muted)
                    .child(t(keys::importIntent::closeCurrentFirst)),
            );
        } else {
            let consume = model.clone();
            row = row.child(
                Button::new(
                    "import-notice-open-next",
                    t(keys::importIntent::openPending),
                )
                .on_click(move |_, _, cx| {
                    consume.update(cx, |model, cx| model.consume_pending(cx))
                }),
            );
        }
        let discard = model.clone();
        row = row.child(
            Button::new("import-notice-discard", t(keys::importIntent::discard))
                .ghost()
                .on_click(move |_, _, cx| {
                    discard.update(cx, |model, cx| model.discard_pending(cx))
                }),
        );
        notice = notice.child(row);
    }

    Some(notice.into_any_element())
}

#[cfg(test)]
mod tests {
    use super::KEYS;

    #[test]
    fn every_key_exists_in_both_locales() {
        for source in [
            include_str!("../../../../src/i18n/locales/en.json"),
            include_str!("../../../../src/i18n/locales/zh.json"),
        ] {
            let catalog: serde_json::Value = serde_json::from_str(source).expect("locale JSON");
            for key in KEYS {
                let value = key
                    .split('.')
                    .try_fold(&catalog, |node, part| node.get(part))
                    .and_then(|node| node.as_str());
                assert!(value.is_some_and(|text| !text.is_empty()), "missing {key}");
            }
        }
    }
}
