//! What the two skill detail modals look like: the merged header, the reader
//! beside its inspector, and the cards in there.
use super::*;
use crate::{
    i18n::t_with,
    ui::{Badge, KubaiIcon},
    views::skill_document::SkillDocument,
};
use gpui::Stateful;
use serde_json::Value;

pub(super) struct FrontmatterDedup<'a> {
    pub title: &'a str,
    pub subtitle: Option<&'a str>,
    pub shown_tags: &'a [String],
}

pub(super) fn border(cx: &App) -> Tint {
    let tokens = theme::tokens(cx);
    tokens.surface_hairline(tokens.dialog_ground())
}

/// Whether the inspector has a column of its own, else it is a tab.
pub(super) fn split(window: &Window) -> bool {
    clamp_dialog_size(
        window.viewport_size(),
        size::DETAIL_DIALOG_W,
        Some(size::DETAIL_DIALOG_H),
    )
    .width
        >= size::DETAIL_SPLIT
}

pub(super) fn section(title: SharedString, icon: KubaiIcon, border: Tint, cx: &App) -> Div {
    let tokens = theme::tokens(cx);
    div()
        .flex()
        .flex_col()
        .gap(spacing::SM)
        .p(spacing::LG)
        .bg(tokens.modal_card_surface())
        .border_1()
        .border_color(border)
        .rounded(radius::CARD)
        .flex_shrink_0()
        .child(
            div()
                .flex()
                .items_center()
                .gap(spacing::SM)
                .child(Icon::new(icon).size(size::ICON).text_color(tokens.muted))
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .text_role(TextRole::Title)
                        .child(title),
                ),
        )
}

pub(super) fn aside() -> Stateful<Div> {
    div()
        .id("detail-inspector")
        .debug_selector(|| "detail-inspector".into())
        .flex()
        .flex_col()
        .gap(spacing::LG)
        .size_full()
        .min_h_0()
        .overflow_y_scroll()
}

pub(super) fn columns(
    tabs: Segmented,
    reader: Div,
    aside: Option<AnyElement>,
    framed_reader: bool,
    border: Tint,
    cx: &App,
) -> Div {
    let reader_slot = if framed_reader {
        crate::ui::modal_reader_card("detail-reader-card", border, cx)
            .child(reader.flex_1().min_h_0().w_full())
    } else {
        // Folded Metadata tab lets inspector sections sit directly on the modal
        // glass surface without double-stacking `modal_card_surface`.
        reader.flex_1().min_h_0().w_full().overflow_hidden()
    };
    let left = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .h_full()
        .min_h_0()
        .gap(spacing::SM)
        .child(
            div()
                .flex_shrink_0()
                .debug_selector(|| "skill-tabs".into())
                .child(tabs),
        )
        .child(reader_slot);
    div()
        .flex()
        .flex_row()
        .gap(spacing::LG)
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_hidden()
        .child(left)
        .children(aside.map(|aside| {
            div()
                .w(size::DETAIL_ASIDE)
                .flex_shrink_0()
                .h_full()
                .min_h_0()
                .overflow_hidden()
                .child(aside)
        }))
}

/// Filter out frontmatter entries that duplicate values already rendered in
/// the modal header or Metadata card, subtracting only matching tag names.
pub(super) fn filter_frontmatter_fields(
    document: &SkillDocument,
    dedup: &FrontmatterDedup<'_>,
) -> Vec<(String, Value)> {
    let title_trimmed = dedup.title.trim();
    let subtitle_trimmed = dedup.subtitle.map(str::trim).filter(|s| !s.is_empty());
    let desc_matches = subtitle_trimmed.is_some()
        && document
            .fields
            .get("description")
            .and_then(Value::as_str)
            .map(str::trim)
            == subtitle_trimmed;
    let desc_source = desc_matches
        .then_some(document.description_source.as_deref())
        .flatten();
    let shown_tags: Vec<&str> = dedup
        .shown_tags
        .iter()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .collect();

    let mut out = Vec::new();
    for (key, value) in &document.fields {
        if key == "name" && value.as_str().map(str::trim) == Some(title_trimmed) {
            continue;
        }
        if desc_matches && (key == "description" || desc_source == Some(key.as_str())) {
            continue;
        }
        if key == "tags" && !shown_tags.is_empty() {
            match value {
                Value::Array(items) => {
                    let remaining: Vec<Value> = items
                        .iter()
                        .filter(|item| {
                            item.as_str()
                                .map(str::trim)
                                .is_none_or(|tag| !shown_tags.contains(&tag))
                        })
                        .cloned()
                        .collect();
                    if remaining.is_empty() {
                        continue;
                    }
                    out.push((key.clone(), Value::Array(remaining)));
                    continue;
                }
                Value::String(tag) if shown_tags.contains(&tag.trim()) => continue,
                _ => {}
            }
        }
        out.push((key.clone(), value.clone()));
    }
    out
}

fn badge_label(item: &Value) -> String {
    match item {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Null => "null".to_owned(),
        Value::Array(_) | Value::Object(_) => serde_norway::to_string(item)
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
    }
}

fn render_field(name: String, value: Value, cx: &App) -> Div {
    let field_tag = format!("frontmatter-field-{name}");
    let body = match value {
        Value::Array(items) => div()
            .flex()
            .flex_wrap()
            .gap(spacing::XS)
            .children(items.into_iter().map(|item| {
                let label = badge_label(&item);
                let badge_tag = format!("frontmatter-badge-{label}");
                div()
                    .debug_selector(move || badge_tag.clone())
                    .child(Badge::new(label))
            }))
            .into_any_element(),
        Value::Object(_) => {
            let text = serde_norway::to_string(&value)
                .unwrap_or_default()
                .trim()
                .to_owned();
            div()
                .text_role(TextRole::Code)
                .child(text)
                .into_any_element()
        }
        Value::String(text) => div()
            .text_role(TextRole::Body)
            .child(text)
            .into_any_element(),
        other => div()
            .text_role(TextRole::Body)
            .child(badge_label(&other))
            .into_any_element(),
    };
    div()
        .debug_selector(move || field_tag.clone())
        .flex()
        .flex_col()
        .gap(spacing::XS)
        .child(
            div()
                .text_role(TextRole::Meta)
                .text_color(theme::tokens(cx).muted)
                .child(name),
        )
        .child(body)
}

/// The parsed header of SKILL.md, collapsed by default and hidden when empty
/// after value-based deduplication. Malformed YAML stays visible for inspection.
pub(super) fn frontmatter(
    document: &SkillDocument,
    dedup: &FrontmatterDedup<'_>,
    open: bool,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
    border: Tint,
    cx: &App,
) -> Option<Div> {
    if document.yaml.is_empty() {
        return None;
    }
    let filtered = if document.malformed {
        Vec::new()
    } else {
        filter_frontmatter_fields(document, dedup)
    };
    if !document.malformed && filtered.is_empty() {
        return None;
    }
    let aria = t(if open {
        strings::collapseFrontmatter
    } else {
        strings::expandFrontmatter
    });
    let count_label = (!document.malformed).then(|| {
        t_with(
            strings::frontmatterItems,
            &[("count", &filtered.len().to_string())],
        )
    });
    let toggle = Button::new("frontmatter-toggle", aria.clone())
        .ghost()
        .expanded(open)
        .accessible_name(aria)
        .icon(if open {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        })
        .on_click(move |_, window, cx| on_toggle(window, cx));
    let mut card = section(t(strings::frontmatter), KubaiIcon::FileText, border, cx)
        .debug_selector(|| "skill-frontmatter".into())
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(spacing::SM)
                .children(count_label.map(|count| {
                    div()
                        .id("frontmatter-count")
                        .role(gpui::Role::Status)
                        .aria_label(count.clone())
                        .text_role(TextRole::Meta)
                        .text_color(theme::tokens(cx).muted)
                        .child(count)
                }))
                .child(
                    div()
                        .debug_selector(|| "frontmatter-toggle".into())
                        .child(toggle),
                ),
        );
    if !open {
        return Some(card);
    }
    if document.malformed {
        card = card.child(
            div()
                .debug_selector(|| "frontmatter-body".into())
                .flex()
                .flex_col()
                .gap(spacing::XS)
                .child(t(strings::frontmatterRawFallback))
                .child(div().text_role(TextRole::Code).child(document.yaml.clone())),
        );
        return Some(card);
    }
    card = card.child(
        div()
            .debug_selector(|| "frontmatter-body".into())
            .flex()
            .flex_col()
            .gap(spacing::SM)
            .children(filtered.into_iter().map(|(k, v)| render_field(k, v, cx))),
    );
    Some(card)
}

pub(super) fn modal(
    title: SharedString,
    subtitle: Option<SharedString>,
    actions: Vec<AnyElement>,
    body: impl IntoElement,
    window: &Window,
    cx: &App,
) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .min_h_0()
        .overflow_hidden()
        .child(header(title, subtitle, actions, window, cx))
        .child(
            div()
                .debug_selector(|| "detail-modal-content".into())
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_hidden()
                .px(spacing::XL)
                .py(spacing::LG)
                .child(body),
        )
}

/// The merged header: title, one line of text, actions and the close button.
fn header(
    title: SharedString,
    subtitle: Option<SharedString>,
    actions: Vec<AnyElement>,
    window: &Window,
    cx: &App,
) -> Div {
    let tokens = theme::tokens(cx);
    let title_el = with_tooltip(
        "detail-modal-title",
        title.clone(),
        div()
            .debug_selector(|| "detail-modal-title".into())
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_role(TextRole::Title)
            .text_color(tokens.ink)
            .child(title.clone()),
    )
    .w_full()
    .min_w_0()
    .overflow_hidden();

    let subtitle_el = subtitle.filter(|s| !s.trim().is_empty()).map(|subtitle| {
        with_tooltip(
            "detail-modal-subtitle",
            subtitle.clone(),
            div()
                .debug_selector(|| "detail-modal-subtitle".into())
                .w_full()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_role(TextRole::Meta)
                .text_color(tokens.muted)
                .child(subtitle.clone()),
        )
        .w_full()
        .min_w_0()
        .overflow_hidden()
    });

    let heading = div()
        .id("detail-modal-heading")
        .role(Role::Heading)
        .aria_label(title)
        .flex()
        .flex_col()
        .justify_center()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .child(title_el)
        .children(subtitle_el);

    let right = div()
        .debug_selector(|| "detail-modal-actions".into())
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(spacing::SM)
        .children(actions)
        .child(dialog_close_button(DRAWER, window, cx));

    div()
        .debug_selector(|| "detail-modal-header".into())
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(spacing::MD)
        .min_h(size::DIALOG_HEADER_H)
        .flex_shrink_0()
        .pl(spacing::XL)
        .pr(spacing::MD)
        .py(spacing::XS)
        .border_b_1()
        .border_color(tokens.divider)
        .child(heading)
        .child(right)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{badge_label, filter_frontmatter_fields, FrontmatterDedup};
    use crate::views::skill_document::SkillDocument;

    #[test]
    fn frontmatter_dedup_matches_displayed_values_and_subtracts_only_shown_tags() {
        let doc = SkillDocument::parse(
            "---\nname: Viewer\ndescription_zh: 中文摘要\ntags:\n  - ops\n  - extra\nallowed-tools:\n  - Read\n  - Grep\ncategory: review\n---\n# Body"
                .to_owned(),
        );
        let shown = vec!["ops".to_owned()];
        let dedup = FrontmatterDedup {
            title: " Viewer ",
            subtitle: Some("中文摘要"),
            shown_tags: &shown,
        };
        let fields = filter_frontmatter_fields(&doc, &dedup);
        let keys: Vec<&str> = fields.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["tags", "allowed-tools", "category"]);
        assert_eq!(fields[0].1, json!(["extra"]));
        assert_eq!(fields[1].1, json!(["Read", "Grep"]));

        // When subtitle differs or is missing, description and its fallback source stay.
        let different = FrontmatterDedup {
            title: "Other Title",
            subtitle: None,
            shown_tags: &[],
        };
        let all_keys: Vec<String> = filter_frontmatter_fields(&doc, &different)
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        assert!(all_keys.contains(&"name".to_owned()));
        assert!(all_keys.contains(&"description".to_owned()));
        assert!(all_keys.contains(&"description_zh".to_owned()));
        assert!(all_keys.contains(&"tags".to_owned()));

        // Only duplicate name/description yields empty result -> card hides.
        let dup_only =
            SkillDocument::parse("---\nname: own\ndescription: about own\n---\n# Body".to_owned());
        assert!(filter_frontmatter_fields(
            &dup_only,
            &FrontmatterDedup {
                title: "own",
                subtitle: Some("about own"),
                shown_tags: &[],
            }
        )
        .is_empty());

        // Nested array object renders as compact single-line serde_norway summary without YAML "- ".
        assert_eq!(badge_label(&json!({"name": "bun"})), "name: bun");
    }
}
