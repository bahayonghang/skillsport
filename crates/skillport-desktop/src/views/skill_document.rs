//! Presentation of the SKILL.md header and body (1.x lib/frontmatter.ts).

use serde_json::{Map, Value};
use skillport_core::services::scanner::extract_frontmatter_block;

#[derive(Debug)]
pub struct SkillDocument {
    pub raw: String,
    pub markdown: String,
    pub yaml: String,
    pub fields: Map<String, Value>,
    /// Fallback key (`description_zh` / `description_en`) promoted into `description`, if any.
    pub description_source: Option<String>,
    pub malformed: bool,
}

impl SkillDocument {
    pub fn parse(raw: String) -> Self {
        let normalized = raw
            .trim_start_matches(['\u{feff}', '\u{200b}', '\u{200c}', '\u{200d}', '\u{2060}'])
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        let Some(yaml) = extract_frontmatter_block(&normalized) else {
            return Self {
                raw,
                markdown: normalized,
                yaml: String::new(),
                fields: Map::new(),
                description_source: None,
                malformed: false,
            };
        };
        // The scanner returns the slice between the fences, including the final newline.
        let after_open = normalized.trim_start().split_once('\n').unwrap().1;
        let markdown = after_open[yaml.len()..]
            .split_once('\n')
            .map(|(_, body)| body.trim_start())
            .unwrap_or_default()
            .to_owned();
        let parsed = serde_norway::from_str::<Map<String, Value>>(yaml);
        let malformed = parsed.is_err();
        let mut fields = parsed.unwrap_or_else(|_| summary_lines(yaml));
        for value in fields.values_mut() {
            if let Value::String(text) = value {
                text.truncate(text.trim_end().len());
            }
        }
        let mut description_source = None;
        if fields
            .get("description")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            if let Some((source_key, description)) = ["description_zh", "description_en"]
                .into_iter()
                .filter_map(|key| {
                    fields
                        .get(key)
                        .and_then(Value::as_str)
                        .filter(|text| !text.is_empty())
                        .map(|text| (key, text.to_owned()))
                })
                .next()
            {
                fields.insert("description".into(), Value::String(description));
                description_source = Some(source_key.to_owned());
            }
        }
        Self {
            raw,
            markdown,
            yaml: yaml.to_owned(),
            fields,
            description_source,
            malformed,
        }
    }
}

// Broken YAML is still readable. Recover only top-level display fields and
// preserve the untouched header for inspection.
fn summary_lines(yaml: &str) -> Map<String, Value> {
    yaml.lines()
        .filter_map(|line| {
            let (key, value) = line.split_once(':')?;
            if !matches!(
                key,
                "name" | "version" | "description" | "description_zh" | "description_en"
            ) {
                return None;
            }
            let value = value.trim().trim_matches(['"', '\'']);
            (!value.is_empty()).then(|| (key.to_owned(), Value::String(value.to_owned())))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn skill_document_recovers_a_localized_summary_before_malformed_metadata() {
        let parsed = super::SkillDocument::parse(
            "---\nname: viewer\ndescription_zh: \"中\"文\"摘要\"\nmetadata: [bad\n---\n# Intro"
                .to_owned(),
        );
        assert_eq!(parsed.markdown, "# Intro");
        assert_eq!(parsed.fields["name"], "viewer");
        assert_eq!(parsed.fields["description"], "中\"文\"摘要");
        assert_eq!(parsed.description_source.as_deref(), Some("description_zh"));
        assert!(parsed.yaml.contains("[bad"));
    }

    #[test]
    fn skill_document_tracks_description_source_only_on_fallback() {
        let explicit = super::SkillDocument::parse(
            "---\nname: a\ndescription: explicit\ndescription_zh: zh\n---\n# A".to_owned(),
        );
        assert_eq!(explicit.description_source, None);

        let fallback_en = super::SkillDocument::parse(
            "---\nname: b\ndescription_en: english summary\n---\n# B".to_owned(),
        );
        assert_eq!(fallback_en.fields["description"], "english summary");
        assert_eq!(
            fallback_en.description_source.as_deref(),
            Some("description_en")
        );
    }

    #[test]
    fn skill_document_separates_the_yaml_without_changing_source() {
        let input = "\u{feff}\u{200b}---\r\nname: viewer\r\ndescription: >\r\n  first\r\n  next\r\ntools:\r\n  - name: bun\r\nenabled: false\r\n---\r\n\r\n# Hi\r\n";
        let parsed = super::SkillDocument::parse(input.to_owned());
        assert_eq!(parsed.raw, input);
        assert_eq!(parsed.markdown, "# Hi\n");
        assert_eq!(parsed.fields["description"], "first next");
        assert_eq!(parsed.fields["tools"][0]["name"], "bun");
        assert_eq!(parsed.fields["enabled"], false);
    }
}
