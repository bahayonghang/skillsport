//! Typed i18n keys from the shared locale files (spec D20, ticket W1-05).
//!
//! Reads `src/i18n/locales/{en,zh}.json` (the single source until W3-08) and
//! writes `$OUT_DIR/i18n_catalog.rs`: string tables plus one `Key` /
//! `PluralKey` constant per English key, in modules that mirror the JSON
//! nesting (`central.toolbarMore` -> `keys::central::toolbarMore`). A key
//! that is not in `en.json` is therefore a compile error.
//!
//! The same generator turns `tests/fixtures/i18n/{en,zh}.json` into
//! `$OUT_DIR/i18n_fixture.rs` for the unit tests.
//!
//! Windows resources (VERSIONINFO, icon, static VC runtime; ticket W3-01) live in
//! `build-support/windows_resources.rs`, so each build concern stays its own module.
//!
//! Supported i18next subset (everything the locale files use): nested
//! objects, `{{var}}` interpolation and the `_zero` / `_one` / `_other`
//! plural suffixes. Syntax the runtime would render wrong fails the build:
//! nesting (`$t(`), formatting (`{{x, fmt}}`), unescaped (`{{- x}}`), the
//! `_two` / `_few` / `_many` / `_ordinal_*` suffixes (en and zh have no such
//! CLDR categories) and non-string leaves.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

#[path = "build-support/windows_resources.rs"]
mod windows_resources;

const LOCALES_DIR: &str = "../../src/i18n/locales";
const FIXTURE_DIR: &str = "tests/fixtures/i18n";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    windows_resources::embed();
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    // The fixture is deliberately out of parity, so only the real locales warn.
    for (dir, file, warn_drift) in [
        (LOCALES_DIR, "i18n_catalog.rs", true),
        (FIXTURE_DIR, "i18n_fixture.rs", false),
    ] {
        let dir = manifest.join(dir);
        let en = read_locale(&dir.join("en.json"));
        let zh = read_locale(&dir.join("zh.json"));
        let source = generate(&en, &zh, warn_drift).unwrap_or_else(|error| {
            panic!("i18n: {}: {error}", dir.display());
        });
        fs::write(out.join(file), source).expect("write generated i18n catalog");
    }
}

/// Flattened locale: dotted key -> text, sorted by key.
type Leaves = BTreeMap<String, String>;

fn read_locale(path: &Path) -> Leaves {
    println!("cargo:rerun-if-changed={}", path.display());
    let text = fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("i18n: read {}: {error}", path.display()));
    let root: Value = serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("i18n: parse {}: {error}", path.display()));
    let mut leaves = Leaves::new();
    flatten(&root, "", &mut leaves)
        .unwrap_or_else(|error| panic!("i18n: {}: {error}", path.display()));
    leaves
}

fn flatten(value: &Value, prefix: &str, out: &mut Leaves) -> Result<(), String> {
    match value {
        Value::Object(map) => {
            for (segment, child) in map {
                if segment.is_empty() || segment.contains('.') {
                    return Err(format!(
                        "key segment {segment:?} under {prefix:?} is empty or contains '.'"
                    ));
                }
                let path = if prefix.is_empty() {
                    segment.clone()
                } else {
                    format!("{prefix}.{segment}")
                };
                flatten(child, &path, out)?;
            }
            Ok(())
        }
        Value::String(text) => {
            check_text(prefix, text)?;
            out.insert(prefix.to_string(), text.clone());
            Ok(())
        }
        other => Err(format!(
            "{prefix}: only strings and objects are supported, found {other}"
        )),
    }
}

fn check_text(key: &str, text: &str) -> Result<(), String> {
    if text.contains("$t(") {
        return Err(format!("{key}: i18next nesting `$t(...)` is not supported"));
    }
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let Some(end) = rest[start + 2..].find("}}") else {
            break;
        };
        let inner = rest[start + 2..start + 2 + end].trim();
        if inner.starts_with('-') || inner.contains(',') {
            return Err(format!(
                "{key}: placeholder {{{{{inner}}}}} uses unsupported i18next formatting or unescaping"
            ));
        }
        rest = &rest[start + 2 + end + 2..];
    }
    Ok(())
}

enum PluralForm {
    Zero,
    One,
    Other,
}

/// Split `files.count_one` into (`files.count`, One). Plain keys give `None`.
fn plural_form(key: &str) -> Result<Option<(&str, PluralForm)>, String> {
    let last = key.rsplit('.').next().unwrap_or(key);
    if last.contains("_ordinal_") {
        return Err(format!("{key}: ordinal plurals are not supported"));
    }
    for unsupported in ["_two", "_few", "_many"] {
        if last.len() > unsupported.len() && last.ends_with(unsupported) {
            return Err(format!(
                "{key}: en / zh have no `{unsupported}` plural category"
            ));
        }
    }
    for (suffix, form) in [
        ("_zero", PluralForm::Zero),
        ("_one", PluralForm::One),
        ("_other", PluralForm::Other),
    ] {
        if last.len() > suffix.len() && last.ends_with(suffix) {
            return Ok(Some((&key[..key.len() - suffix.len()], form)));
        }
    }
    Ok(None)
}

#[derive(Default)]
struct Forms {
    zero: Option<usize>,
    one: Option<usize>,
    other: Option<usize>,
}

enum Item {
    Key(usize),
    Plural(usize),
}

#[derive(Default)]
struct Module {
    children: BTreeMap<String, Module>,
    items: BTreeMap<String, (Item, String)>,
}

impl Module {
    fn insert(&mut self, path: &str, item: Item, doc: String) -> Result<(), String> {
        let mut segments: Vec<&str> = path.split('.').collect();
        let leaf = segments.pop().expect("non-empty key");
        let mut module = self;
        for segment in segments {
            let name = identifier(segment);
            module = module.children.entry(name).or_default();
        }
        let name = identifier(leaf);
        if module.items.insert(name.clone(), (item, doc)).is_some() {
            return Err(format!(
                "{path}: identifier `{name}` collides with another key"
            ));
        }
        Ok(())
    }
}

/// A Rust identifier for a key segment. The JSON spelling is kept so a key
/// greps the same in TypeScript and Rust; `-` and other characters become
/// `_`, keywords become raw identifiers.
fn identifier(segment: &str) -> String {
    let mut name: String = segment
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if name.starts_with(|c: char| c.is_ascii_digit()) || name == "_" {
        name.insert(0, '_');
    }
    match name.as_str() {
        "self" | "Self" | "super" | "crate" => format!("{name}_"),
        _ if is_keyword(&name) => format!("r#{name}"),
        _ => name,
    }
}

fn is_keyword(name: &str) -> bool {
    const KEYWORDS: &[&str] = &[
        "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "do",
        "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl", "in",
        "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
        "return", "static", "struct", "trait", "true", "try", "type", "typeof", "unsafe",
        "unsized", "use", "virtual", "where", "while", "yield",
    ];
    KEYWORDS.contains(&name)
}

fn generate(en: &Leaves, zh: &Leaves, warn_drift: bool) -> Result<String, String> {
    let paths: Vec<&String> = en.keys().collect();
    let index: BTreeMap<&str, usize> = paths
        .iter()
        .enumerate()
        .map(|(i, path)| (path.as_str(), i))
        .collect();
    if paths.len() > usize::from(u16::MAX) {
        return Err("more than u16::MAX keys".to_string());
    }

    let mut groups: BTreeMap<&str, Forms> = BTreeMap::new();
    let mut root = Module::default();
    for (i, path) in paths.iter().enumerate() {
        match plural_form(path)? {
            Some((base, form)) => {
                let forms = groups.entry(base).or_default();
                match form {
                    PluralForm::Zero => forms.zero = Some(i),
                    PluralForm::One => forms.one = Some(i),
                    PluralForm::Other => forms.other = Some(i),
                }
            }
            None => root.insert(path, Item::Key(i), en[*path].clone())?,
        }
    }
    let mut plurals = Vec::new();
    for (base, forms) in &groups {
        if index.contains_key(base) {
            return Err(format!("{base}: a key cannot be both plain and plural"));
        }
        let (Some(one), Some(other)) = (forms.one, forms.other) else {
            return Err(format!("{base}: en.json needs both `_one` and `_other`"));
        };
        let doc = format!("{} / {}", en[paths[one]], en[paths[other]]);
        root.insert(base, Item::Plural(plurals.len()), doc)?;
        plurals.push((forms.zero, one, other));
    }
    let zh_only = zh.keys().filter(|key| !index.contains_key(key.as_str()));
    for key in zh_only.filter(|_| warn_drift) {
        println!("cargo:warning=i18n: zh.json key `{key}` is missing from en.json");
    }

    let mut out = String::with_capacity(en.len() * 160);
    out.push_str("// @generated by crates/skillport-desktop/build.rs; do not edit.\n");
    out.push_str("pub static CATALOG: crate::i18n::Catalog = crate::i18n::Catalog {\n    en: &[\n");
    for path in &paths {
        writeln!(out, "        {:?},", en[*path]).unwrap();
    }
    out.push_str("    ],\n    zh: &[\n");
    for path in &paths {
        match zh.get(*path) {
            Some(text) => writeln!(out, "        Some({text:?}),").unwrap(),
            None => out.push_str("        None,\n"),
        }
    }
    out.push_str("    ],\n    plurals: &[\n");
    for (zero, one, other) in &plurals {
        let zero = zero.map_or("None".to_string(), |i| format!("Some({i})"));
        writeln!(
            out,
            "        crate::i18n::PluralForms {{ zero: {zero}, one: {one}, other: {other} }},"
        )
        .unwrap();
    }
    out.push_str("    ],\n    en_paths: &[\n");
    for path in &paths {
        writeln!(out, "        {path:?},").unwrap();
    }
    out.push_str("    ],\n    zh_paths: &[\n");
    for path in zh.keys() {
        writeln!(out, "        {path:?},").unwrap();
    }
    out.push_str("    ],\n};\n\n");
    out.push_str("/// One constant per English key; the JSON nesting becomes modules.\n");
    out.push_str("#[allow(non_upper_case_globals, non_snake_case, dead_code)]\npub mod keys {\n");
    write_module(&mut out, &root, 1);
    out.push_str("}\n");
    Ok(out)
}

fn write_module(out: &mut String, module: &Module, depth: usize) {
    let indent = "    ".repeat(depth);
    let mut seen = BTreeSet::new();
    for (name, (item, doc)) in &module.items {
        seen.insert(name.as_str());
        writeln!(out, "{indent}#[doc = {doc:?}]").unwrap();
        match item {
            Item::Key(i) => writeln!(
                out,
                "{indent}pub const {name}: crate::i18n::Key = crate::i18n::Key({i});"
            ),
            Item::Plural(i) => writeln!(
                out,
                "{indent}pub const {name}: crate::i18n::PluralKey = crate::i18n::PluralKey({i});"
            ),
        }
        .unwrap();
    }
    for (name, child) in &module.children {
        writeln!(out, "{indent}pub mod {name} {{").unwrap();
        write_module(out, child, depth + 1);
        writeln!(out, "{indent}}}").unwrap();
    }
}
