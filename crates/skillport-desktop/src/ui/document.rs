//! Markdown presentation and editing for skills and rules.

use gpui::{App, AppContext as _, Entity, IntoElement, Styled as _, Window};
pub use gpui_component::input::EditorState;
use gpui_component::{
    input::Editor,
    text::{TextView, TextViewState},
};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

pub fn markdown_editor(text: String, w: &mut Window, cx: &mut App) -> Entity<EditorState> {
    cx.new(|cx| {
        EditorState::new(w, cx)
            .language("markdown")
            .line_number(true)
            .default_value(text)
    })
}

pub fn body_editor(editor: &Entity<EditorState>, readonly: bool) -> impl IntoElement {
    Editor::new(editor)
        .aria_label(crate::i18n::t(crate::i18n::keys::rules::bodyLabel))
        .readonly(readonly)
        .appearance(false)
        .h(gpui::relative(1.))
}

/// Untrusted skill files cannot trigger file, data URL or network requests
/// when rendered. Only a click on an ordinary web link can leave the app.
fn safe_markdown(view: TextView) -> TextView {
    view.selectable(true)
        .stream_fade(false)
        .image_source(|_| gpui::ImageSource::Custom(Arc::new(|_, _| None)))
        .link(|link, _| {
            (link.url.starts_with("https://") || link.url.starts_with("http://"))
                .then(|| link.clone())
        })
}

/// One parsed document per reader. Keep TextView::markdown's backing state
/// alive even when another tab replaces the element in the layout.
#[derive(Default)]
pub struct DocumentReader {
    preview: Option<(u64, Entity<TextViewState>)>,
    source: Option<(u64, Entity<EditorState>)>,
}

fn retain_document<'a, T: 'static>(
    cache: &'a mut Option<(u64, Entity<T>)>,
    text: &str,
    create: impl FnOnce() -> Entity<T>,
) -> &'a Entity<T> {
    let mut hash = DefaultHasher::new();
    text.hash(&mut hash);
    let key = hash.finish();
    if cache.as_ref().is_some_and(|(previous, _)| *previous != key) {
        *cache = None;
    }
    &cache.get_or_insert_with(|| (key, create())).1
}

/// Use a content-derived id for the library's retained parse state. Streamed
/// chunks keep a stable id so TextView can append to its current document.
pub fn explanation_markdown(text: &str, streaming: bool) -> impl IntoElement {
    let mut hash = DefaultHasher::new();
    if !streaming {
        text.hash(&mut hash);
    }
    safe_markdown(TextView::markdown(
        ("explanation", hash.finish() as usize),
        text.to_owned(),
    ))
    .scrollable(true)
    .size_full()
}

impl DocumentReader {
    pub fn preview(&mut self, text: &str, cx: &mut App) -> impl IntoElement {
        let state = retain_document(&mut self.preview, text, || {
            cx.new(|cx| TextViewState::markdown(text, cx))
        });
        safe_markdown(TextView::new(state))
            .scrollable(true)
            .size_full()
    }

    pub fn source(&mut self, text: &str, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // The Markdown grammar injects YAML for --- metadata blocks.
        let editor = retain_document(&mut self.source, text, || {
            cx.new(|cx| {
                EditorState::new(window, cx)
                    .language("markdown")
                    .line_number(true)
                    .default_value(text.to_owned())
            })
        });
        Editor::new(editor)
            .aria_label(crate::i18n::t(crate::i18n::keys::detail::rawSource))
            .readonly(true)
            .appearance(false)
            .h(gpui::relative(1.))
    }
}

#[cfg(test)]
mod tests {
    use gpui_component::{
        highlighter::{HighlightTheme, SyntaxHighlighter},
        Rope,
    };

    #[test]
    fn skill_source_highlights_markdown_and_yaml() {
        for (language, source) in [
            ("markdown", "# Heading\n\nUse **bold**."),
            ("yaml", "name: demo\nenabled: true\n"),
        ] {
            let mut syntax = SyntaxHighlighter::new(language);
            syntax.update(None, &Rope::from(source), None);
            let styles = syntax.styles(&(0..source.len()), &*HighlightTheme::default_dark());
            assert!(
                styles.iter().any(|(_, style)| style.color.is_some()),
                "{language}"
            );
        }
    }
}
