//! Style guard (spec §9 layer 3; `DESIGN.md` "Do's and Don'ts").
//!
//! Scans the production sources of `src/` (comments, `tests.rs` files and
//! `#[cfg(test)]` items excluded) and fails on:
//!
//! | rule | banned | allowed in |
//! | --- | --- | --- |
//! | `color-literal` | `rgb(`, `rgba(`, `hsla(`, `Rgba {`, `Hsla {`, GPUI named colours, `0xRRGGBB[AA]`, `"#RRGGBB"` | `src/theme/tokens.rs` |
//! | `text-size` | `text_size(`, `text_xs()` … `text_3xl()` | `src/theme/typography.rs` |
//! | `font-family` | `.font_family(`, string literals naming a font family | `src/theme/typography.rs` |
//! | `font-weight-medium` | `FontWeight::MEDIUM`, `FontWeight(500` | nowhere |
//! | `window-appearance` | direct OS appearance subscriptions | `src/models/appearance` |
//! | `library-import` | `gpui_component`, `gpui_base`, `gpui_kit::component`, `gpui_kit::base` | `src/ui/`, `src/theme/` |
//! | `library-menu` | `.dropdown_menu(`, `.context_menu(` (shadowed `PopupMenu`) | nowhere |
//! | `tooltip-new` | `Tooltip::new(` | `src/ui/tooltip.rs` (the flat-tooltip helper) |
//! | `library-tooltip` | `.tooltip(` | `src/ui/` |
//! | `tooltip-string` | `.tooltip("…")` (`Button::tooltip` string form, shadowed) | nowhere |
//! | `px-literal` | `px(<number>` / `rems(<number>` | `src/theme/` |
//! | `scale-helper` | numeric Tailwind helpers (`p_2()`, `gap_4()`, `w_8()`, `rounded_md()` …; `_0` resets allowed) | `src/theme/` |
//! | `outer-shadow` | `.shadow_sm()`..`.shadow_2xl()`, non-ring `.shadow(...)`, non-inset `BoxShadow` | nowhere |
//! | `cursor-pointer` | `.cursor_pointer()`, `CursorStyle::PointingHand` | `src/ui/external_link.rs` |
//!
//! To allow a new exception add an [`ALLOW`] entry with the file, the rule
//! and the reason; an entry that no longer matches anything fails the guard.

use std::path::{Path, PathBuf};

/// Per-file exceptions: (path relative to the crate, rule id, reason).
const ALLOW: &[(&str, &str, &str)] = &[];

struct Rule {
    id: &'static str,
    /// Path prefixes where the rule does not apply.
    allowed: &'static [&'static str],
    help: &'static str,
}

const RULES: &[Rule] = &[
    Rule {
        id: "color-literal",
        allowed: &["src/theme/tokens.rs"],
        help: "use a `theme::tokens` role (Tint)",
    },
    Rule {
        id: "text-size",
        allowed: &["src/theme/typography.rs"],
        help: "use `.text_role(TextRole::…)`",
    },
    Rule {
        id: "font-family",
        allowed: &["src/theme/typography.rs"],
        help: "families come from `typography::FONT_CHAINS` via `text_role`",
    },
    Rule {
        id: "font-weight-medium",
        allowed: &[],
        help: "Windows uses 400 / 600 only (`typography::REGULAR` / `SEMIBOLD`)",
    },
    Rule {
        id: "window-appearance",
        allowed: &["src/models/appearance.rs", "src/models/appearance/"],
        help: "let AppearanceModel resolve OS changes against the saved theme before rendering",
    },
    Rule {
        id: "library-import",
        allowed: &["src/ui/", "src/theme/"],
        help: "build from `crate::ui` (the component layer wraps gpui-component)",
    },
    Rule {
        id: "library-menu",
        allowed: &[],
        help: "use `ui::Menu` / `ui::Select` (PopupMenu hard-codes a shadow)",
    },
    Rule {
        id: "tooltip-new",
        allowed: &["src/ui/tooltip.rs"],
        help: "use `ui::flat_tooltip` / `ui::with_tooltip`",
    },
    Rule {
        id: "library-tooltip",
        allowed: &["src/ui/"],
        help: "use `ui::with_tooltip` (Button::tooltip keeps a shadow)",
    },
    Rule {
        id: "tooltip-string",
        allowed: &[],
        help: "use `ui::IconButton` / `ui::with_tooltip` (the string tooltip keeps a shadow)",
    },
    Rule {
        id: "px-literal",
        allowed: &["src/theme/"],
        help: "use `tokens::radius` / `tokens::spacing` / `tokens::size`",
    },
    Rule {
        id: "scale-helper",
        allowed: &["src/theme/"],
        help: "use `tokens::radius` / `tokens::spacing` / `tokens::size`",
    },
    Rule {
        id: "outer-shadow",
        allowed: &[],
        help: "use `.shadow_none()` or inset `ui::ring(...)`",
    },
    Rule {
        id: "cursor-pointer",
        allowed: &["src/ui/external_link.rs"],
        help:
            "only `ui::ExternalLink` (`src/ui/external_link.rs`) may use `.cursor_pointer()` (DA15)",
    },
];

const NAMED_COLORS: &[&str] = &[
    "white(",
    "black(",
    "red(",
    "green(",
    "blue(",
    "yellow(",
    "transparent_black(",
    "transparent_white(",
    "opaque_grey(",
];

const FONT_NAMES: &[&str] = &[
    "segoe",
    "yahei",
    "cascadia",
    "consolas",
    "yu gothic",
    "meiryo",
    "sf pro",
    "sf mono",
    "pingfang",
    "menlo",
    "monaco",
    "helvetica",
    "arial",
    "noto sans",
    "jetbrains mono",
    "geist",
    "dejavu",
    "simsun",
    "simhei",
    "courier",
    ".systemuifont",
];

const SCALE_PREFIXES: &[&str] = &[
    "p", "px", "py", "pt", "pb", "pl", "pr", "ps", "pe", "m", "mx", "my", "mt", "mb", "ml", "mr",
    "ms", "me", "gap", "gap_x", "gap_y", "w", "h", "size", "min_w", "min_h", "max_w", "max_h",
    "top", "bottom", "left", "right", "inset",
];

// ---------------------------------------------------------------- lexing --

/// Source with comments removed and string / char contents blanked (line
/// structure kept), plus the string literals with their 1-based line.
struct Lexed {
    code: Vec<String>,
    strings: Vec<(usize, String)>,
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn lex(source: &str) -> Lexed {
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len());
    let mut strings = Vec::new();
    let mut line = 1;
    let mut i = 0;
    let blank = |c: char| if c == '\n' { '\n' } else { ' ' };
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && next == Some('*') {
            let mut depth = 0;
            while i < chars.len() {
                if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                    depth += 1;
                    i += 2;
                } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    if chars[i] == '\n' {
                        line += 1;
                    }
                    out.push(blank(chars[i]));
                    i += 1;
                }
            }
            continue;
        }
        // Raw strings: r"..", r#".."#, br"..".
        let prev_ident = i > 0
            && is_ident(chars[i - 1])
            && !(chars[i - 1] == 'b' && (i < 2 || !is_ident(chars[i - 2])));
        if c == 'r' && !prev_ident {
            let mut j = i + 1;
            while chars.get(j) == Some(&'#') {
                j += 1;
            }
            if chars.get(j) == Some(&'"') {
                let hashes = j - i - 1;
                out.push('r');
                out.push_str(&"#".repeat(hashes));
                out.push('"');
                let start_line = line;
                let mut content = String::new();
                i = j + 1;
                while i < chars.len() {
                    if chars[i] == '"' && (0..hashes).all(|k| chars.get(i + 1 + k) == Some(&'#')) {
                        break;
                    }
                    if chars[i] == '\n' {
                        line += 1;
                    }
                    content.push(chars[i]);
                    out.push(blank(chars[i]));
                    i += 1;
                }
                out.push('"');
                out.push_str(&"#".repeat(hashes));
                i += 1 + hashes;
                strings.push((start_line, content));
                continue;
            }
        }
        if c == '"' {
            out.push('"');
            let start_line = line;
            let mut content = String::new();
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    content.push(chars[i + 1]);
                    out.push(' ');
                    out.push(blank(chars[i + 1]));
                    if chars[i + 1] == '\n' {
                        line += 1;
                    }
                    i += 2;
                    continue;
                }
                if chars[i] == '\n' {
                    line += 1;
                }
                content.push(chars[i]);
                out.push(blank(chars[i]));
                i += 1;
            }
            out.push('"');
            i += 1;
            strings.push((start_line, content));
            continue;
        }
        if c == '\'' {
            // Char literal ('x', '\n', '\u{..}') or a lifetime ('a).
            if next == Some('\\') {
                out.push('\'');
                i += 1;
                while i < chars.len() && chars[i] != '\'' {
                    out.push(' ');
                    i += if chars[i] == '\\' { 2 } else { 1 };
                }
                out.push('\'');
                i += 1;
                continue;
            }
            if chars.get(i + 2) == Some(&'\'') {
                out.push_str("' '");
                i += 3;
                continue;
            }
        }
        if c == '\n' {
            line += 1;
        }
        out.push(c);
        i += 1;
    }
    Lexed {
        code: out.lines().map(str::to_string).collect(),
        strings,
    }
}

/// 0-based line indexes covered by `#[cfg(test)]` items.
fn test_only_lines(code: &[String]) -> Vec<bool> {
    let mut skip = vec![false; code.len()];
    let mut index = 0;
    while index < code.len() {
        if !code[index].contains("#[cfg(test)]") {
            index += 1;
            continue;
        }
        // Find the end of the attributed item: `;` before any `{`, or the
        // brace that closes the first `{`.
        let mut depth = 0i32;
        let mut end = index;
        'scan: for (offset, line) in code[index..].iter().enumerate() {
            let text = if offset == 0 {
                line.split_once("#[cfg(test)]").map_or("", |(_, rest)| rest)
            } else {
                line.as_str()
            };
            for c in text.chars() {
                match c {
                    ';' if depth == 0 => {
                        end = index + offset;
                        break 'scan;
                    }
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            end = index + offset;
                            break 'scan;
                        }
                    }
                    _ => {}
                }
            }
            end = index + offset;
        }
        for flag in &mut skip[index..=end] {
            *flag = true;
        }
        index = end + 1;
    }
    skip
}

// ---------------------------------------------------------------- rules --

/// `needle` occurring with no identifier character right before it.
fn has_call(line: &str, needle: &str) -> bool {
    line.match_indices(needle)
        .any(|(at, _)| line[..at].chars().next_back().is_none_or(|c| !is_ident(c)))
}

/// `path` as a whole path segment run (identifier boundary on both sides).
fn has_path(line: &str, path: &str) -> bool {
    line.match_indices(path).any(|(at, _)| {
        let before = line[..at].chars().next_back().is_none_or(|c| !is_ident(c));
        let after = line[at + path.len()..]
            .chars()
            .next()
            .is_none_or(|c| !is_ident(c));
        before && after
    })
}

fn has_hex_color_int(line: &str) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        let boundary = i == 0 || !is_ident(bytes[i - 1] as char);
        if boundary && bytes[i] == b'0' && (bytes[i + 1] == b'x' || bytes[i + 1] == b'X') {
            let digits = bytes[i + 2..]
                .iter()
                .take_while(|b| b.is_ascii_hexdigit() || **b == b'_')
                .filter(|b| **b != b'_')
                .count();
            if digits == 6 || digits == 8 {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn is_hex_color_string(content: &str) -> bool {
    content.strip_prefix('#').is_some_and(|hex| {
        matches!(hex.len(), 3 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit())
    })
}

fn names_a_font(content: &str) -> bool {
    let lower = content.to_ascii_lowercase();
    lower == "inter" || FONT_NAMES.iter().any(|name| lower.contains(name))
}

fn numeric_call(line: &str, function: &str) -> bool {
    line.match_indices(function).any(|(at, matched)| {
        let before_ok = line[..at].chars().next_back().is_none_or(|c| !is_ident(c));
        let rest = line[at + matched.len()..].trim_start();
        let rest = rest.strip_prefix('-').unwrap_or(rest);
        before_ok && rest.starts_with(|c: char| c.is_ascii_digit() || c == '.')
    })
}

/// `.name(` method calls on the line.
fn method_names(line: &str) -> impl Iterator<Item = &str> {
    line.match_indices('.').filter_map(move |(at, _)| {
        let rest = &line[at + 1..];
        let end = rest.find(|c: char| !is_ident(c))?;
        rest[end..].starts_with('(').then_some(&rest[..end])
    })
}

fn is_scale_helper(method: &str) -> bool {
    if let Some(size) = method.strip_prefix("rounded") {
        return ["_xs", "_sm", "_md", "_lg", "_xl", "_2xl", "_3xl"]
            .iter()
            .any(|suffix| size.ends_with(suffix));
    }
    SCALE_PREFIXES.iter().any(|prefix| {
        method
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_prefix('_'))
            // `_0` (e.g. `min_h_0()`) resets to zero; it is not a scale step.
            .is_some_and(|rest| {
                rest != "0"
                    && (rest.starts_with(|c: char| c.is_ascii_digit()) || rest.starts_with("neg_"))
            })
    })
}

fn is_outer_shadow_helper(method: &str) -> bool {
    matches!(
        method,
        "shadow_2xs"
            | "shadow_xs"
            | "shadow_sm"
            | "shadow_md"
            | "shadow_lg"
            | "shadow_xl"
            | "shadow_2xl"
    )
}

/// Checks whether a `.shadow(...)` call at `line[at..]` (or continuing on
/// following lines) is an outer shadow rather than an inset `ring(...)`.
fn has_non_ring_shadow_call(code: &[String], index: usize) -> bool {
    let line = &code[index];
    for (at, _) in line.match_indices(".shadow(") {
        let mut snippet = String::new();
        let mut depth = 0i32;
        let mut started = false;
        'scan: for (offset, row) in code[index..].iter().enumerate() {
            let slice = if offset == 0 {
                &row[at + ".shadow".len()..]
            } else {
                row.as_str()
            };
            for c in slice.chars() {
                snippet.push(c);
                match c {
                    '(' => {
                        depth += 1;
                        started = true;
                    }
                    ')' if started => {
                        depth -= 1;
                        if depth == 0 {
                            break 'scan;
                        }
                    }
                    _ => {}
                }
            }
            snippet.push('\n');
        }
        if !has_call(&snippet, "ring(") {
            return true;
        }
    }
    false
}

/// Checks whether a `BoxShadow { ... }` literal starting on `code[index]` omits
/// `inset: true` (making it an outer drop shadow rather than an inset focus ring).
fn has_non_inset_box_shadow(code: &[String], index: usize) -> bool {
    let line = &code[index];
    for (at, _) in line.match_indices("BoxShadow") {
        let before_ok = line[..at].chars().next_back().is_none_or(|c| !is_ident(c));
        let rest = line[at + "BoxShadow".len()..].trim_start();
        if !before_ok || !rest.starts_with('{') {
            continue;
        }
        let mut block = String::new();
        let mut depth = 0i32;
        let mut started = false;
        'scan: for (offset, row) in code[index..].iter().enumerate() {
            let slice = if offset == 0 {
                &row[at..]
            } else {
                row.as_str()
            };
            for c in slice.chars() {
                block.push(c);
                match c {
                    '{' => {
                        depth += 1;
                        started = true;
                    }
                    '}' if started => {
                        depth -= 1;
                        if depth == 0 {
                            break 'scan;
                        }
                    }
                    _ => {}
                }
            }
            block.push(' ');
        }
        let compact: String = block.chars().filter(|c| !c.is_whitespace()).collect();
        if !compact.contains("inset:true") {
            return true;
        }
    }
    false
}

fn code_rules(line: &str) -> Vec<&'static str> {
    let mut hits = Vec::new();
    let color = ["rgb(", "rgba(", "hsla("].iter().any(|f| has_call(line, f))
        || line.contains("Rgba {")
        || line.contains("Hsla {")
        || NAMED_COLORS.iter().any(|f| has_call(line, f))
        || has_hex_color_int(line);
    if color {
        hits.push("color-literal");
    }
    let sizes = [
        "text_xs",
        "text_sm",
        "text_base",
        "text_lg",
        "text_xl",
        "text_2xl",
        "text_3xl",
    ];
    if has_call(line, "text_size(") || method_names(line).any(|m| sizes.contains(&m)) {
        hits.push("text-size");
    }
    if method_names(line).any(|m| m == "font_family") {
        hits.push("font-family");
    }
    if line.contains("FontWeight::MEDIUM") || line.contains("FontWeight(500") {
        hits.push("font-weight-medium");
    }
    if method_names(line).any(|m| m == "observe_window_appearance") {
        hits.push("window-appearance");
    }
    if method_names(line).any(|m| m == "dropdown_menu" || m == "context_menu") {
        hits.push("library-menu");
    }
    if line.contains("Tooltip::new(") {
        hits.push("tooltip-new");
    }
    if method_names(line).any(|m| m == "tooltip") {
        hits.push("library-tooltip");
    }
    if line.match_indices(".tooltip(").any(|(at, needle)| {
        let arg = line[at + needle.len()..].trim_start();
        arg.starts_with('"') || arg.starts_with("r\"") || arg.starts_with("r#")
    }) {
        hits.push("tooltip-string");
    }
    let library = [
        "gpui_component",
        "gpui_base",
        "gpui_kit::component",
        "gpui_kit::base",
    ];
    if library.iter().any(|path| has_path(line, path)) {
        hits.push("library-import");
    }
    if numeric_call(line, "px(") || numeric_call(line, "rems(") {
        hits.push("px-literal");
    }
    if method_names(line).any(is_scale_helper) {
        hits.push("scale-helper");
    }
    if method_names(line).any(is_outer_shadow_helper) {
        hits.push("outer-shadow");
    }
    if method_names(line).any(|m| m == "cursor_pointer")
        || line.contains("CursorStyle::PointingHand")
    {
        hits.push("cursor-pointer");
    }
    hits
}

#[derive(Debug, Clone, PartialEq)]
struct Violation {
    path: String,
    line: usize,
    rule: &'static str,
    text: String,
}

/// All violations in one file, before path-based allowances.
fn scan(path: &str, source: &str) -> Vec<Violation> {
    let lexed = lex(source);
    let skip = test_only_lines(&lexed.code);
    let original: Vec<&str> = source.lines().collect();
    let mut found = Vec::new();
    let mut push = |line: usize, rule: &'static str| {
        found.push(Violation {
            path: path.to_string(),
            line: line + 1,
            rule,
            text: original.get(line).map_or("", |l| l.trim()).to_string(),
        });
    };
    for (index, line) in lexed.code.iter().enumerate() {
        if skip[index] {
            continue;
        }
        let mut saw_outer_shadow = false;
        for rule in code_rules(line) {
            if rule == "outer-shadow" {
                saw_outer_shadow = true;
            }
            push(index, rule);
        }
        if !saw_outer_shadow
            && (has_non_ring_shadow_call(&lexed.code, index)
                || has_non_inset_box_shadow(&lexed.code, index))
        {
            push(index, "outer-shadow");
        }
    }
    for (line, content) in &lexed.strings {
        if skip.get(line - 1).copied().unwrap_or(false) {
            continue;
        }
        if is_hex_color_string(content) {
            push(line - 1, "color-literal");
        }
        if names_a_font(content) {
            push(line - 1, "font-family");
        }
    }
    found
}

fn allowed(violation: &Violation) -> bool {
    let rule = RULES
        .iter()
        .find(|rule| rule.id == violation.rule)
        .expect("known rule");
    rule.allowed
        .iter()
        .any(|prefix| violation.path.starts_with(prefix))
        || ALLOW
            .iter()
            .any(|(path, id, _)| *path == violation.path && *id == violation.rule)
}

fn production_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![root.join("src")];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).expect("read src dir") {
            let path = entry.expect("dir entry").path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if path.is_dir() {
                if name != "tests" {
                    pending.push(path);
                }
            } else if name.ends_with(".rs") && name != "tests.rs" {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

#[test]
fn production_sources_follow_the_style_contract() {
    assert!(
        ALLOW.is_empty(),
        "style_guard ALLOW must remain empty: {ALLOW:?}"
    );
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let files = production_files(&root);
    assert!(files.len() > 10, "found only {} source files", files.len());
    let mut all = Vec::new();
    for file in &files {
        let rel = file
            .strip_prefix(&root)
            .expect("under crate")
            .to_string_lossy()
            .replace('\\', "/");
        let source = std::fs::read_to_string(file).expect("read source");
        all.extend(scan(&rel, &source));
    }
    let report: Vec<String> = all
        .iter()
        .filter(|violation| !allowed(violation))
        .map(|v| {
            let help = RULES.iter().find(|r| r.id == v.rule).map_or("", |r| r.help);
            format!("{}:{} [{}] {} -- {help}", v.path, v.line, v.rule, v.text)
        })
        .collect();
    assert!(report.is_empty(), "style guard:\n{}", report.join("\n"));

    let stale: Vec<_> = ALLOW
        .iter()
        .filter(|(path, id, _)| !all.iter().any(|v| v.path == *path && v.rule == *id))
        .collect();
    assert!(
        stale.is_empty(),
        "ALLOW entries that match nothing: {stale:?}"
    );
}

/// Windows names a plain text by its value; a label on one is never read out.
#[test]
fn plain_texts_are_named_by_their_value() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut texts = 0;
    for file in production_files(&root) {
        let source = std::fs::read_to_string(&file).expect("read source");
        for after in source.split(".role(Role::Label)").skip(1) {
            texts += 1;
            let next = after.trim_start();
            assert!(
                next.starts_with(".aria_value("),
                "{}: Role::Label needs .aria_value(..) next, not {:?}",
                file.display(),
                next.lines().next()
            );
        }
    }
    assert!(texts > 5, "found only {texts} plain texts");
}

// ------------------------------------------------------- guard self-tests --

fn rules_in(source: &str) -> Vec<&'static str> {
    scan("src/pages/sample.rs", source)
        .into_iter()
        .map(|v| v.rule)
        .collect()
}

#[test]
fn each_rule_fires_on_its_banned_form() {
    let cases: &[(&str, &str)] = &[
        ("div().bg(rgb(0xF3F3F3))", "color-literal"),
        ("let c = gpui::rgba(0x00000014);", "color-literal"),
        ("let c = hsla(0.1, 0.2, 0.3, 1.0);", "color-literal"),
        ("let c = gpui::white();", "color-literal"),
        ("let c = transparent_black();", "color-literal"),
        (
            "let c = Rgba { r: 1., g: 1., b: 1., a: 1. };",
            "color-literal",
        ),
        ("const ACCENT: u32 = 0x0E6B47;", "color-literal"),
        ("let c = \"#0E6B47\";", "color-literal"),
        ("div().text_size(px(13.))", "text-size"),
        ("div().text_sm()", "text-size"),
        ("div().font_family(name)", "font-family"),
        (
            "cx.observe_window_appearance(window, callback)",
            "window-appearance",
        ),
        ("let f = \"Segoe UI\";", "font-family"),
        ("let f = r#\"Cascadia Mono\"#;", "font-family"),
        (
            "div().font_weight(FontWeight::MEDIUM)",
            "font-weight-medium",
        ),
        ("button.dropdown_menu(|menu, _, _| menu)", "library-menu"),
        ("div().context_menu(|menu, _, _| menu)", "library-menu"),
        ("Tooltip::new(text).build(window, cx)", "tooltip-new"),
        ("Button::new(\"x\").tooltip(\"Retry\")", "library-tooltip"),
        ("Button::new(\"x\").tooltip(\"Retry\")", "tooltip-string"),
        ("button.tooltip( r#\"Retry\"#)", "tooltip-string"),
        ("use gpui_component::button::Button;", "library-import"),
        (
            "gpui_component::v_virtual_list(view, id, sizes, f)",
            "library-import",
        ),
        ("use gpui_base::Popover;", "library-import"),
        ("use gpui_kit::component::Icon;", "library-import"),
        (
            "let menu = gpui_kit::base::Popover::new(id);",
            "library-import",
        ),
        ("div().rounded(px(8.))", "px-literal"),
        ("div().p(px(24.))", "px-literal"),
        ("div().mt(px(-4.))", "px-literal"),
        ("div().h(rems(2.))", "px-literal"),
        ("div().p_2()", "scale-helper"),
        ("div().gap_x_4()", "scale-helper"),
        ("div().rounded_md()", "scale-helper"),
        ("div().rounded_tl_lg()", "scale-helper"),
        ("div().w_8()", "scale-helper"),
        ("div().shadow_sm()", "outer-shadow"),
        ("div().shadow_md()", "outer-shadow"),
        ("div().shadow_lg()", "outer-shadow"),
        ("div().shadow_xl()", "outer-shadow"),
        ("div().shadow_2xl()", "outer-shadow"),
        ("div().shadow(vec![drop_shadow])", "outer-shadow"),
        ("let s = BoxShadow { inset: false };", "outer-shadow"),
        ("div().cursor_pointer()", "cursor-pointer"),
        (
            "window.set_cursor_style(CursorStyle::PointingHand, &hitbox)",
            "cursor-pointer",
        ),
    ];
    for (source, rule) in cases {
        let found = rules_in(source);
        assert!(
            found.contains(rule),
            "{source:?} should hit {rule}, got {found:?}"
        );
    }
}

#[test]
fn allowed_forms_and_non_code_do_not_fire() {
    let clean = [
        "div().bg(tokens.content_bg).rounded(radius::CARD).p(spacing::PAGE)",
        "div().text_role(TextRole::Body).semibold()",
        "div().size_full().w_full().mx_auto().rounded_full().min_h_0().p_0()",
        "let id = 0x04; let mask = 0x3ff; let big = 0x1234567;",
        "let total = self.to_rgb(); let lang = \"#tag\";",
        "// div().bg(rgb(0xF3F3F3)).text_size(px(13.)) in a comment",
        "/// `Tooltip::new` and `.dropdown_menu(..)` are banned (doc comment)",
        "/* block: \"Segoe UI\" */ let x = 1;",
        "let s = \"px(13.) text_size( rgb( FontWeight::MEDIUM\";",
        "let lifetime: &'static str = \"ok\"; let c = '\"';",
        "fn f<'a>(x: &'a str) -> &'a str { x }",
        "div().tooltip_id(id)",
        "use crate::ui::{Button, Menu};",
        "let gpui_component_count = 1; let my_gpui_base = 2;",
        "gpui_kit::init(cx); gpui_kit::open_window(options, cx, build)",
        "let size = size(Pixels::ZERO, ROW_HEIGHT);",
        "div().shadow_none()",
        "div().shadow(state::ring(tokens.accent))",
        "div().shadow(ui::ring(tokens.accent))",
        "div().shadow(crate::ui::ring(tokens.accent))",
    ];
    for source in clean {
        assert!(
            rules_in(source).is_empty(),
            "{source:?} -> {:?}",
            rules_in(source)
        );
    }
}

#[test]
fn test_items_are_excluded_but_code_after_them_is_scanned() {
    let source = "\
fn production() {}
#[cfg(test)]
mod tests;
#[cfg(test)]
mod inline {
    fn sample() { div().bg(rgb(0xFFFFFF)); }
}
fn after() { div().p(px(4.)); }
";
    let found = scan("src/x.rs", source);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].line, found[0].rule), (8, "px-literal"));
}

#[test]
fn allowances_are_scoped_to_their_module() {
    let in_tokens = scan("src/theme/tokens.rs", "let c = Tint::solid(0xF3F3F3);");
    assert!(in_tokens.iter().all(allowed), "{in_tokens:?}");
    let in_typography = scan("src/theme/typography.rs", "let c = Tint::solid(0xF3F3F3);");
    assert!(
        !in_typography.iter().all(allowed),
        "colours stay banned in typography.rs"
    );
    let tooltip = scan("src/ui/tooltip.rs", "Tooltip::new(text)");
    assert!(tooltip.iter().all(allowed));
    let elsewhere = scan("src/ui/button.rs", "Tooltip::new(text)");
    assert!(
        !elsewhere.iter().all(allowed),
        "Tooltip::new only in the flat-tooltip helper"
    );
    let wrapped = scan("src/ui/input.rs", "use gpui_component::input::Input;");
    assert!(
        wrapped.iter().all(allowed),
        "the component layer wraps the library"
    );
    let page = scan(
        "src/shell/skeleton.rs",
        "use gpui_component::v_virtual_list;",
    );
    assert!(!page.iter().all(allowed), "the shell builds from crate::ui");
    let string_tooltip = scan("src/ui/button.rs", ".tooltip(\"Retry\")");
    assert!(
        !string_tooltip.iter().all(allowed),
        "the string tooltip is banned even inside ui/"
    );
    let medium = scan("src/theme/typography.rs", "FontWeight::MEDIUM");
    assert!(!medium.iter().all(allowed), "MEDIUM is banned everywhere");
}

#[test]
fn dialogs_and_floating_docks_reject_outer_shadows_but_permit_focus_rings() {
    for path in [
        "src/ui/dialog.rs",
        "src/ui/bulk_dock.rs",
        "src/shell/central/bulk_dock.rs",
        "src/shell/platform/bulk_dock.rs",
        "src/shell/projects/bulk_dock.rs",
    ] {
        let dock_outer = scan(
            path,
            "dock.shadow(shadow.map(dialog_shadow).unwrap_or_default())",
        );
        assert!(
            dock_outer
                .iter()
                .any(|v| v.rule == "outer-shadow" && !allowed(v)),
            "floating bulk dock must reject outer drop shadows: {dock_outer:?}"
        );

        let dock_tailwind = scan(path, "dock.shadow_md()");
        assert!(
            dock_tailwind
                .iter()
                .any(|v| v.rule == "outer-shadow" && !allowed(v)),
            "floating bulk dock must reject Tailwind outer shadow helpers: {dock_tailwind:?}"
        );

        let dock_ring = scan(path, "btn.shadow(ui::ring(tokens.accent)).shadow_none()");
        assert!(
            dock_ring.is_empty(),
            "inset focus ring and .shadow_none() must remain allowed: {dock_ring:?}"
        );
    }
}

#[test]
fn cursor_pointer_is_isolated_to_external_link_module() {
    // (a) A regular button in `button.rs` must be rejected (no whole-file exemption).
    let in_button = scan(
        "src/ui/button.rs",
        "gpui::div().role(Role::Button).cursor_pointer()",
    );
    assert!(
        in_button
            .iter()
            .any(|v| v.rule == "cursor-pointer" && !allowed(v)),
        "regular button in button.rs must not bypass cursor-pointer guard: {in_button:?}"
    );

    // (b) The dedicated `ExternalLink` isolation module is the sole legal owner.
    let in_external_link = scan(
        "src/ui/external_link.rs",
        "root.role(Role::Link).cursor_pointer()",
    );
    assert!(
        in_external_link.iter().any(|v| v.rule == "cursor-pointer")
            && in_external_link.iter().all(allowed),
        "ExternalLink module must be allowed to set pointer cursor: {in_external_link:?}"
    );

    // (c) Any other production file must be rejected.
    for path in [
        "src/ui/page_header.rs",
        "src/ui/setting_card.rs",
        "src/ui/skill_card/render.rs",
        "src/shell/settings/mod.rs",
        "src/shell/dashboard.rs",
    ] {
        let hit = scan(path, "div().cursor_pointer()");
        assert!(
            hit.iter()
                .any(|v| v.rule == "cursor-pointer" && !allowed(v)),
            "{path} must fail cursor-pointer guard: {hit:?}"
        );
        let style_hit = scan(
            path,
            "window.set_cursor_style(CursorStyle::PointingHand, &h)",
        );
        assert!(
            style_hit
                .iter()
                .any(|v| v.rule == "cursor-pointer" && !allowed(v)),
            "{path} must fail CursorStyle::PointingHand guard: {style_hit:?}"
        );
    }
}
