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

use skillport_core::services::github_import::{DuplicateResolution as Decision, GitHubRepoPreview};
use skillport_desktop::views::marketplace::{progress_percent, PreviewInput, Recovery, Review};

fn preview() -> GitHubRepoPreview {
    let skill = serde_json::json!({
        "sourcePath":"one","skillId":"one","skillName":"One","description":"Example",
        "pluginName":"Tools","rootDirectory":"","skillDirectoryName":"one","downloadUrl":"",
        "files":[file("SKILL.md",4),file("src/lib.rs",2)], "conflict":{"existingSkillId":"one","existingName":"One",
        "proposedSkillId":"one","proposedName":"One"}
    });
    let mut second = skill.clone();
    second["sourcePath"] = "two".into();
    second["conflict"] = serde_json::Value::Null;
    serde_json::from_value(serde_json::json!({
        "repo":{"owner":"sample","repo":"tools","branch":"branch/path","normalizedUrl":"https://github.com/sample/tools"},
        "skills":[skill,second],"previewId":"private-test-id","snapshotDigest":"private-test-digest",
        "resolvedCommitSha":"cafe1234567890","expiresAt":"2030-11-01T18:45:00Z"
    })).unwrap()
}

#[test]
fn review_preserves_rename_by_path_across_bulk_selection_and_blocks_invalid_confirmation() {
    let input = PreviewInput::new("sample/tools", " branch/path ");
    assert_eq!(input.branch.as_deref(), Some("branch/path"));
    assert_eq!(PreviewInput::new("sample/tools", " ").branch, None);
    let mut preview = preview();
    let mut review = Review::new(&preview);
    assert_eq!(review.choices[0].resolution, Decision::Skip);
    assert_eq!(review.choices[1].resolution, Decision::Overwrite);
    assert_eq!(preview.skills[0].plugin_name(), Some("Tools"));
    assert_eq!(preview.skills[0].description(), Some("Example"));
    assert_eq!(preview.commit_label(), "cafe123");
    review.choices[1].selected = false;
    assert!(review.can_review());
    assert!(!review.can_confirm(false));
    review.choices[0].resolution = Decision::Rename;
    review.choices[0].name = " ".into();
    assert!(!review.can_review());
    review.choices[0].name = " renamed ".into();
    review.toggle_all();
    review.toggle_all();
    assert!(!review.can_review());
    review.toggle_all();
    assert!(!review.can_confirm(true));
    assert!(review.can_confirm(false));
    let picks = review.selections();
    assert_eq!(picks[0].renamed_skill_id.as_deref(), Some("renamed"));
    assert_eq!(picks[1].source_path, "two");
    assert_eq!(picks[1].renamed_skill_id, None);
    preview.skills[1].files = None;
    assert!(!Review::new(&preview).can_review());
    assert_eq!(
        Recovery::from_code("github_import.preview_missing"),
        Recovery::Preview
    );
    assert_eq!(
        Recovery::from_code("github_import.rate_limited"),
        Recovery::Token
    );
    assert_eq!(
        Recovery::from_code("github_import.configured_token_failed"),
        Recovery::Token
    );
    assert_eq!(
        Recovery::from_code("github_import.no_importable_skills"),
        Recovery::None
    );
    assert_eq!(progress_percent(2, 4, 1, 10), 10);
    assert_eq!(progress_percent(2, 4, 0, 0), 50);
}

mod support;
use gpui::{TestAppContext, VisualTestContext};
use skillport_core::{events::EventSink, ipc_error::IpcError};
use skillport_desktop::{
    models::{core_future::CoreFuture, marketplace::*},
    shell::route::Route,
};
use std::sync::{Arc, Mutex};
use support::{
    shell::{mount_shell_with, ShellOptions},
    ui::{click, press, redraw},
};

fn wait(cx: &mut VisualTestContext, tag: &'static str) {
    for _ in 0..350 {
        redraw(cx);
        if cx.debug_bounds(tag).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("missing {tag}");
}
fn tap(cx: &mut VisualTestContext, tag: &'static str) {
    wait(cx, tag);
    let p = cx.debug_bounds(tag).unwrap().center();
    click(cx, p.x, p.y);
}
#[derive(Default)]
struct Fixture {
    actions: Arc<Mutex<Vec<String>>>,
}

impl Source for Fixture {
    fn call(
        &self,
        target: String,
        request: Request,
        _events: Arc<dyn EventSink>,
    ) -> CoreFuture<Reply> {
        let actions = self.actions.clone();
        Box::pin(async move {
            assert_eq!(target, "local");
            match request {
                Request::Registries => Ok(Reply::Registries(vec![])),
                Request::Preview(input) => {
                    actions.lock().unwrap().push(format!(
                        "preview:{}:{}",
                        input.url,
                        input.branch.as_deref().unwrap_or_default()
                    ));
                    Ok(Reply::Preview(Snapshot::new(preview(), move |_| {
                        actions.lock().unwrap().push("discard".into())
                    })))
                }
                Request::Markdown(token, _, path) => {
                    assert_eq!(token, "private-test-id");
                    Ok(Reply::Text(format!("# {path}")))
                }
                Request::Confirm(token, input, selections) => {
                    assert_eq!(token, "private-test-id");
                    assert_eq!(input.branch.as_deref(), Some("dev"));
                    assert_eq!(selections[0].resolution, Decision::Skip);
                    let mut log = actions.lock().unwrap();
                    let retry = log.iter().any(|s| s == "confirm");
                    log.push("confirm".into());
                    if !retry {
                        return Err(IpcError::new(
                            "github_import.preview_busy",
                            "redacted",
                            true,
                        ));
                    }
                    Ok(Reply::Imported(serde_json::from_value(serde_json::json!({
                        "repo":preview().repo,"importedSkills":[{"originalSkillId":"two","importedSkillId":"two","sourcePath":"two","skillName":"Two","targetDirectory":"","resolution":"overwrite"}],"skippedSkills":["one"]
                    })).unwrap()))
                }
                _ => panic!("unexpected request"),
            }
        })
    }
}

#[gpui::test]
fn github_intent_only_prefills_then_reviews_retries_and_consumes_once(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source = Arc::new(Fixture::default());
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Marketplace,
            marketplace: Some(source.clone()),
            ..Default::default()
        },
    );
    tap(cx, "market-import");
    wait(cx, "github-input");
    press(cx, "escape");
    let intent = skillport_core::services::deep_link::parse_import_deep_link(
        "skillport://import?source=https%3A%2F%2Fgithub.com%2Fsample%2Ftools",
    )
    .unwrap();
    h.intents.update(cx, |m, cx| m.deliver(&intent, cx));
    wait(cx, "github-input");
    assert!(source.actions.lock().unwrap().is_empty());
    tap(cx, "github-dev");
    tap(cx, "github-preview");
    tap(cx, "github-review");
    tap(cx, "github-confirm");
    wait(cx, "github-error");
    tap(cx, "github-confirm");
    wait(cx, "github-result");
    press(cx, "escape");
    assert_eq!(
        *source.actions.lock().unwrap(),
        [
            "preview:https://github.com/sample/tools:dev",
            "confirm",
            "confirm"
        ]
    );
}

#[gpui::test]
fn file_view_tracks_selection_and_drops_preview_before_refresh_and_close(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source = Arc::new(Fixture::default());
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            marketplace: Some(source.clone()),
            ..Default::default()
        },
    );
    let intent = skillport_core::services::deep_link::parse_import_deep_link(
        "skillport://import?source=https%3A%2F%2Fgithub.com%2Fsample%2Ftools",
    )
    .unwrap();
    h.intents.update(cx, |m, cx| m.deliver(&intent, cx));
    tap(cx, "github-preview");
    tap(cx, "github-files");
    tap(cx, "github-dir-0");
    wait(cx, "github-file-2");
    tap(cx, "github-skill-1");
    wait(cx, "github-file-1");
    assert!(cx.debug_bounds("github-file-2").is_none());
    tap(cx, "github-repreview");
    wait(cx, "github-review");
    press(cx, "escape");
    redraw(cx);
    assert_eq!(
        *source.actions.lock().unwrap(),
        [
            "preview:https://github.com/sample/tools:",
            "discard",
            "preview:https://github.com/sample/tools:",
            "discard"
        ]
    );
}
