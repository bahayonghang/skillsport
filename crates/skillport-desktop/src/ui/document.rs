//! Markdown presentation and editing for skills and rules.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
    time::Duration,
};

use gpui::{
    div, App, AppContext as _, ClipboardItem, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, RenderOnce, Styled as _, Task, Window,
};
use gpui_base::{text::CodeBlock, MarkdownExtensions, TextView, TextViewMotion, TextViewState};
pub use gpui_component::input::EditorState;
use gpui_component::input::Editor;

use crate::{
    i18n::{keys::detail as strings, t, Key},
    theme::{
        self,
        tokens::{size, spacing, MarkdownAlertTone, Tokens},
        typography::{TextRole, TypographyExt as _},
    },
    ui::{Icon, IconButton, KubaiIcon},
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

fn is_allowed_link(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

fn alert_meta(tone: MarkdownAlertTone) -> (KubaiIcon, Key) {
    match tone {
        MarkdownAlertTone::Info => (KubaiIcon::Info, strings::alertNote),
        MarkdownAlertTone::Accent => (KubaiIcon::Lightbulb, strings::alertTip),
        MarkdownAlertTone::Warning => (KubaiIcon::TriangleAlert, strings::alertWarning),
        MarkdownAlertTone::Danger => (KubaiIcon::OctagonAlert, strings::alertCaution),
        MarkdownAlertTone::Secondary => (KubaiIcon::CircleAlert, strings::alertImportant),
    }
}

fn markdown_extensions() -> MarkdownExtensions {
    theme::markdown::extensions(|tone, tokens: &Tokens, _, _| {
        let (icon, label_key) = alert_meta(tone);
        let fg = theme::markdown::alert_text(tone, tokens);
        div()
            .debug_selector(move || format!("md-alert-{}", tone_slug(tone)))
            .flex()
            .items_center()
            .gap(spacing::SM)
            .text_role(TextRole::Meta)
            .semibold()
            .text_color(fg)
            .child(Icon::new(icon).size(size::ICON).text_color(fg))
            .child(t(label_key))
    })
}

fn tone_slug(tone: MarkdownAlertTone) -> &'static str {
    match tone {
        MarkdownAlertTone::Info => "note",
        MarkdownAlertTone::Accent => "tip",
        MarkdownAlertTone::Warning => "warning",
        MarkdownAlertTone::Danger => "caution",
        MarkdownAlertTone::Secondary => "important",
    }
}

/// Per-code-block copy feedback state. Uses one single-shot timer triggered
/// only on click so idle windows stay at zero recurring frames.
#[derive(Default)]
struct CodeCopyState {
    copied: bool,
    _reset: Option<Task<()>>,
}

impl CodeCopyState {
    fn copy(&mut self, code: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(code));
        self.copied = true;
        self._reset = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(2))
                .await;
            let _ = this.update(cx, |state, cx| {
                state.copied = false;
                state._reset = None;
                cx.notify();
            });
        }));
        cx.notify();
    }
}

fn code_hash(block: &CodeBlock) -> u64 {
    let mut hash = DefaultHasher::new();
    block.lang().hash(&mut hash);
    block.code().hash(&mut hash);
    hash.finish()
}

fn code_block_copy_action(block: &CodeBlock, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let key = code_hash(block);
    let code = block.code().to_string();
    let state = window.use_keyed_state(("md-code-copy", key), cx, |_, _| CodeCopyState::default());
    let copied = state.read(cx).copied;
    let (icon, label) = if copied {
        (KubaiIcon::Check, t(strings::copiedCode))
    } else {
        (KubaiIcon::Copy, t(strings::copyCode))
    };
    let state_for_click = state.clone();
    div()
        .debug_selector(move || {
            if copied {
                "md-code-copied".into()
            } else {
                "md-code-copy".into()
            }
        })
        .child(
            IconButton::new(("md-code-copy-btn", key), icon, label).on_click(
                move |_, _, cx| {
                    let text = code.clone();
                    state_for_click.update(cx, |state, cx| state.copy(text, cx));
                },
            ),
        )
}

/// Untrusted skill files cannot trigger file, data URL or network requests
/// when rendered. Only a click on an ordinary web link can leave the app.
fn safe_markdown(view: TextView, cx: &App) -> TextView {
    let tokens = theme::tokens(cx);
    view.text_role(TextRole::Prose)
        .style(theme::markdown::style(&tokens))
        .markdown_extensions(markdown_extensions())
        .selectable(true)
        .motion(TextViewMotion::default())
        .image_source(|_| gpui::ImageSource::Custom(Arc::new(|_, _| None)))
        .link(|link, _| is_allowed_link(&link.url).then(|| link.clone()))
        .code_block_actions(code_block_copy_action)
}

/// One parsed document per reader. Keep `TextViewState` alive even when another
/// tab replaces the element in the layout.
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

#[derive(IntoElement)]
struct ExplanationMarkdown {
    text: String,
    streaming: bool,
}

impl RenderOnce for ExplanationMarkdown {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut hash = DefaultHasher::new();
        if !self.streaming {
            self.text.hash(&mut hash);
        }
        safe_markdown(
            TextView::markdown(("explanation", hash.finish() as usize), self.text),
            cx,
        )
        .scrollable(true)
        .size_full()
    }
}

/// Use a content-derived id for the library's retained parse state. Streamed
/// chunks keep a stable id so TextView can append to its current document.
pub fn explanation_markdown(text: &str, streaming: bool) -> impl IntoElement {
    ExplanationMarkdown {
        text: text.to_owned(),
        streaming,
    }
}

impl DocumentReader {
    pub fn preview(&mut self, text: &str, cx: &mut App) -> impl IntoElement {
        let state = retain_document(&mut self.preview, text, || {
            cx.new(|cx| TextViewState::markdown(text, cx))
        });
        safe_markdown(TextView::new(state), cx)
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
    use std::time::Duration;

    use gpui::{
        px, size, AppContext as _, Context, IntoElement, Modifiers, ParentElement as _, Render,
        Styled as _, TestAppContext, Window,
    };
    use gpui_base::TextViewDefaults;
    use gpui_component::{
        highlighter::{HighlightTheme, SyntaxHighlighter},
        Rope,
    };

    use super::{is_allowed_link, DocumentReader};
    use crate::{
        platform::material::Backdrop,
        theme::{self, tokens::Mode},
        ui,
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

    #[test]
    fn markdown_link_filter_allows_only_http_and_https() {
        assert!(is_allowed_link("https://example.com"));
        assert!(is_allowed_link("http://example.com/docs"));
        for blocked in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "data:text/html,hi",
            "custom://open",
            "/relative/path",
        ] {
            assert!(!is_allowed_link(blocked), "{blocked} must be blocked");
        }
    }

    struct PreviewHost {
        reader: DocumentReader,
        text: &'static str,
    }

    impl Render for PreviewHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            gpui::div()
                .size_full()
                .child(self.reader.preview(self.text, cx))
        }
    }

    #[gpui::test]
    fn preview_renders_alerts_syntax_highlighting_and_copy_button(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::init(Backdrop::Mica, Mode::Dark, cx);
            ui::init(cx);
        });
        let sample = "\
# Title

## Section

> [!NOTE]
> note body

> [!TIP]
> tip body

> [!WARNING]
> warning body

> [!CAUTION]
> caution body

> [!IMPORTANT]
> important body

| Col A | Col B | Col C | Col D |
| --- | --- | --- | --- |
| `inline` | two | three | four |

```rust
fn hello() -> usize { 42 }
```

![blocked](https://example.com/banner.png)
";
        let (_, cx) = cx.add_window_view(|window, cx| {
            let host = cx.new(|_| PreviewHost {
                reader: DocumentReader::default(),
                text: sample,
            });
            gpui_base::Root::new(host, window, cx)
        });
        cx.simulate_resize(size(px(900.), px(1200.)));
        cx.update(|w, cx| w.draw(cx).clear(cx));
        cx.run_until_parked();
        cx.update(|w, cx| w.draw(cx).clear(cx));

        // TextViewDefaults highlighter installed by gpui_kit stays active
        // (we do not override `.code_block_highlighter`), and installed
        // tree-sitter grammars (markdown, yaml) highlight fenced blocks.
        let has_default_highlighter =
            cx.update(|_, cx| TextViewDefaults::global(cx).has_code_block_highlighter());
        assert!(
            has_default_highlighter,
            "tree-sitter code highlighting must remain active"
        );
        for (lang, code) in [
            ("yaml", "name: demo\nenabled: true\n"),
            ("markdown", "# Heading\n\nUse **bold**."),
        ] {
            let mut syntax = SyntaxHighlighter::new(lang);
            syntax.update(None, &Rope::from(code), None);
            assert!(
                syntax
                    .styles(&(0..code.len()), &*HighlightTheme::default_dark())
                    .iter()
                    .any(|(_, s)| s.color.is_some()),
                "{lang} fenced code block must produce colour highlight runs"
            );
        }

        for slug in [
            "md-alert-note",
            "md-alert-tip",
            "md-alert-warning",
            "md-alert-caution",
            "md-alert-important",
        ] {
            assert!(
                cx.debug_bounds(slug).is_some(),
                "expected GitHub Alert {slug} to render"
            );
        }

        // Click copy action button -> clipboard contains code and state toggles to copied.
        let copy_bounds = cx
            .debug_bounds("md-code-copy")
            .expect("code block copy button should render");
        cx.simulate_click(copy_bounds.center(), Modifiers::default());
        cx.run_until_parked();
        cx.update(|w, cx| w.draw(cx).clear(cx));

        let clipboard = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(
            clipboard.as_deref().map(str::trim),
            Some("fn hello() -> usize { 42 }")
        );
        assert!(
            cx.debug_bounds("md-code-copied").is_some(),
            "copy button should switch to copied state"
        );

        // Single-shot timer resets state back to copy after 2s without polling.
        cx.executor().advance_clock(Duration::from_secs(3));
        cx.run_until_parked();
        cx.update(|w, cx| w.draw(cx).clear(cx));
        assert!(
            cx.debug_bounds("md-code-copy").is_some(),
            "copy button should reset after transient feedback"
        );
    }
}
