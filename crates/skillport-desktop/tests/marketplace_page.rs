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

#[path = "marketplace_page/sessions.rs"]
mod sessions;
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
    ui::{click, modal_ids, press, redraw},
};

static FONT_SCALE_LOCK: std::sync::RwLock<()> = std::sync::RwLock::new(());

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
                    let mut snapshot = preview();
                    if input.url.ends_with("microsoft/azure-skills") {
                        snapshot.repo.owner = "microsoft".into();
                        snapshot.repo.repo = "azure-skills".into();
                        snapshot.repo.normalized_url = input.url;
                    }
                    Ok(Reply::Preview(Snapshot::new(snapshot, move |_| {
                        actions.lock().unwrap().push("discard".into())
                    })))
                }
                Request::Markdown(token, _, path) => {
                    assert_eq!(token, "private-test-id");
                    Ok(Reply::Text(format!("# {path}")))
                }
                Request::Explain(key, body, _) => {
                    assert!(body.contains("# one"));
                    assert!(!key.contains("private-test"));
                    _events.emit(skillport_core::events::CoreEvent::ExplanationComplete(
                        skillport_core::services::ai_provider::ExplanationCompletePayload {
                            skill_id: key,
                            explanation: Some("Example summary".into()),
                        },
                    ));
                    Ok(Reply::Explained)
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
fn central_add_opens_the_shared_github_wizard_without_fetching(cx: &mut TestAppContext) {
    let _font = FONT_SCALE_LOCK.read().unwrap_or_else(|e| e.into_inner());
    cx.executor().allow_parking();
    let source = Arc::new(Fixture::default());
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Central,
            marketplace: Some(source.clone()),
            ..Default::default()
        },
    );
    tap(cx, "central-add");
    wait(cx, "menu-item-add-github");
    let github = cx.debug_bounds("menu-item-add-github").unwrap();
    let zip = cx.debug_bounds("menu-item-add-zip").unwrap();
    assert!(github.bottom() <= zip.top());
    assert!(github.size.width < gpui::px(360.));
    press(cx, "enter");
    wait(cx, "github-input");
    for (width, height) in [(1200., 800.), (760., 800.), (1200., 480.), (760., 480.)] {
        cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(height)));
        redraw(cx);
        let surface = cx.debug_bounds("modal-surface").unwrap();
        assert!((surface.center().x - gpui::px(width / 2.)).abs() <= gpui::px(1.));
        assert!(surface.top() > gpui::px(40.) && surface.bottom() < gpui::px(height));
        assert!(surface.contains(&cx.debug_bounds("github-preview").unwrap().center()));
    }
    let url = "https://github.com/sample/tools";
    cx.simulate_input(url);
    redraw(cx);
    h.intents
        .update(cx, |m, _| assert_eq!(m.session().source(), url));
    tap(cx, "github-branch-3");
    redraw(cx);
    let surface = cx.debug_bounds("modal-surface").unwrap();
    assert!(surface.contains(&cx.debug_bounds("github-preview").unwrap().center()));
    assert!(source.actions.lock().unwrap().is_empty());
    press(cx, "escape");
    assert!(cx.debug_bounds("github-input").is_none());
}

#[gpui::test]
fn github_intent_only_prefills_then_reviews_retries_and_consumes_once(cx: &mut TestAppContext) {
    let _font = FONT_SCALE_LOCK.read().unwrap_or_else(|e| e.into_inner());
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
    let form = cx.debug_bounds("modal-surface").unwrap();
    tap(cx, "github-branch-2");
    tap(cx, "github-preview");
    wait(cx, "github-review");
    let workspace = cx.debug_bounds("modal-surface").unwrap();
    assert!(workspace.size.width > form.size.width);
    assert!((workspace.center().x - form.center().x).abs() <= gpui::px(1.));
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
    let _font = FONT_SCALE_LOCK.read().unwrap_or_else(|e| e.into_inner());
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

#[gpui::test]
fn official_browse_reuses_listing_refreshes_explicitly_and_releases_every_read_only_snapshot(
    cx: &mut TestAppContext,
) {
    let _font = FONT_SCALE_LOCK.read().unwrap_or_else(|e| e.into_inner());
    cx.executor().allow_parking();
    let source = Arc::new(Fixture::default());
    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Marketplace,
            marketplace: Some(source.clone()),
            ..Default::default()
        },
    );
    wait(cx, "skill-card-recommended:frontend-design");
    let first = cx
        .debug_bounds("skill-card-recommended:frontend-design")
        .unwrap();
    assert_eq!(
        first.size.height,
        skillport_desktop::theme::tokens::skill_card::GRID_H
    );
    tap(cx, "market-official");
    tap(cx, "market-repo-0");
    wait(cx, "skill-card-github:microsoft/azure-skills:one");
    tap(cx, "market-back");
    tap(cx, "market-repo-0");
    wait(cx, "skill-card-github:microsoft/azure-skills:one");
    tap(cx, "market-refresh");
    wait(cx, "skill-card-github:microsoft/azure-skills:one");
    assert_eq!(
        *source.actions.lock().unwrap(),
        [
            "preview:https://github.com/microsoft/azure-skills:",
            "discard",
            "preview:https://github.com/microsoft/azure-skills:",
            "discard"
        ]
    );
}

#[gpui::test]
fn repository_rows_line_up_their_browse_buttons(cx: &mut TestAppContext) {
    let _font = FONT_SCALE_LOCK.read().unwrap_or_else(|e| e.into_inner());
    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Marketplace,
            marketplace: Some(Arc::new(Fixture::default())),
            ..Default::default()
        },
    );
    tap(cx, "market-official");
    wait(cx, "market-repo-0");
    for width in [760., 1440.] {
        cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(800.)));
        redraw(cx);
        redraw(cx);
        // The page ends its content one page margin before the window.
        let end = gpui::px(width) - skillport_desktop::theme::tokens::spacing::PAGE;
        for button in ["market-repo-0", "market-repo-1", "market-repo-2"] {
            let button = cx.debug_bounds(button).unwrap();
            assert!((button.right() - end).abs() <= gpui::px(2.), "{button:?}");
        }
    }
}

#[gpui::test]
fn skill_detail_reads_only_the_live_snapshot_and_imports_exact_selected_source(
    cx: &mut TestAppContext,
) {
    let _font = FONT_SCALE_LOCK.read().unwrap_or_else(|e| e.into_inner());
    cx.executor().allow_parking();
    let source = Arc::new(Fixture::default());
    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Marketplace,
            marketplace: Some(source.clone()),
            ..Default::default()
        },
    );
    tap(cx, "market-official");
    tap(cx, "market-repo-0");
    tap(cx, "skill-card-name-github:microsoft/azure-skills:one");
    wait(cx, "market-markdown");
    tap(cx, "market-raw");
    wait(cx, "market-source");
    assert_eq!(modal_ids(cx), ["marketplace-detail"]);
    tap(cx, "market-install");
    wait(cx, "github-review");
    assert_eq!(modal_ids(cx), ["github-import"]);
    assert!(cx.debug_bounds("market-source").is_none());
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
    assert_eq!(
        *source.actions.lock().unwrap(),
        [
            "preview:https://github.com/microsoft/azure-skills:",
            "discard",
            "preview:https://github.com/microsoft/azure-skills:",
            "discard",
            "preview:https://github.com/microsoft/azure-skills:",
            "discard"
        ]
    );
}

#[derive(Default)]
struct Community(Arc<Mutex<Vec<String>>>);
impl Source for Community {
    fn call(
        &self,
        target: String,
        request: Request,
        _events: Arc<dyn EventSink>,
    ) -> CoreFuture<Reply> {
        let log = self.0.clone();
        Box::pin(async move {
            assert_eq!(target, "local");
            let mut log = log.lock().unwrap();
            match request {
                Request::Registries => Ok(Reply::Registries(vec![])),
                Request::Search(q) => {
                    log.push(q);
                    Ok(Reply::Search(vec![
                        skillport_core::operations::marketplace::SkillsShSkill {
                            id: "external".into(),
                            source: "sample/repo".into(),
                            name: "Sample".into(),
                            skill_id: "remote".into(),
                            stars: Some(5),
                            installs: 10,
                        },
                    ]))
                }
                Request::Files(source, id) => {
                    log.push(format!("files:{source}:{id}"));
                    Ok(Reply::Files(
                        ["SKILL.md", "notes.md"]
                            .into_iter()
                            .map(|name| {
                                skillport_core::operations::marketplace::SkillsShFileEntry {
                                    name: name.into(),
                                    path: format!("remote/{name}"),
                                    is_dir: false,
                                }
                            })
                            .collect(),
                    ))
                }
                Request::Read(source, path) => {
                    log.push(format!("read:{source}:{path}"));
                    Ok(Reply::Text("---\nname: Sample\n---\n# Review".into()))
                }
                Request::InstallCommunity(source, id) => {
                    log.push(format!("add:{source}:{id}"));
                    Ok(Reply::Added("alpha-skill".into()))
                }
                _ => panic!("unexpected Marketplace request"),
            }
        })
    }
}

#[gpui::test]
fn skills_sh_can_reinstall_after_the_same_library_removes_the_import(cx: &mut TestAppContext) {
    let _font = FONT_SCALE_LOCK.read().unwrap_or_else(|e| e.into_inner());
    cx.executor().allow_parking();
    let source = Arc::new(Community::default());
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Marketplace,
            marketplace: Some(source.clone()),
            ..Default::default()
        },
    );
    tap(cx, "market-community");
    tap(cx, "market-community-query");
    cx.simulate_input("review");
    press(cx, "enter");
    tap(cx, "skill-card-skills.sh:sample/repo:remote");
    wait(cx, "market-markdown");
    tap(cx, "market-install");
    wait(cx, "market-platforms");
    h.central_empty
        .store(true, std::sync::atomic::Ordering::SeqCst);
    cx.update(|_, cx| h.central.update(cx, |m, cx| m.reload(cx)));
    support::shell::settle(cx, |cx| {
        h.central
            .read(cx)
            .library()
            .is_some_and(|lib| lib.rows.is_empty())
    });
    h.central_empty
        .store(false, std::sync::atomic::Ordering::SeqCst);
    tap(cx, "market-install");
    support::shell::settle(cx, |_| {
        source
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.starts_with("add:"))
            .count()
            == 2
    });
    wait(cx, "market-platforms");
}

#[gpui::test]
fn skills_sh_reads_selected_file_and_offers_platform_setup_for_the_returned_central_id(
    cx: &mut TestAppContext,
) {
    let _font = FONT_SCALE_LOCK.read().unwrap_or_else(|e| e.into_inner());
    cx.executor().allow_parking();
    let source = Arc::new(Community::default());
    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Marketplace,
            marketplace: Some(source.clone()),
            ..Default::default()
        },
    );
    tap(cx, "market-community");
    tap(cx, "market-community-query");
    cx.simulate_input("review");
    press(cx, "enter");
    tap(cx, "skill-card-name-skills.sh:sample/repo:remote");
    wait(cx, "market-markdown");
    tap(cx, "market-file-1");
    wait(cx, "market-markdown");
    tap(cx, "market-install");
    tap(cx, "market-platforms");
    wait(cx, "central-confirm");
    assert_eq!(
        *source.0.lock().unwrap(),
        [
            "review",
            "files:sample/repo:remote",
            "read:sample/repo:remote/SKILL.md",
            "read:sample/repo:remote/notes.md",
            "add:sample/repo:remote"
        ]
    );
}

#[derive(Default)]
struct Registry(Arc<Mutex<Vec<String>>>);
impl Source for Registry {
    fn call(&self, _: String, request: Request, _: Arc<dyn EventSink>) -> CoreFuture<Reply> {
        let log = self.0.clone();
        Box::pin(async move {
            let mut log = log.lock().unwrap();
            match request {
                Request::Registries=>Ok(Reply::Registries(vec![serde_json::from_value(serde_json::json!({
                    "id":"reg","name":"MS","url":"https://github.com/Microsoft/Azure-Skills.git/","is_enabled":true,"is_builtin":true,"source_type":"github","created_at":"","last_sync_status":"ok"
                })).unwrap()])),
                Request::Cached(id)=>{
                    log.push(id);
                    Ok(Reply::Cached(vec![serde_json::from_value(serde_json::json!({
                        "id":"reg::alpha-skill","registry_id":"reg","name":"Example","download_url":"untrusted","is_installed":false,"synced_at":""
                    })).unwrap()]))
                }
                Request::InstallRegistry(id,skill)=>{
                    log.push(id);
                    Ok(Reply::Added(skill))
                }
                _=>panic!("registry entries must keep the registry key"),
            }
        })
    }
}
#[gpui::test]
fn registered_repository_uses_cache_key_and_install_instead_of_direct_preview(
    cx: &mut TestAppContext,
) {
    let _font = FONT_SCALE_LOCK.read().unwrap_or_else(|e| e.into_inner());
    cx.executor().allow_parking();
    let source = Arc::new(Registry::default());
    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Marketplace,
            marketplace: Some(source.clone()),
            ..Default::default()
        },
    );
    tap(cx, "market-official");
    tap(cx, "market-repo-0");
    tap(cx, "skill-card-action-registry:reg::alpha-skill-0");
    wait(cx, "market-platforms");
    assert_eq!(*source.0.lock().unwrap(), ["reg", "reg::alpha-skill"]);
}

#[gpui::test]
fn explanations_are_explicit_and_never_follow_a_different_preview_skill(cx: &mut TestAppContext) {
    let _font = FONT_SCALE_LOCK.read().unwrap_or_else(|e| e.into_inner());
    cx.executor().allow_parking();
    let source = Arc::new(Fixture::default());
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            marketplace: Some(source),
            ..Default::default()
        },
    );
    let intent = skillport_core::services::deep_link::parse_import_deep_link(
        "skillport://import?source=https%3A%2F%2Fgithub.com%2Fsample%2Ftools",
    )
    .unwrap();
    h.intents.update(cx, |m, cx| m.deliver(&intent, cx));
    tap(cx, "github-preview");
    tap(cx, "market-ai");
    wait(cx, "market-ai-summary");
    tap(cx, "github-skill-1");
    wait(cx, "market-ai");
    assert!(cx.debug_bounds("market-ai-summary").is_none());
}

#[gpui::test]
fn editing_a_preview_releases_the_snapshot_before_submitting_a_new_branch(cx: &mut TestAppContext) {
    let _font = FONT_SCALE_LOCK.read().unwrap_or_else(|e| e.into_inner());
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
    tap(cx, "github-edit");
    wait(cx, "github-input");
    assert_eq!(source.actions.lock().unwrap().last().unwrap(), "discard");
    tap(cx, "github-branch-1");
    tap(cx, "github-preview");
    wait(cx, "github-review");
    assert_eq!(
        source.actions.lock().unwrap().last().unwrap(),
        "preview:https://github.com/sample/tools:main"
    );
}

#[gpui::test]
fn marketplace_detail_modal_aligns_1320x860_glass_cards_and_narrow_bounds(cx: &mut TestAppContext) {
    let _font = FONT_SCALE_LOCK.write().unwrap_or_else(|e| e.into_inner());
    use skillport_desktop::theme::{
        self,
        tokens::{size as token_size, Mode},
        typography::{FontPreference, FontScale},
        Appearance,
    };
    cx.executor().allow_parking();
    let source = Arc::new(Fixture::default());
    let (_h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            start: Route::Marketplace,
            marketplace: Some(source),
            ..Default::default()
        },
    );
    cx.update(|_, cx| {
        theme::set_appearance(
            Appearance {
                backdrop: skillport_desktop::platform::material::Backdrop::Opaque,
                mode: Mode::Dark,
            },
            cx,
        )
    });
    cx.simulate_resize(gpui::size(gpui::px(1920.), gpui::px(1080.)));
    tap(cx, "market-official");
    tap(cx, "market-repo-0");
    tap(cx, "skill-card-name-github:microsoft/azure-skills:one");
    wait(cx, "market-markdown");

    let surface = cx.debug_bounds("modal-surface").unwrap();
    assert!(
        (surface.size.width - token_size::DETAIL_DIALOG_W).abs() <= gpui::px(1.)
            && (surface.size.height - token_size::DETAIL_DIALOG_H).abs() <= gpui::px(1.),
        "marketplace detail modal must clamp to 1320x860 at 1920x1080: {surface:?}"
    );
    let tokens = theme::Appearance {
        backdrop: skillport_desktop::platform::material::Backdrop::Opaque,
        mode: Mode::Dark,
    }
    .tokens();
    let want_hairline = gpui::Hsla::from(tokens.surface_hairline(tokens.dialog_ground()));
    let card_hairlines = cx.update(|w, _| {
        w.painted_quads()
            .iter()
            .filter(|q| q.border_color == want_hairline)
            .count()
    });
    assert!(
        card_hairlines >= 2,
        "reader and metadata cards must paint surface_hairline(dialog_ground()), found {card_hairlines}"
    );
    assert!(cx.debug_bounds("market-reader-card").is_some());

    for percent in [80_u16, 100_u16, 150_u16] {
        cx.update(|_, cx| {
            theme::set_font_preference(
                FontPreference {
                    scale: FontScale::from_percent(percent).unwrap(),
                    ..Default::default()
                },
                cx,
            )
        });
        for (vw, vh) in [(760., 480.), (1024., 640.)] {
            cx.simulate_resize(gpui::size(gpui::px(vw), gpui::px(vh)));
            redraw(cx);
            let modal = cx.debug_bounds("modal-surface").unwrap();
            let reader = cx.debug_bounds("market-reader-card").unwrap();
            assert!(
                reader.right() <= modal.right() + gpui::px(1.)
                    && reader.size.width > gpui::px(100.),
                "{percent}% {vw}x{vh}: reader overflows modal: reader={reader:?}, modal={modal:?}"
            );
        }
    }
    cx.update(|_, cx| theme::set_font_preference(FontPreference::default(), cx));
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}
