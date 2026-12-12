//! Skill Markdown and source presentation.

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
