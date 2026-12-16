//! Reads the root `DESIGN.md`: the YAML frontmatter and the generated
//! `palette:begin` Markdown tables. Only the subset DESIGN.md uses is parsed:
//! nested `key: value` maps by two-space indentation and pipe tables.

use std::collections::BTreeMap;
use std::path::PathBuf;

pub fn design_md() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../DESIGN.md");
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {path:?}: {error}"))
}

/// A frontmatter node: a scalar or a nested map.
#[derive(Debug, Clone)]
pub enum Node {
    Scalar(String),
    Map(BTreeMap<String, Node>),
}

impl Node {
    pub fn map(&self) -> &BTreeMap<String, Node> {
        match self {
            Node::Map(map) => map,
            Node::Scalar(value) => panic!("expected a map, found scalar {value:?}"),
        }
    }

    pub fn get(&self, key: &str) -> &Node {
        self.map()
            .get(key)
            .unwrap_or_else(|| panic!("DESIGN.md frontmatter has no key {key:?}"))
    }

    pub fn scalar(&self) -> &str {
        match self {
            Node::Scalar(value) => value,
            Node::Map(_) => panic!("expected a scalar, found a map"),
        }
    }
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    for quote in ['"', '\''] {
        if value.len() >= 2 && value.starts_with(quote) && value.ends_with(quote) {
            return value[1..value.len() - 1].to_string();
        }
    }
    value.to_string()
}

/// Parses the frontmatter between the first two `---` lines.
pub fn frontmatter(text: &str) -> Node {
    let mut lines = text.lines();
    assert_eq!(
        lines.next().map(str::trim),
        Some("---"),
        "frontmatter start"
    );
    let body: Vec<&str> = lines.take_while(|line| line.trim() != "---").collect();

    // Stack of (indent, map under construction, key it belongs to in its parent).
    let mut stack: Vec<(usize, BTreeMap<String, Node>, String)> =
        vec![(0, BTreeMap::new(), String::new())];
    for line in body {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        while stack.len() > 1 && indent < stack.last().expect("stack").0 {
            let (_, map, key) = stack.pop().expect("stack");
            stack
                .last_mut()
                .expect("parent")
                .1
                .insert(key, Node::Map(map));
        }
        let (key, value) = line
            .trim()
            .split_once(':')
            .unwrap_or_else(|| panic!("frontmatter line without a key: {line:?}"));
        let key = key.trim().to_string();
        if value.trim().is_empty() {
            stack.push((indent + 2, BTreeMap::new(), key));
        } else {
            stack
                .last_mut()
                .expect("map")
                .1
                .insert(key, Node::Scalar(unquote(value)));
        }
    }
    while stack.len() > 1 {
        let (_, map, key) = stack.pop().expect("stack");
        stack
            .last_mut()
            .expect("parent")
            .1
            .insert(key, Node::Map(map));
    }
    Node::Map(stack.pop().expect("root").1)
}

/// Pipe tables between `<!-- palette:begin <block> -->` and its end marker,
/// one entry per table, header and separator rows excluded, cells trimmed and
/// unwrapped from backticks.
pub fn palette_tables(text: &str, block: &str) -> Vec<Vec<Vec<String>>> {
    let begin = format!("<!-- palette:begin {block} -->");
    let end = format!("<!-- palette:end {block} -->");
    let start = text
        .find(&begin)
        .unwrap_or_else(|| panic!("DESIGN.md has no block {block}"));
    let stop = start + text[start..].find(&end).expect("block end");
    let mut tables: Vec<Vec<Vec<String>>> = Vec::new();
    let mut in_table = false;
    for line in text[start..stop].lines() {
        let line = line.trim();
        if !line.starts_with('|') {
            in_table = false;
            continue;
        }
        let cells: Vec<String> = line
            .trim_matches('|')
            .split('|')
            .map(|cell| cell.trim().trim_matches('`').to_string())
            .collect();
        if !in_table {
            in_table = true; // header row starts a new table
            tables.push(Vec::new());
            continue;
        }
        if cells.iter().all(|cell| cell.chars().all(|c| c == '-')) {
            continue; // separator row
        }
        tables.last_mut().expect("table").push(cells);
    }
    tables
}

/// The rows of every table in `block`, concatenated.
pub fn palette_table(text: &str, block: &str) -> Vec<Vec<String>> {
    palette_tables(text, block).into_iter().flatten().collect()
}

/// `#RRGGBB` or `rgba(r,g,b,a)` -> (0xRRGGBB, alpha).
pub fn parse_color(value: &str) -> (u32, f32) {
    let value = value.trim();
    if let Some(hex) = value.strip_prefix('#') {
        assert_eq!(hex.len(), 6, "only #RRGGBB is used in DESIGN.md: {value}");
        return (u32::from_str_radix(hex, 16).expect("hex"), 1.0);
    }
    let inner = value
        .strip_prefix("rgba(")
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or_else(|| panic!("unsupported colour {value:?}"));
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    assert_eq!(parts.len(), 4, "rgba needs 4 parts: {value}");
    let channel = |index: usize| parts[index].parse::<u32>().expect("channel");
    let rgb = (channel(0) << 16) | (channel(1) << 8) | channel(2);
    (rgb, parts[3].parse::<f32>().expect("alpha"))
}

/// `24px` -> 24.0.
pub fn parse_px(value: &str) -> f32 {
    value
        .trim()
        .strip_suffix("px")
        .unwrap_or_else(|| panic!("expected px: {value}"))
        .parse()
        .expect("px number")
}

/// First family of a CSS font stack, unquoted.
pub fn first_family(stack: &str) -> String {
    unquote(stack.split(',').next().expect("family"))
}
