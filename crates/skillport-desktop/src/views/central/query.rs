//! Pure 1.x Central query grammar. Unknown keys stay searchable.

pub fn tokenize(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = input.chars();
    let mut word = String::new();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            '\\' if quoted => word.push(chars.next().unwrap_or(c)),
            c if !quoted && c.is_whitespace() => {
                if !word.is_empty() {
                    tokens.push(std::mem::take(&mut word));
                }
            }
            c => word.push(c),
        }
    }
    if !word.is_empty() {
        tokens.push(word);
    }
    tokens
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Le,
    Ge,
    Lt,
    Gt,
    Eq,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Predicate {
    Tag(String),
    Repo(String),
    Owner(String),
    Platform(String),
    Source(String),
    Update,
    NoTag,
    Review,
    HasSource,
    Created(Op, String),
    Updated(Op, String),
}

#[derive(Default, Debug)]
pub struct Query {
    pub free_text: String,
    /// Each predicate is paired with its negation flag. All must match.
    pub filters: Vec<(bool, Predicate)>,
    pub invalid: Vec<String>,
}

impl Query {
    pub fn parse(input: &str) -> Self {
        use Predicate::*;
        let mut query = Self::default();
        let mut free = Vec::new();
        for token in tokenize(input) {
            let negated = token.starts_with('-');
            let Some((key, value)) = token.strip_prefix('-').unwrap_or(&token).split_once(':')
            else {
                free.push(token);
                continue;
            };
            let value = value.trim();
            let key = key.to_ascii_lowercase();
            let predicate = match key.as_str() {
                "tag" => Tag(value.into()),
                "repo" => Repo(value.into()),
                "owner" => Owner(value.into()),
                "platform" => Platform(value.into()),
                "source" => match value.to_ascii_lowercase().as_str() {
                    source @ ("github" | "local" | "manual") => Source(source.into()),
                    _ => {
                        query.invalid.push(token);
                        continue;
                    }
                },
                "has" => match value.to_ascii_lowercase().as_str() {
                    "update" => Update,
                    "no-tag" | "uncategorized" => NoTag,
                    "ai-review" => Review,
                    "source" => HasSource,
                    _ => {
                        query.invalid.push(token);
                        continue;
                    }
                },
                "created" | "updated" => {
                    let (op, date) = [
                        ("<=", Op::Le),
                        (">=", Op::Ge),
                        ("<", Op::Lt),
                        (">", Op::Gt),
                        ("=", Op::Eq),
                    ]
                    .into_iter()
                    .find_map(|(prefix, op)| value.strip_prefix(prefix).map(|v| (op, v.trim())))
                    .unwrap_or((Op::Eq, value));
                    if date.is_empty() {
                        query.invalid.push(token);
                        continue;
                    }
                    if key == "created" {
                        Created(op, date.into())
                    } else {
                        Updated(op, date.into())
                    }
                }
                _ => {
                    free.push(token);
                    continue;
                }
            };
            if value.is_empty() {
                query.invalid.push(token);
            } else {
                query.filters.push((negated, predicate));
            }
        }
        query.free_text = free.join(" ").trim().to_lowercase();
        query
    }
}

/// Literal fragments, anchored at both ends. User input is never a regex.
pub fn matches_glob(value: &str, pattern: &str) -> bool {
    folded_glob(&value.to_lowercase(), &pattern.to_lowercase())
}

fn folded_glob(value: &str, pattern: &str) -> bool {
    let Some((prefix, rest)) = pattern.split_once('*') else {
        return pattern.is_empty() || value == pattern;
    };
    let Some(mut remaining) = value.strip_prefix(prefix) else {
        return false;
    };
    let mut parts = rest.split('*');
    let suffix = parts.next_back().unwrap_or_default();
    for part in parts {
        let Some((_, tail)) = remaining.split_once(part) else {
            return false;
        };
        remaining = tail;
    }
    remaining.ends_with(suffix)
}

pub(crate) fn timestamp(value: &str) -> Option<i64> {
    use chrono::{DateTime, NaiveDate, NaiveDateTime};
    if let Ok(date) = DateTime::parse_from_rfc3339(value) {
        return Some(date.timestamp_millis());
    }
    if let Ok(date) = NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f") {
        return Some(date.and_utc().timestamp_millis());
    }
    let date = match value.len() {
        4 => format!("{value}-01-01"),
        7 => format!("{value}-01"),
        _ => value.to_owned(),
    };
    Some(
        NaiveDate::parse_from_str(&date, "%Y-%m-%d")
            .ok()?
            .and_hms_opt(0, 0, 0)?
            .and_utc()
            .timestamp_millis(),
    )
}

/// Relative operators compare age, not the timestamp itself. Resolve the
/// inclusive recent boundary once, using the same clock for every row.
fn date_condition(op: &Op, value: &str, now: i64) -> Option<(Op, i64)> {
    let unit = match value.as_bytes().last() {
        Some(b'h' | b'H') => 3_600_000,
        Some(b'd' | b'D') => 86_400_000,
        Some(b'm' | b'M') => 60_000,
        _ => 0,
    };
    if unit == 0 {
        return Some((op.clone(), timestamp(value)?));
    }
    let amount = value[..value.len() - 1].trim().parse::<u64>().ok()?;
    let age = i64::try_from(amount.saturating_mul(unit)).unwrap_or(i64::MAX);
    let compare = if matches!(op, Op::Gt | Op::Ge) {
        Op::Lt
    } else {
        Op::Ge
    };
    Some((compare, now.saturating_sub(age)))
}

fn matches_date(time: Option<i64>, condition: &Option<(Op, i64)>) -> bool {
    let (Some(time), Some((op, target))) = (time, condition) else {
        return false;
    };
    match op {
        Op::Lt => time < *target,
        Op::Le => time <= *target,
        Op::Gt => time > *target,
        Op::Ge => time >= *target,
        Op::Eq => time.abs_diff(*target) < 86_400_000,
    }
}

impl Predicate {
    fn prepare(&self, now: i64) -> impl Fn(&super::Row) -> bool + '_ {
        use Predicate::*;
        let needle = match self {
            Tag(value) | Repo(value) => value.to_lowercase(),
            _ => String::new(),
        };
        let date = match self {
            Created(op, value) | Updated(op, value) => date_condition(op, value, now),
            _ => None,
        };
        move |row| {
            let skill = &row.skill;
            let repo = skill.repository.as_ref();
            match self {
                Tag(value) => skill.tags.iter().any(|tag| {
                    tag.id.eq_ignore_ascii_case(value) || tag.name.to_lowercase().contains(&needle)
                }),
                Repo(value) => repo.is_some_and(|repo| {
                    if repo.id.eq_ignore_ascii_case(value) {
                        return true;
                    }
                    if let (Some(owner), Some(name)) = (&repo.owner, &repo.repo) {
                        folded_glob(&format!("{owner}/{name}").to_lowercase(), &needle)
                            || repo.name.to_lowercase().contains(&needle)
                    } else {
                        let name = repo.name.to_lowercase();
                        name.contains(&needle) || folded_glob(&name, &needle)
                    }
                }),
                Owner(value) => repo
                    .and_then(|r| r.owner.as_ref())
                    .is_some_and(|s| s.eq_ignore_ascii_case(value)),
                Platform(value) => row.installed.iter().any(|s| s.eq_ignore_ascii_case(value)),
                Source(value) => {
                    repo.is_some_and(|r| r.source_type.eq_ignore_ascii_case(value))
                        || (value == "local" && (skill.is_source_unknown || repo.is_none()))
                }
                Update => row.has_update(),
                Review => row.review,
                NoTag => row.untagged(),
                HasSource => repo.is_some() && !row.unassigned(),
                Created(..) => matches_date(row.created, &date),
                Updated(..) => matches_date(row.updated, &date),
            }
        }
    }
}

impl Query {
    /// The caller checks free text separately. Inject the clock once per query.
    pub fn matches_filters(&self, row: &super::Row, now: i64) -> bool {
        self.filters
            .iter()
            .all(|(negated, filter)| filter.prepare(now)(row) != *negated)
    }

    pub(super) fn matcher(&self, now: i64) -> impl Fn(&super::Row) -> bool + '_ {
        let filters: Vec<_> = self
            .filters
            .iter()
            .map(|(negated, filter)| (*negated, filter.prepare(now)))
            .collect();
        move |row| {
            (self.free_text.is_empty() || row.search.contains(&self.free_text))
                && filters.iter().all(|(negated, test)| test(row) != *negated)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_patterns_treat_only_stars_as_wildcards() {
        assert!(matches_glob("anthropics/skills", "anthropics/skills"));
        assert!(matches_glob("Anthropics/Skills", "anthropics/*"));
        assert!(!matches_glob("other/skills", "anthropics/*"));
        assert!(!matches_glob("team/file1", "*/file."));
        assert!(matches_glob("team/file1", "*am/f*1"));
    }

    #[test]
    fn parses_values_polarity_time_and_invalid_tokens_without_losing_free_text() {
        use Predicate::*;
        let query = Query::parse(
            r#"paper TAG:Editor Repo:Bar SOURCE:GITHUB word -tag:wip tag:"code review" created:>2026-01-01 updated:<7d"#,
        );
        assert_eq!(query.free_text, "paper word");
        assert_eq!(
            query.filters,
            [
                (false, Tag("Editor".into())),
                (false, Repo("Bar".into())),
                (false, Source("github".into())),
                (true, Tag("wip".into())),
                (false, Tag("code review".into())),
                (false, Created(Op::Gt, "2026-01-01".into())),
                (false, Updated(Op::Lt, "7d".into())),
            ]
        );
        let query = Query::parse("has:update has:no-tag has:ai-review");
        assert_eq!(
            query.filters,
            [(false, Update), (false, NoTag), (false, Review)]
        );
        let query = Query::parse("-word color:Red has:bogus source:x tag: created:>");
        assert_eq!(query.free_text, "-word color:red");
        assert!(query.filters.is_empty());
        assert_eq!(
            query.invalid,
            ["has:bogus", "source:x", "tag:", "created:>"]
        );
        assert_eq!(Query::parse("tag:editor").free_text, "");
    }

    #[test]
    fn splits_whitespace_but_preserves_phrases_and_escaped_quotes() {
        assert_eq!(tokenize("a b c"), ["a", "b", "c"]);
        assert_eq!(
            tokenize(r#"tag:"hello world" foo"#),
            ["tag:hello world", "foo"]
        );
        assert_eq!(tokenize(r#""a \"b\" c""#), [r#"a "b" c"#]);
        assert!(tokenize("").is_empty());
        assert!(tokenize("   ").is_empty());
    }
}
