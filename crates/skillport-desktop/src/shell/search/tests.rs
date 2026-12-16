use std::sync::Arc;

use super::{normalize_query, score, search, Corpus, SearchDoc, SearchGroup, RESULT_LIMIT};

fn doc(group: SearchGroup, key: &str, label: &str, description: Option<&str>) -> SearchDoc {
    SearchDoc::new(group, key, label, description.map(str::to_string), &[])
}

fn keys(results: &[super::GroupResult], group: SearchGroup) -> Vec<String> {
    results
        .iter()
        .find(|result| result.group == group)
        .map(|result| result.hits.iter().map(|hit| hit.key.to_string()).collect())
        .unwrap_or_default()
}

fn groups(results: &[super::GroupResult]) -> Vec<SearchGroup> {
    results.iter().map(|result| result.group).collect()
}

// 1.x `lib/search.ts`.
#[test]
fn normalize_trims_and_lowercases() {
    assert_eq!(normalize_query("  Git Hub  "), "git hub");
    assert_eq!(normalize_query("   "), "");
}

#[test]
fn score_ranks_label_prefix_then_label_then_description_then_extra_text() {
    let label = "github-review";
    let description = "reviews pull requests";
    let text = "github-review reviews pull requests c:/skills/github-review";
    assert_eq!(score("git", label, description, text), Some(0));
    assert_eq!(score("review", label, description, text), Some(1));
    assert_eq!(score("reviews", label, description, text), Some(2));
    assert_eq!(score("pull", label, description, text), Some(3));
    assert_eq!(score("c:/skills", label, description, text), Some(4));
    assert_eq!(score("absent", label, description, text), None);
    assert_eq!(score("", label, description, text), Some(0));
}

#[test]
fn a_query_ranks_hits_by_score_then_name_and_keeps_the_group_order() {
    let skills: Arc<[SearchDoc]> = vec![
        doc(SearchGroup::Skills, "s1", "Zeta notes", Some("git helper")),
        doc(SearchGroup::Skills, "s2", "github-pr", None),
        doc(SearchGroup::Skills, "s3", "Git commit", None),
        doc(SearchGroup::Skills, "s4", "unrelated", Some("nothing")),
    ]
    .into();
    let rest: Arc<[SearchDoc]> = vec![
        doc(
            SearchGroup::Platforms,
            "codex",
            "Codex",
            Some("C:/home/.codex/skills"),
        ),
        doc(SearchGroup::Actions, "rescan", "Rescan all skills", None),
        doc(SearchGroup::Pages, "central", "Central Skills", None),
    ]
    .into();
    let corpus = Corpus::new(vec![rest, skills]);

    let results = search(&corpus, "  GIT ");
    // Label prefix (Git commit, github-pr, by name) before a description hit.
    assert_eq!(keys(&results, SearchGroup::Skills), ["s3", "s2", "s1"]);
    assert_eq!(groups(&results), [SearchGroup::Skills]);

    let results = search(&corpus, "skills");
    // Groups always come in the fixed order, whatever the corpus order.
    assert_eq!(
        groups(&results),
        [
            SearchGroup::Actions,
            SearchGroup::Pages,
            SearchGroup::Platforms
        ]
    );
}

#[test]
fn a_query_without_hits_returns_no_groups() {
    let corpus = Corpus::new(vec![
        vec![doc(SearchGroup::Skills, "a", "alpha", None)].into()
    ]);
    assert!(search(&corpus, "zzz").is_empty());
}

#[test]
fn a_query_returns_at_most_the_result_limit_across_groups() {
    let many: Arc<[SearchDoc]> = (0..500)
        .map(|i| {
            doc(
                SearchGroup::Skills,
                &format!("k{i:03}"),
                &format!("skill {i:03}"),
                None,
            )
        })
        .collect::<Vec<_>>()
        .into();
    let corpus = Corpus::new(vec![many]);
    let hits = keys(&search(&corpus, "skill"), SearchGroup::Skills);
    assert_eq!(hits.len(), RESULT_LIMIT);
    // Same score: name order, so the smallest names win.
    assert_eq!(hits.first().map(String::as_str), Some("k000"));
    assert_eq!(hits.last().map(String::as_str), Some("k049"));
}

// 1.x `GlobalSearchDialog`: without a query each group shows its first items.
#[test]
fn an_empty_query_lists_each_group_up_to_its_idle_limit_in_corpus_order() {
    let skills: Vec<SearchDoc> = (0..20)
        .map(|i| {
            doc(
                SearchGroup::Skills,
                &format!("s{i}"),
                &format!("skill {i}"),
                None,
            )
        })
        .collect();
    let platforms: Vec<SearchDoc> = (0..3)
        .map(|i| {
            doc(
                SearchGroup::Platforms,
                &format!("p{i}"),
                &format!("p{i}"),
                None,
            )
        })
        .collect();
    let corpus = Corpus::new(vec![platforms.into(), skills.into()]);
    let results = search(&corpus, "");
    assert_eq!(
        groups(&results),
        [SearchGroup::Skills, SearchGroup::Platforms]
    );
    assert_eq!(
        keys(&results, SearchGroup::Skills),
        ["s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7"]
    );
    assert_eq!(keys(&results, SearchGroup::Platforms), ["p0", "p1", "p2"]);
}

#[test]
fn extra_search_terms_match_but_rank_last() {
    let corpus = Corpus::new(vec![vec![
        SearchDoc::new(
            SearchGroup::Platforms,
            "universal",
            "Universal",
            None::<String>,
            &["Codex", "Gemini CLI"],
        ),
        doc(SearchGroup::Platforms, "gemini", "Gemini", None),
    ]
    .into()]);
    let results = search(&corpus, "gemini");
    assert_eq!(
        keys(&results, SearchGroup::Platforms),
        ["gemini", "universal"]
    );
}

#[test]
fn non_ascii_text_matches_case_insensitively() {
    let corpus = Corpus::new(vec![vec![doc(
        SearchGroup::Skills,
        "zh",
        "代码审查 Review",
        Some("ÄRGER mit Umlauten"),
    )]
    .into()]);
    assert_eq!(keys(&search(&corpus, "审查"), SearchGroup::Skills), ["zh"]);
    assert_eq!(keys(&search(&corpus, "ärger"), SearchGroup::Skills), ["zh"]);
}
