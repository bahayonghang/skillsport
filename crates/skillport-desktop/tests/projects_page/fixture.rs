//! A project on disk behind the real core, opened in the real shell. The
//! gate holds writes back so a test can look at the page meanwhile.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use gpui::{Bounds, Pixels, TestAppContext, VisualTestContext};
use skillport_core::db::DbPool;
use skillport_core::ipc_error::IpcError;
use skillport_core::services::agents::AgentWithStatus;
use skillport_core::services::projects::{
    add_project_impl, get_project_skill_layout_impl, install_skill_to_project_impl,
    rescan_project_impl, ProjectDto, ProjectSkillLayout, ProjectSkillOrigin, SkillLocationId,
};
use skillport_core::{db, events::NoopEventSink, paths, runtime, test_support};
use skillport_desktop::core_state::CoreState;
use skillport_desktop::models::core_future::CoreFuture;
use skillport_desktop::models::detail::DetailServices;
use skillport_desktop::models::platforms::{PlatformSnapshot, PlatformSource};
use skillport_desktop::models::projects::{
    Change, Changed, CoreProjectsSource, Details, Preview, ProjectsSource,
};
use skillport_desktop::models::settings::ListPage;
use skillport_desktop::shell::route::Route;
use skillport_desktop::ui::skill_card::Presentation;

use crate::support::shell::{mount_shell_with, settle_for, Harness, ShellOptions};
use crate::support::ui::{accessible_tree, click, modal_ids, press, redraw};

/// How long something that must happen may take: these tests share the machine
/// with others, so this is no measure of speed.
const PATIENCE: Duration = Duration::from_secs(180);

/// Counts a request once it is over, answered or dropped.
struct Over(Arc<Gate>, fn(&Gate) -> &Mutex<usize>);

impl Drop for Over {
    fn drop(&mut self) {
        *self.1(&self.0).lock().unwrap() += 1;
    }
}

/// The core's writes, held back or failing on request.
pub struct Gate {
    inner: CoreProjectsSource,
    open: Mutex<bool>,
    error: Mutex<Option<IpcError>>,
    /// Skills that cannot be written to a directory.
    broken: Mutex<Vec<(&'static str, &'static str)>>,
    /// Every write to a location: the skill and its place in the project.
    log: Mutex<Vec<String>>,
    pub writes: Mutex<usize>,
    written: Mutex<usize>,
    /// Lists and layouts asked for, and those that are over.
    reads: Mutex<usize>,
    read: Mutex<usize>,
    /// Layouts are not answered while this is set.
    reads_held: Mutex<bool>,
    /// The next pin fails.
    pin_error: Mutex<Option<IpcError>>,
    /// A scan of this project runs until it is told to fail.
    lost_scan: Mutex<Option<String>>,
    /// Previews asked for, and how many of them may be answered.
    previews: Mutex<usize>,
    answers: Mutex<usize>,
    previewed: Mutex<usize>,
}

impl Gate {
    /// Previews asked for from now on get no answer.
    pub fn hold_previews(&self) {
        *self.answers.lock().unwrap() = *self.previews.lock().unwrap();
    }

    pub fn answer_previews(&self) {
        *self.answers.lock().unwrap() = usize::MAX;
    }

    pub fn previews(&self) -> usize {
        *self.previews.lock().unwrap()
    }

    pub fn hold(&self) {
        *self.open.lock().unwrap() = false;
    }

    pub fn release(&self) {
        *self.open.lock().unwrap() = true;
    }

    /// Whether layouts asked for from now on stay unanswered.
    pub fn hold_reads(&self, held: bool) {
        *self.reads_held.lock().unwrap() = held;
    }

    pub fn fail_next_pin(&self, message: &'static str) {
        *self.pin_error.lock().unwrap() = Some(IpcError::new("input.invalid", message, true));
    }

    /// Scans of `project` run until [`Self::fail_scan`], whatever else is held.
    pub fn lose_scan(&self, project: &str) {
        *self.lost_scan.lock().unwrap() = Some(project.to_owned());
    }

    pub fn fail_scan(&self) {
        *self.lost_scan.lock().unwrap() = None;
    }

    /// Whether everything that was asked for is over.
    fn idle(&self) -> bool {
        let count = |counter: &Mutex<usize>| *counter.lock().unwrap();
        count(&self.previewed) == self.previews()
            && self.answered() == self.writes()
            && count(&self.read) == count(&self.reads)
    }

    fn reading<T: 'static>(self: &Arc<Self>, read: CoreFuture<T>) -> CoreFuture<T> {
        *self.reads.lock().unwrap() += 1;
        let over = Over(self.clone(), |gate| &gate.read);
        Box::pin(async move {
            let _over = over;
            read.await
        })
    }

    pub fn fail_next(&self, message: &'static str) {
        *self.error.lock().unwrap() = Some(IpcError::new("input.invalid", message, true));
    }

    /// From now on only these pairs of a skill and a directory fail.
    pub fn break_only(&self, broken: &[(&'static str, &'static str)]) {
        *self.broken.lock().unwrap() = broken.to_vec();
        self.log.lock().unwrap().clear();
    }

    /// The writes to locations since the last [`Self::break_only`], sorted.
    pub fn log(&self) -> Vec<String> {
        let mut log = self.log.lock().unwrap().clone();
        log.sort();
        log
    }

    /// Note a write to a location; the error if it is a broken one.
    fn note(&self, change: &Change) -> Option<IpcError> {
        let (verb, skill, places): (_, _, Vec<&str>) = match change {
            Change::InstallAt { skill, target, .. } => ("install", skill, vec![target.as_str()]),
            Change::RemoveLocations { skill, seen, .. } => (
                "remove",
                skill,
                seen.iter().map(|seen| seen.location.as_str()).collect(),
            ),
            _ => return None,
        };
        let mut failed = None;
        for place in places {
            let place = place.replace('\\', "/");
            let place = place
                .rsplit("/workspace/")
                .next()
                .unwrap_or(&place)
                .to_owned();
            let broken = self.broken.lock().unwrap();
            if broken
                .iter()
                .any(|(s, dir)| s == skill && place.starts_with(dir))
            {
                failed = Some(IpcError::new("input.invalid", "The disk is full.", true));
            }
            self.log
                .lock()
                .unwrap()
                .push(format!("{verb} {skill} {place}"));
        }
        failed
    }

    /// Writes that are over.
    pub fn answered(&self) -> usize {
        *self.written.lock().unwrap()
    }

    pub fn writes(&self) -> usize {
        *self.writes.lock().unwrap()
    }
}

/// The source the shell gets; the test keeps the gate.
pub struct Gated(pub Arc<Gate>);

impl ProjectsSource for Gated {
    fn list(&self) -> CoreFuture<Vec<ProjectDto>> {
        self.0.reading(self.0.inner.list())
    }
    fn set_pinned(&self, id: String, pinned: bool) -> CoreFuture<()> {
        match self.0.pin_error.lock().unwrap().take() {
            Some(error) => Box::pin(async move { Err(error) }),
            None => self.0.inner.set_pinned(id, pinned),
        }
    }
    fn rescan(&self, id: String) -> CoreFuture<u32> {
        let gate = self.0.clone();
        let lost = gate.lost_scan.lock().unwrap().as_ref() == Some(&id);
        Box::pin(async move {
            if lost {
                while gate.lost_scan.lock().unwrap().is_some() {
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
                return Err(IpcError::new("input.invalid", "The drive is gone.", true));
            }
            while !*gate.open.lock().unwrap() {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            gate.inner.rescan(id).await
        })
    }
    fn details(&self, id: String) -> CoreFuture<Details> {
        let gate = self.0.clone();
        self.0.reading(Box::pin(async move {
            while *gate.reads_held.lock().unwrap() {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            gate.inner.details(id).await
        }))
    }
    fn preview(&self, id: String, location: SkillLocationId) -> CoreFuture<Preview> {
        let gate = self.0.clone();
        let mine = {
            let mut previews = gate.previews.lock().unwrap();
            *previews += 1;
            *previews
        };
        let over = Over(gate.clone(), |gate| &gate.previewed);
        Box::pin(async move {
            let _over = over;
            let read = gate.inner.preview(id, location).await;
            while *gate.answers.lock().unwrap() < mine {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            read
        })
    }
    fn change(&self, change: Change) -> CoreFuture<Changed> {
        let gate = self.0.clone();
        *gate.writes.lock().unwrap() += 1;
        let over = Over(gate.clone(), |gate| &gate.written);
        Box::pin(async move {
            let _over = over;
            while !*gate.open.lock().unwrap() {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            if let Some(error) = gate.error.lock().unwrap().take() {
                return Err(error);
            }
            if let Some(error) = gate.note(&change) {
                return Err(error);
            }
            gate.inner.change(change).await
        })
    }
}

/// The core's platforms without the scan of their global directories.
struct Agents(DbPool);

impl PlatformSource for Agents {
    fn snapshot(&self) -> CoreFuture<PlatformSnapshot> {
        let db = self.0.clone();
        Box::pin(async move {
            let agents = db::get_all_agents(&db).await.unwrap().into_iter();
            Ok(PlatformSnapshot {
                agents: agents
                    .map(|agent| AgentWithStatus {
                        id: agent.id,
                        display_name: agent.display_name,
                        category: agent.category,
                        global_skills_dir: agent.global_skills_dir,
                        project_skills_dir: agent.project_skills_dir,
                        icon_name: agent.icon_name,
                        is_detected: true,
                        is_builtin: agent.is_builtin,
                        is_enabled: agent.is_enabled,
                    })
                    .collect(),
                counts: [("central".to_owned(), 0)].into(),
                ..PlatformSnapshot::default()
            })
        })
    }

    fn scan(&self) -> CoreFuture<()> {
        Box::pin(async { Ok(()) })
    }
}

pub struct Fixture {
    dir: tempfile::TempDir,
    db: DbPool,
    core: CoreState,
    pub id: String,
    root: PathBuf,
    pub gate: Arc<Gate>,
}

/// The app data directory of the whole test process, never the user's.
fn isolate() {
    static DIR: OnceLock<tempfile::TempDir> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        paths::set_app_data_dir_override(dir.path()).unwrap();
        dir
    });
}

pub fn block<T: Send + 'static>(
    cx: &TestAppContext,
    task: impl std::future::Future<Output = T> + Send + 'static,
) -> T {
    let (reply, answer) = std::sync::mpsc::channel();
    let _work = runtime::spawn(async move { reply.send(task.await).ok() });
    // Not `block_test`: that gives up after 15 seconds.
    let answer = answer.recv_timeout(PATIENCE).expect("the core answers");
    cx.run_until_parked();
    answer
}

impl Fixture {
    /// A project without skills, and `central` skills in Central.
    pub fn new(cx: &mut TestAppContext, central: &[&str]) -> Self {
        isolate();
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("workspace");
        std::fs::create_dir(&root).unwrap();
        let central_dir = dir.path().join("central");
        std::fs::create_dir(&central_dir).unwrap();
        let folder = central_dir.clone();
        let state = block(cx, async move {
            let state = test_support::app_state(test_support::mem_pool().await);
            test_support::set_agent_dir(&state.db, "central", &folder).await;
            state
        });
        // One wait each: together many skills can take a busy machine longer
        // than one wait allows.
        for skill in central {
            let (db, skill) = (state.db.clone(), skill.to_string());
            let folder = central_dir.join(&skill);
            block(cx, async move {
                let about = format!("About {skill}");
                test_support::seed_central_skill(&db, &folder, &skill, &about).await;
            });
        }
        let db = state.db.clone();
        let (id, root) = block(cx, async move {
            let project = add_project_impl(&db, &root.to_string_lossy())
                .await
                .unwrap();
            (project.id, PathBuf::from(project.path))
        });
        let db = state.db.clone();
        let core = CoreState::pending();
        assert!(core.install(state));
        let gate = Arc::new(Gate {
            inner: CoreProjectsSource::new(core.clone(), Arc::new(NoopEventSink)),
            open: Mutex::new(true),
            error: Mutex::new(None),
            broken: Mutex::new(vec![]),
            log: Mutex::new(vec![]),
            writes: Mutex::new(0),
            written: Mutex::new(0),
            reads: Mutex::new(0),
            read: Mutex::new(0),
            reads_held: Mutex::new(false),
            pin_error: Mutex::new(None),
            lost_scan: Mutex::new(None),
            previews: Mutex::new(0),
            answers: Mutex::new(usize::MAX),
            previewed: Mutex::new(0),
        });
        Self {
            dir,
            db,
            core,
            id,
            root,
            gate,
        }
    }

    /// A path inside the project.
    pub fn path(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    pub fn central(&self, skill: &str) -> PathBuf {
        self.dir.path().join("central").join(skill)
    }

    /// A directory next to the project.
    pub fn outside(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// Another project next to this one.
    pub fn other_project(&self, cx: &TestAppContext) -> String {
        let (db, root) = (self.db.clone(), self.outside("other"));
        std::fs::create_dir(&root).unwrap();
        block(cx, async move {
            let project = add_project_impl(&db, &root.to_string_lossy()).await;
            project.unwrap().id
        })
    }

    pub fn install(&self, cx: &TestAppContext, skill: &str, agent: &str, method: &str) {
        let (db, id) = (self.db.clone(), self.id.clone());
        let [skill, agent, method] = [skill, agent, method].map(ToOwned::to_owned);
        block(cx, async move {
            install_skill_to_project_impl(&db, &id, &skill, &agent, &method)
                .await
                .unwrap();
        });
    }

    pub fn enable(&self, cx: &TestAppContext, agent: &str, enabled: bool) {
        let (db, agent) = (self.db.clone(), agent.to_owned());
        block(cx, async move {
            db::update_agent_enabled(&db, &agent, enabled)
                .await
                .unwrap();
        });
    }

    /// Send every platform's own directory into the fixture: whatever is
    /// installed for real then stays in it.
    pub fn redirect_platforms(&self, cx: &TestAppContext) {
        let (db, root) = (self.db.clone(), self.outside("platforms"));
        block(cx, async move {
            for agent in db::get_all_agents(&db).await.unwrap() {
                if agent.id != "central" {
                    test_support::set_agent_dir(&db, &agent.id, &root.join(&agent.id)).await;
                }
            }
        });
    }

    pub fn rescan(&self, cx: &TestAppContext) {
        let (db, id) = (self.db.clone(), self.id.clone());
        block(cx, async move {
            rescan_project_impl(&db, &id).await.unwrap();
        });
    }

    pub fn layout(&self, cx: &TestAppContext) -> ProjectSkillLayout {
        let (db, id) = (self.db.clone(), self.id.clone());
        block(cx, async move {
            get_project_skill_layout_impl(&db, &id).await.unwrap()
        })
    }

    /// Everything the page asked for is over, and what it brought has reached
    /// the page: what is not there now does not come any more.
    #[track_caller]
    pub fn arrive(&self, cx: &mut VisualTestContext) {
        // The reply of a task that is over is sent right after it, and can
        // make the page ask for more.
        let mut quiet = 0;
        until(cx, "everything is answered", |cx| {
            block(cx, async {});
            quiet = if self.gate.idle() { quiet + 1 } else { 0 };
            quiet == 3
        });
        redraw(cx);
    }

    /// Recorded skill directories relative to the project, sorted.
    pub fn recorded(&self, cx: &TestAppContext) -> Vec<String> {
        let root = paths::normalize_stored_path(&self.path("").to_string_lossy());
        let root = root.trim_end_matches(['/', '\\']).to_owned();
        let mut found: Vec<String> = self
            .layout(cx)
            .installed
            .iter()
            .flat_map(|skill| &skill.locations)
            .map(|location| {
                let relative = location.path.strip_prefix(&root).unwrap_or(&location.path);
                relative
                    .replace('\\', "/")
                    .trim_start_matches('/')
                    .to_owned()
            })
            .collect();
        found.sort();
        found
    }

    /// The key of the project's own skill in `directory`.
    pub fn own_key(&self, cx: &TestAppContext, directory: &str) -> String {
        let layout = self.layout(cx);
        let own = layout.installed.iter().find(|skill| {
            let path = skill.locations[0].path.replace('\\', "/");
            skill.origin == ProjectSkillOrigin::Project && path.ends_with(directory)
        });
        let own = own.unwrap_or_else(|| panic!("no own skill in {directory}"));
        format!("{}@{}", own.skill_id, own.locations[0].id.as_str())
    }

    pub fn open<'a>(
        &self,
        cx: &'a mut TestAppContext,
        view: Presentation,
    ) -> (Harness, &'a mut VisualTestContext) {
        let central_core = Some(self.core.clone());
        self.open_with(
            cx,
            view,
            ShellOptions {
                central_core,
                ..Default::default()
            },
        )
    }

    /// [`Self::open`], with Central (and everything else) as `options` has it.
    pub fn open_with<'a>(
        &self,
        cx: &'a mut TestAppContext,
        view: Presentation,
        options: ShellOptions,
    ) -> (Harness, &'a mut VisualTestContext) {
        let (h, cx) = mount_shell_with(
            cx,
            ShellOptions {
                project_source: Some(Arc::new(Gated(self.gate.clone()))),
                platform_source: Some(Arc::new(Agents(self.db.clone()))),
                start: Route::Project(self.id.clone().into()),
                patience: PATIENCE,
                ..options
            },
        );
        h.settings.update(cx, |settings, cx| {
            settings.set_presentation(ListPage::Project, view, cx)
        });
        cx.update(|_, cx| {
            DetailServices::install(
                self.core.clone(),
                h.platforms.clone(),
                h.central.clone(),
                h.target.clone(),
                cx,
            )
        });
        cx.simulate_accessibility_activation();
        redraw(cx);
        (h, cx)
    }
}

fn tag(text: impl Into<String>) -> &'static str {
    Box::leak(text.into().into_boxed_str())
}

pub fn shown(cx: &mut VisualTestContext, selector: impl Into<String>) -> bool {
    redraw(cx);
    cx.debug_bounds(tag(selector)).is_some()
}

pub fn bounds(cx: &mut VisualTestContext, selector: impl Into<String>) -> Bounds<Pixels> {
    let selector = tag(selector);
    cx.debug_bounds(selector).expect(selector)
}

/// Run until the models are as `done` says.
pub fn settle(cx: &mut VisualTestContext, done: impl Fn(&gpui::App) -> bool) {
    settle_for(cx, PATIENCE, done);
}

/// Wait until `done`; a page shows what the background tasks bring back.
#[track_caller]
pub fn until(
    cx: &mut VisualTestContext,
    what: &str,
    mut done: impl FnMut(&mut VisualTestContext) -> bool,
) {
    let start = Instant::now();
    loop {
        redraw(cx);
        if done(cx) {
            return;
        }
        if start.elapsed() > PATIENCE {
            panic!("never happened: {what}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[track_caller]
pub fn wait(cx: &mut VisualTestContext, selector: impl Into<String>) {
    let selector = tag(selector);
    until(cx, selector, |cx| cx.debug_bounds(selector).is_some());
}

#[track_caller]
pub fn gone(cx: &mut VisualTestContext, selector: impl Into<String>) {
    let selector = tag(selector);
    until(cx, &format!("{selector} leaves"), |cx| {
        cx.debug_bounds(selector).is_none()
    });
}

/// What is disabled while the project is written, read back or scanned.
const LOCKED: [&str; 7] = [
    "skill-card-platform-",
    "skill-card-action-",
    "project-location-",
    "project-confirm",
    "project-install",
    "project-rescan",
    "project-bulk-",
];

/// Click a control, once the project can be changed if it needs that.
#[track_caller]
pub fn tap(cx: &mut VisualTestContext, selector: impl Into<String>) {
    let selector = selector.into();
    if LOCKED.iter().any(|locked| selector.starts_with(locked)) {
        ready(cx);
    }
    tap_now(cx, selector);
}

/// Click a control that may be disabled.
#[track_caller]
pub fn tap_now(cx: &mut VisualTestContext, selector: impl Into<String>) {
    let selector = tag(selector);
    wait(cx, selector);
    let point = cx.debug_bounds(selector).unwrap().center();
    click(cx, point.x, point.y);
}

/// Wait until the page does not wait for a write, its result or a scan.
#[track_caller]
pub fn ready(cx: &mut VisualTestContext) {
    until(cx, "the project can be changed", |cx| {
        !nodes(cx).iter().any(|node| {
            let label = node["label"].as_str().unwrap_or_default();
            let waits = [
                "working…",
                "wait for the current change",
                "wait for the scan",
            ];
            (label == "Install from Central" && !clickable(node))
                || (!label.starts_with("Nothing was changed")
                    && waits.iter().any(|wait| label.contains(wait)))
        })
    });
    // The cards follow the model by a frame.
    redraw(cx);
}

/// Click a button once it is enabled; its label starts with `name` and is not
/// `name: …`, which is how the detail calls the same command in a card.
#[track_caller]
pub fn tap_enabled(cx: &mut VisualTestContext, selector: &str, name: &str) {
    until(cx, &format!("{name} is enabled"), |cx| {
        nodes(cx).iter().any(|node| {
            let label = node["label"].as_str().unwrap_or_default();
            let own = label
                .strip_prefix(name)
                .is_some_and(|rest| !rest.starts_with(':'));
            node["role"] == "Button" && own && clickable(node)
        })
    });
    tap_now(cx, selector);
}

fn tree(cx: &mut VisualTestContext) -> serde_json::Value {
    redraw(cx);
    let read = |cx: &mut VisualTestContext| cx.update(|window, _| window.debug_a11y_tree_json());
    let tree = read(cx).unwrap_or_else(|| {
        cx.simulate_accessibility_activation();
        redraw(cx);
        read(cx).expect("accessibility tree is active")
    });
    accessible_tree(&tree)
}

/// The accessible name of what has the keyboard.
pub fn focused(cx: &mut VisualTestContext) -> Option<String> {
    let tree = tree(cx);
    let id = tree["gpui_focus"].as_str()?;
    let label = tree["nodes"][id]["aria"]["label"].as_str()?;
    Some(label.to_owned())
}

/// Tab on until the control whose name contains `part`.
#[track_caller]
pub fn tab_to(cx: &mut VisualTestContext, part: &str) {
    let mut seen = Vec::new();
    for _ in 0..40 {
        press(cx, "tab");
        let name = focused(cx).unwrap_or_default();
        if name.contains(part) {
            return;
        }
        seen.push(name);
    }
    panic!("Tab does not reach {part}: {seen:?}");
}

/// Whether the control of a node takes a click: a disabled one does not.
pub fn clickable(node: &serde_json::Value) -> bool {
    let mut actions = node["on_action"].as_array().into_iter().flatten();
    actions.any(|action| action == "Click")
}

/// Every accessible node: role, name, and what it can do.
pub fn nodes(cx: &mut VisualTestContext) -> Vec<serde_json::Value> {
    tree(cx)["nodes"]
        .as_object()
        .unwrap()
        .values()
        .map(|node| node["aria"].clone())
        .collect()
}

/// The accessible names of one role inside the only open dialog, in order.
pub fn in_dialog(cx: &mut VisualTestContext, role: &str) -> Vec<String> {
    let tree = tree(cx);
    let nodes = tree["nodes"].as_object().unwrap();
    let mut open: Vec<_> = nodes
        .values()
        .find(|node| {
            let role = &node["aria"]["role"];
            role == "Dialog" || role == "AlertDialog"
        })
        .expect("a dialog is open")["children"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .collect();
    let mut found = Vec::new();
    while let Some(id) = open.pop() {
        let node = &nodes[id.as_str().unwrap()];
        if node["aria"]["role"] == role {
            found.extend(node["aria"]["label"].as_str().map(ToOwned::to_owned));
        }
        open.extend(node["children"].as_array().into_iter().flatten().rev());
    }
    found
}

/// Enter opens the detail of `name`: its card has the keyboard. Closing the
/// detail again gives it back.
#[track_caller]
pub fn enter_opens(cx: &mut VisualTestContext, name: &str) {
    press(cx, "enter");
    assert_eq!(modal_ids(cx), ["skill-detail"]);
    wait(cx, "skill-markdown");
    let titles = in_dialog(cx, "Heading");
    assert!(titles.iter().any(|title| title == name), "{titles:?}");
    press(cx, "escape");
    assert!(modal_ids(cx).is_empty());
}

/// The accessible names that contain `part`.
pub fn named(cx: &mut VisualTestContext, part: &str) -> Vec<String> {
    nodes(cx)
        .iter()
        .filter_map(|node| node["label"].as_str())
        .filter(|label| label.contains(part))
        .map(ToOwned::to_owned)
        .collect()
}

/// The group of the page a card is in: the last heading above it.
pub fn group_of(cx: &mut VisualTestContext, card: &str) -> Option<&'static str> {
    redraw(cx);
    let top = cx.debug_bounds(tag(format!("skill-card-{card}")))?.top();
    let mut above = ["installed", "available"].into_iter().filter_map(|group| {
        let heading = cx.debug_bounds(tag(format!("skill-group-{group}")))?;
        (heading.top() <= top).then_some((heading.top(), group))
    });
    let first = above.next();
    above.next().or(first).map(|(_, group)| group)
}

/// Wait until the page shows `card` in `group`.
#[track_caller]
pub fn grouped(cx: &mut VisualTestContext, card: &str, group: &str) {
    until(cx, &format!("{card} is in {group}"), |cx| {
        group_of(cx, card) == Some(group)
    });
}

pub fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}
