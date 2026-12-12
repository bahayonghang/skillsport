use skillport_desktop::views::marketplace::catalog;

#[test]
fn recommended_and_directory_match_the_same_catalog_as_the_web_shell() {
    let catalog = catalog();
    let filtered = catalog.recommended("ANThROPIC", Some("frontend"));
    assert_eq!(
        filtered
            .iter()
            .map(|skill| skill.name.as_str())
            .collect::<Vec<_>>(),
        ["web-artifacts-builder", "frontend-design"]
    );
    assert_eq!(
        catalog.recommended("storefronts", None)[0].publisher,
        "Shopify"
    );
    assert_eq!(catalog.publishers("MINIMAX-ai")[0].name, "MiniMax");
    assert_eq!(
        catalog.publishers("anthropic")[0].repos[3].full_name,
        "anthropics/skills"
    );
}

use skillport_core::services::github_import::GitHubSkillPreviewFile;
use skillport_desktop::views::marketplace::Manifest;

fn file(path: &str, len: u64) -> GitHubSkillPreviewFile {
    GitHubSkillPreviewFile {
        path: path.into(),
        byte_len: len,
        sha256: "opaque".into(),
    }
}

#[test]
fn manifest_projects_directory_first_totals_and_rejects_unsafe_or_incomplete_inputs() {
    let mut tree = Manifest::build(Some(&[
        file("SKILL.md", 10),
        file("a/b/d", 2),
        file("a/e", 3),
    ]))
    .unwrap();
    assert_eq!((tree.count, tree.bytes), (3, 15));
    assert_eq!(
        tree.visible()
            .iter()
            .map(|row| (&*row.path, row.count, row.bytes))
            .collect::<Vec<_>>(),
        [("a", 2, 5), ("SKILL.md", 1, 10)]
    );
    tree.toggle("a");
    assert_eq!(
        tree.visible()
            .iter()
            .map(|row| &*row.path)
            .collect::<Vec<_>>(),
        ["a", "a/b", "a/e", "SKILL.md"]
    );
    assert!(Manifest::build(None).is_none());
    assert!(Manifest::build(Some(&[])).is_none());
    assert!(Manifest::build(Some(&[file("a/SKILL.md", 1)])).is_none());
    for bad in [
        "",
        "/a",
        "a/",
        "../a",
        "a/./b",
        "a//b",
        "a\\b",
        "SKILL.md",
        "SKILL.md/other",
        "dir",
    ] {
        assert!(
            Manifest::build(Some(&[file("SKILL.md", 1), file("dir/x", 1), file(bad, 1)])).is_none(),
            "{bad}"
        );
    }
    assert!(Manifest::build(Some(&[file("SKILL.md", u64::MAX)])).is_none());
}
