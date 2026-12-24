//! A platform page over an isolated database and redirected agent folders.
//! The sidebar reads its counts from the same database as the page.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use gpui::{TestAppContext, VisualTestContext};
use skillport_core::db::DbPool;
use skillport_core::targets::TargetSummary;
use skillport_core::{db, paths, runtime, test_support};
use skillport_desktop::core_state::CoreState;
use skillport_desktop::models::core_future::CoreFuture;
use skillport_desktop::models::detail::DetailServices;
use skillport_desktop::models::platforms::{
    CorePlatformSource, PlatformPhase, PlatformSnapshot, PlatformSource,
};
use skillport_desktop::models::target::TargetSource;
use skillport_desktop::shell::route::Route;

use super::support::shell::{mount_shell_with, Harness, ShellOptions, Targets};
use super::support::ui::{accessible_tree, press, redraw};

/// How long the core runtime may take on a busy machine. Only a failing test
/// waits this long.
pub const DEADLINE: Duration = Duration::from_secs(180);

/// Draw frames until `done` holds.
#[track_caller]
pub fn until(
    cx: &mut VisualTestContext,
    what: &str,
    done: impl FnMut(&mut VisualTestContext) -> bool,
) {
    assert!(becomes(cx, done), "never happened: {what}");
}

/// `assert!` for something the page shows once its data arrived.
macro_rules! eventually {
    ($cx:ident, $holds:expr $(,)?) => {
        eventually!($cx, $holds, "{}", stringify!($holds))
    };
    ($cx:ident, $holds:expr, $($why:tt)+) => {
        let shown = $crate::fixture::becomes($cx, |$cx| $holds);
        assert!(shown, $($why)+);
    };
}
pub(crate) use eventually;

/// `assert_eq!` for something the page shows once its data arrived.
macro_rules! eventually_eq {
    ($cx:ident, $actual:expr, $expected:expr $(,)?) => {
        eventually_eq!($cx, $actual, $expected, "{}", stringify!($actual))
    };
    ($cx:ident, $actual:expr, $expected:expr, $($why:tt)+) => {
        let expected = $expected;
        let mut last = None;
        $crate::fixture::becomes($cx, |$cx| {
            let actual = $actual;
            let equal = actual == expected;
            last = Some(actual);
            equal
        });
        assert_eq!(last.unwrap(), expected, $($why)+);
    };
}
pub(crate) use eventually_eq;

/// Whether `done` holds before the deadline.
pub fn becomes(
    cx: &mut VisualTestContext,
    mut done: impl FnMut(&mut VisualTestContext) -> bool,
) -> bool {
    let start = Instant::now();
    loop {
        redraw(cx);
        if done(cx) {
            return true;
        }
        if start.elapsed() >= DEADLINE {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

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

/// Holds a target switch back until the test lets it finish.
#[derive(Default)]
struct Switches {
    targets: Targets,
    held: Arc<AtomicBool>,
}

impl TargetSource for Switches {
    fn list(&self) -> CoreFuture<Vec<TargetSummary>> {
        self.targets.list()
    }

    fn activate(&self, target: String) -> CoreFuture<TargetSummary> {
        let held = self.held.clone();
        let activate = self.targets.activate(target);
        Box::pin(async move {
            while held.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            activate.await
        })
    }

    fn probe_ssh(&self, target: String) -> CoreFuture<bool> {
        self.targets.probe_ssh(target)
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
    /// While set, a target switch that began does not finish.
    pub hold_switch: Arc<AtomicBool>,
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
        ready(&self.h, cx);
        block(change(self.seed.clone()));
        self.h.platforms.update(cx, |model, cx| model.rescan(cx));
        ready(&self.h, cx);
    }

    /// Switch to `target` and wait until it is the active one.
    pub fn switch(&self, cx: &mut VisualTestContext, target: &str) {
        self.h
            .target
            .update(cx, |model, cx| model.switch(target, cx));
        until(cx, "the target switch", |cx| {
            self.h.target.read_with(cx, |model, _| {
                let state = model.state();
                state.active().id == target && state.switching().is_none()
            })
        });
    }
}

/// Run `work` on the core runtime. GPUI's `block_test` gives up after 15
/// seconds, which seeding takes on a busy machine.
pub fn block<T: Send + 'static>(work: impl std::future::Future<Output = T> + Send + 'static) -> T {
    let (done, result) = std::sync::mpsc::channel();
    let _work = runtime::spawn(async move { done.send(work.await).ok() });
    result
        .recv_timeout(DEADLINE)
        .expect("the core work ends without a panic")
}

/// Wait until the platform page has read its rows and nothing runs any more.
/// The header's refresh button is disabled exactly while the page is busy; in
/// the folded header only the shared models tell.
#[track_caller]
pub fn ready(h: &Harness, cx: &mut VisualTestContext) {
    until(cx, "the platform page is loaded and idle", |cx| {
        let idle = cx.update(|_, cx| {
            let platforms = h.platforms.read(cx);
            matches!(platforms.phase(), PlatformPhase::Ready)
                && !platforms.is_refreshing()
                && !h.central.read(cx).mutating()
                && h.target.read(cx).state().switching().is_none()
        });
        // The tree below is of this frame, drawn from the state just read.
        idle && if clickable(cx, "Refresh") {
            shown(cx, "platform-refresh")
        } else {
            shown(cx, "platform-more")
        }
    });
}

/// Whether a button with this name takes clicks: a disabled one does not.
fn clickable(cx: &mut VisualTestContext, label: &str) -> bool {
    tree(cx)["nodes"].as_object().unwrap().values().any(|node| {
        let aria = &node["aria"];
        aria["role"] == "Button"
            && aria["label"] == label
            && aria["on_action"]
                .as_array()
                .is_some_and(|actions| actions.iter().any(|action| action == "Click"))
    })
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
    let (state, seed) = block(async move {
        let state = test_support::app_state(test_support::mem_pool().await);
        for agent in db::get_all_agents(&state.db).await.unwrap() {
            let folder = root.join(&agent.id);
            test_support::set_agent_dir(&state.db, &agent.id, &folder).await;
        }
        let db = state.db.clone();
        (state, Arc::new(Seed { db, root }))
    });
    block(fill(seed.clone()));
    assert!(core.install(state));
    let switches = Switches::default();
    let hold_switch = switches.held.clone();
    let (h, cx) = mount_shell_with(
        cx,
        ShellOptions {
            central_core: Some(core.clone()),
            platform_source: Some(Arc::new(Seeded(CorePlatformSource::new(core.clone())))),
            target_source: Some(Arc::new(switches)),
            patience: DEADLINE,
            ..Default::default()
        },
    );
    until(cx, "the Central library is read", |cx| {
        h.central
            .read_with(cx, |model, _| model.library().is_some())
    });
    cx.simulate_accessibility_activation();
    let page = Page {
        h,
        seed,
        hold_switch,
        core,
        _dir: dir,
    };
    go(&page, cx, Route::Platform(route.to_owned().into()));
    (page, cx)
}

/// Show `route`; a platform page is loaded when this returns.
pub fn go(page: &Page, cx: &mut VisualTestContext, route: Route) {
    let platform = matches!(route, Route::Platform(_));
    page.h.view.update(cx, |view, cx| view.navigate(route, cx));
    redraw(cx);
    if platform {
        ready(&page.h, cx);
    }
}

fn tree(cx: &mut VisualTestContext) -> serde_json::Value {
    redraw(cx);
    let tree = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("accessibility tree is active");
    accessible_tree(&tree)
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
    redraw(cx);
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
