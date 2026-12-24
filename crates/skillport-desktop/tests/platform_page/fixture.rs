//! A platform page over an isolated database and redirected agent folders.
//! The sidebar reads its counts from the same database as the page.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use gpui::{TestAppContext, VisualTestContext};
use skillport_core::db::DbPool;
use skillport_core::{db, paths, runtime, test_support};
use skillport_desktop::core_state::CoreState;
use skillport_desktop::models::core_future::CoreFuture;
use skillport_desktop::models::detail::DetailServices;
use skillport_desktop::models::platforms::{CorePlatformSource, PlatformSnapshot, PlatformSource};
use skillport_desktop::shell::route::Route;

use super::support::shell::{mount_shell_with, settle, Harness, ShellOptions};
use super::support::ui::{press, redraw};

/// The app data folder of this test process. It can be redirected only once and
/// only before anything reads it, so every test of the page calls this first.
pub fn app_dir() -> &'static tempfile::TempDir {
    static APP: OnceLock<tempfile::TempDir> = OnceLock::new();
    APP.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        paths::set_app_data_dir_override(dir.path()).unwrap();
        dir
    })
}

/// The production snapshot; the scan would replace the seeded observations.
struct Seeded(CorePlatformSource);

impl PlatformSource for Seeded {
    fn snapshot(&self) -> CoreFuture<PlatformSnapshot> {
        self.0.snapshot()
    }

    fn scan(&self) -> CoreFuture<()> {
        Box::pin(async { Ok(()) })
    }
}

pub struct Seed {
    pub db: DbPool,
    pub root: PathBuf,
}

/// What a platform observes in one folder.
pub struct Observed<'a> {
    pub agent: &'a str,
    pub row: &'a str,
    pub skill: &'a str,
    pub kind: &'a str,
    pub read_only: bool,
    /// Folder below the test root that holds the source.
    pub source: &'a str,
    pub link: &'a str,
}

impl Default for Observed<'_> {
    fn default() -> Self {
        Self {
            agent: "claude-code",
            row: "",
            skill: "",
            kind: "user",
            read_only: false,
            source: "claude-code",
            link: "copy",
        }
    }
}

impl Seed {
    pub fn folder(&self, source: &str, row: &str) -> PathBuf {
        self.root.join(source).join(row)
    }

    pub async fn observe(&self, seen: Observed<'_>) {
        let folder = self.folder(seen.source, seen.row);
        let file = test_support::write_skill_md(&folder, seen.skill, Some(seen.row));
        db::upsert_agent_skill_observation(
            &self.db,
            &db::AgentSkillObservation {
                row_id: seen.row.into(),
                agent_id: seen.agent.into(),
                skill_id: seen.skill.into(),
                name: seen.skill.into(),
                description: Some(seen.row.into()),
                file_path: file.join("SKILL.md").to_string_lossy().into(),
                dir_path: folder.to_string_lossy().into(),
                source_kind: seen.kind.into(),
                source_root: self.root.join(seen.source).to_string_lossy().into(),
                link_type: seen.link.into(),
                symlink_target: None,
                is_read_only: seen.read_only,
                scanned_at: "2026-10-01".into(),
                fs_created_at: None,
                fs_updated_at: None,
            },
        )
        .await
        .unwrap();
    }

    /// A writable skill of `claude-code`.
    pub async fn user(&self, row: &str, skill: &str) {
        self.observe(Observed {
            row,
            skill,
            ..Default::default()
        })
        .await;
    }

    /// A read-only skill from `org/<package>`.
    pub async fn plugin(&self, row: &str, skill: &str, package: &str) {
        self.observe(Observed {
            row,
            skill,
            kind: "plugin",
            read_only: true,
            source: &format!("plugins/cache/org/{package}/1.0"),
            ..Default::default()
        })
        .await;
    }

    pub async fn central(&self, id: &str) {
        test_support::seed_central_skill(&self.db, &self.root.join("central").join(id), id, id)
            .await;
    }

    /// Only an installation record: these rows have no source kind.
    pub async fn install(&self, agent: &str, skill: &str, link: &str) {
        self.central(skill).await;
        let folder = self.root.join(agent).join(skill);
        test_support::write_skill_md(&folder, skill, Some(skill));
        db::upsert_skill_installation(
            &self.db,
            &db::SkillInstallation {
                skill_id: skill.into(),
                agent_id: agent.into(),
                installed_path: folder.to_string_lossy().into(),
                link_type: link.into(),
                symlink_target: None,
                created_at: "2026-10-01".into(),
            },
        )
        .await
        .unwrap();
    }

    pub async fn repository(&self, id: &str, name: &str, skills: &[&str]) {
        let slug = name.split_once('/');
        db::create_or_update_skill_repository(
            &self.db,
            Some(id),
            name,
            if slug.is_some() { "github" } else { "local" },
            slug.map(|(owner, _)| owner),
            slug.map(|(_, repo)| repo),
            None,
            None,
            false,
        )
        .await
        .unwrap();
        let skills: Vec<String> = skills.iter().map(|skill| skill.to_string()).collect();
        db::assign_skills_to_repository(&self.db, id, &skills, None)
            .await
            .unwrap();
    }
}

/// Keeps the folders alive as long as the page.
pub struct Page {
    pub h: Harness,
    pub seed: Arc<Seed>,
    core: CoreState,
    _dir: tempfile::TempDir,
}

impl Page {
    pub fn root(&self) -> &Path {
        &self.seed.root
    }

    /// Let cards open their detail on the seeded database.
    pub fn install_details(&self, cx: &mut VisualTestContext) {
        cx.update(|_, cx| {
            DetailServices::install(
                self.core.clone(),
                self.h.platforms.clone(),
                self.h.central.clone(),
                self.h.target.clone(),
                cx,
            )
        });
    }

    /// Change the database, then refresh the sidebar and the page.
    pub fn change<F>(&self, cx: &mut VisualTestContext, change: impl FnOnce(Arc<Seed>) -> F)
    where
        F: std::future::Future<Output = ()> + Send + 'static,
    {
        block(cx, change(self.seed.clone()));
        self.h.platforms.update(cx, |model, cx| model.rescan(cx));
        settle(cx, |cx| !self.h.platforms.read(cx).is_refreshing());
        rest(cx);
    }
}

pub fn block<T: Send + 'static>(
    cx: &TestAppContext,
    work: impl std::future::Future<Output = T> + Send + 'static,
) -> T {
    cx.foreground_executor()
        .block_test(runtime::spawn(work))
        .unwrap()
}

/// Let the page read its rows and lay them out.
pub fn rest(cx: &mut VisualTestContext) {
    for _ in 0..30 {
        redraw(cx);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Mount the shell on the page of `route` after `fill` seeded the database.
pub fn open<'a, F>(
    cx: &'a mut TestAppContext,
    route: &str,
    fill: impl FnOnce(Arc<Seed>) -> F,
) -> (Page, &'a mut VisualTestContext)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    cx.executor().allow_parking();
    app_dir();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let core = CoreState::pending();
    let (state, seed) = block(cx, async move {
        let state = test_support::app_state(test_support::mem_pool().await);
        for agent in db::get_all_agents(&state.db).await.unwrap() {
            let folder = root.join(&agent.id);
            test_support::set_agent_dir(&state.db, &agent.id, &folder).await;
        }
        let db = state.db.clone();
        (state, Arc::new(Seed { db, root }))
    });
    block(cx, fill(seed.clone()));
    assert!(core.install(state));
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core.clone()),
            platform_source: Some(Arc::new(Seeded(CorePlatformSource::new(core.clone())))),
            ..Default::default()
        },
    );
    settle(cx, |cx| h.central.read(cx).library().is_some());
    cx.simulate_accessibility_activation();
    let page = Page {
        h,
        seed,
        core,
        _dir: dir,
    };
    go(&page, cx, Route::Platform(route.to_owned().into()));
    (page, cx)
}

pub fn go(page: &Page, cx: &mut VisualTestContext, route: Route) {
    page.h.view.update(cx, |view, cx| view.navigate(route, cx));
    rest(cx);
}

fn tree(cx: &mut VisualTestContext) -> serde_json::Value {
    redraw(cx);
    let tree = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("accessibility tree is active");
    serde_json::from_str(&tree).unwrap()
}

/// `(role, label, selected)` of every node on the page.
pub fn nodes(cx: &mut VisualTestContext) -> Vec<(String, String, bool)> {
    tree(cx)["nodes"]
        .as_object()
        .unwrap()
        .values()
        .map(|node| &node["aria"])
        .map(|aria| {
            let text = |key| aria[key].as_str().unwrap_or_default().to_owned();
            (
                text("role"),
                text("label"),
                aria["selected"].as_bool() == Some(true),
            )
        })
        .collect()
}

/// Press Tab until the control with this accessible name has the focus.
pub fn tab_to(cx: &mut VisualTestContext, label: &str) {
    for _ in 0..80 {
        press(cx, "tab");
        let tree = tree(cx);
        let focus = tree["gpui_focus"].as_str().unwrap_or_default();
        if tree["nodes"][focus]["aria"]["label"].as_str() == Some(label) {
            return;
        }
    }
    panic!("Tab never reached {label:?}");
}

pub fn has_label(cx: &mut VisualTestContext, label: &str) -> bool {
    nodes(cx).iter().any(|(_, name, _)| name == label)
}

/// The skill tabs of the page, the open one marked with `*`.
pub fn tabs(cx: &mut VisualTestContext) -> Vec<String> {
    let mut tabs: Vec<_> = nodes(cx)
        .into_iter()
        .filter(|(role, label, _)| role == "Tab" && !["List", "Grid"].contains(&label.as_str()))
        .map(|(_, label, selected)| format!("{label}{}", if selected { "*" } else { "" }))
        .collect();
    tabs.sort();
    tabs
}

/// Which of `keys` have a card on screen.
pub fn cards<'a>(cx: &mut VisualTestContext, keys: &[&'a str]) -> Vec<&'a str> {
    rest(cx);
    keys.iter()
        .copied()
        .filter(|key| shown(cx, &format!("skill-card-{key}")))
        .collect()
}

pub fn shown(cx: &mut VisualTestContext, tag: &str) -> bool {
    cx.debug_bounds(tag_of(tag)).is_some()
}

pub fn tag_of(tag: &str) -> &'static str {
    Box::leak(tag.to_owned().into_boxed_str())
}
