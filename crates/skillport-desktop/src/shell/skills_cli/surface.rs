//! One active review surface per page. The request lifetime follows the surface.
use super::*;
use crate::theme::tokens::size;
use gpui::Div;
use std::cell::Cell;
use std::rc::Rc;
use view::{Install, Step};
mod cleanup;
mod detail;
mod install;
mod remove;
mod updates;
use skillport_core::services::skills_cli::{SkillsCliRemovePlan, SkillsCliSkillDoc};
use view::Mutation;

pub(super) const KEY: &str = "skills-cli-surface";

pub(super) enum Mode {
    Census,
    Updates(HashSet<String>),
    Cleanup,
    Install,
    Detail(String, bool),
    Remove(Vec<String>),
    Batch(HashSet<String>),
}

struct Panel {
    focus: gpui::FocusHandle,
    model: Entity<SkillsCliModel>,
    data: Arc<Inventory>,
    mode: Mode,
    locked: Rc<Cell<bool>>,
    error: Option<SharedString>,
    input: Entity<InputState>,
    install: Install,
    document: Option<SkillsCliSkillDoc>,
    reader: ui::DocumentReader,
    plans: Vec<SkillsCliRemovePlan>,
    force: bool,
    candidates: Vec<(usize, bool)>,
    chosen: HashSet<String>,
    confirm_unlink: Option<String>,
    sizes: ui::FixedRows,
    scroll: ui::VirtualListScrollHandle,
}

impl Page {
    pub(super) fn open(&self, mode: Mode, w: &mut Window, cx: &mut Context<Self>) {
        let Some(data) = self.inventory.clone() else {
            return;
        };
        if self.busy(cx) {
            return;
        }
        let title = match &mode {
            Mode::Census => t(k::dashboardHeading),
            Mode::Updates(_) => t(k::updates::checkUpdates),
            Mode::Cleanup => t(k::cleanup::title),
            Mode::Install if data.doctor.is_err() => return,
            Mode::Install => t(k::install::title),
            Mode::Detail(name, _) => t_with(k::detail::dialogAria, &[("name", name)]),
            Mode::Remove(names) => remove::title(names),
            Mode::Batch(_) => t(k::manageLinks),
        };
        let locked = Rc::new(Cell::new(false));
        let model = self.model.clone();
        let initial = match &mode {
            Mode::Detail(name, _) => Some(Request::Document(name.clone())),
            Mode::Remove(names) => Some(Request::Plan(names.clone())),
            _ => None,
        };
        let panel = cx.new(|cx: &mut Context<Panel>| {
            cx.observe_in(&model, w, |p, model, w, cx| {
                let m = model.read(cx);
                if !m.local {
                    p.locked.set(false);
                    ui::close_dialog(KEY, w, cx);
                    return;
                }
                if m.job().is_none() {
                    p.locked.set(false);
                }
                if let Some(data) = m.data.clone() {
                    p.data = data;
                }
                cx.notify();
            })
            .detach();
            cx.subscribe_in(&model, w, |p, _, outcome: &Outcome, w, cx| {
                p.receive(outcome, w, cx)
            })
            .detach();
            let input = ui::input_state(t(k::sourcePlaceholder), w, cx);
            let mut candidates = vec![];
            let mut chosen = HashSet::new();
            if matches!(mode, Mode::Cleanup) {
                for (i, s) in data.snapshot.skills.iter().enumerate() {
                    if let Some(stale) = view::cleanup(s) {
                        candidates.push((i, stale));
                        if stale {
                            chosen.insert(s.name.clone());
                        }
                    }
                }
                candidates.sort_by_key(|(_, stale)| !*stale);
            }
            Panel {
                focus: cx.focus_handle(),
                candidates,
                chosen,
                model: model.clone(),
                data,
                mode,
                locked: locked.clone(),
                error: None,
                input,
                install: Install::default(),
                document: None,
                reader: ui::DocumentReader::default(),
                plans: vec![],
                force: false,
                confirm_unlink: None,
                sizes: ui::FixedRows::new(size::LIST_ROW),
                scroll: ui::VirtualListScrollHandle::new(),
            }
        });
        if let Some(request) = initial {
            panel.update(cx, |p, cx| p.submit(request, cx));
        }
        ui::Dialog::new(KEY, title)
            .closable()
            .dismiss_on_backdrop()
            .body(panel)
            .lock_while(locked)
            .on_close(move |_, cx| {
                model.update(cx, |m, cx| m.dismiss_reads(cx));
            })
            .open(w, cx);
    }
}

fn column() -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(spacing::SM)
        .flex_shrink_0()
}
fn row() -> Div {
    div().flex().flex_wrap().items_center().gap(spacing::SM)
}
fn meta(label: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Meta)
        .text_color(theme::tokens(cx).muted)
        .child(label.into())
}
fn tagged(id: &'static str, element: impl IntoElement) -> Div {
    div().debug_selector(move || id.into()).child(element)
}
impl Panel {
    fn census(&self, cx: &App) -> Div {
        let snapshot = &self.data.snapshot;
        let shell = column()
            .child(t(k::ownershipNote))
            .child(tagged(
                "cli-lock-path",
                meta(t_with(k::pathsLock, &[("lock", &snapshot.lock_path)]), cx),
            ))
            .child(meta(
                t_with(k::pathsCanonical, &[("root", &snapshot.canonical_root)]),
                cx,
            ));
        if snapshot.skills.is_empty() {
            return shell.child(t(k::census::empty));
        }
        let census = crate::views::dashboard::Census::new(
            snapshot
                .skills
                .iter()
                .map(|s| (s.source_type_bucket, s.agents.as_slice())),
            self.data.targets.iter().map(|t| t.display_name.clone()),
        );
        let (metrics, sources, platforms) = crate::shell::dashboard::inventory_metrics(&census, cx);
        shell.child(metrics).child(sources).child(platforms)
    }

    fn busy(&self, cx: &App) -> bool {
        self.model.read(cx).job().is_some()
    }
    fn submit(&mut self, request: Request, cx: &mut Context<Self>) {
        let lock = matches!(
            request,
            Request::Check
                | Request::Install(_)
                | Request::Placement(..)
                | Request::Recover(_)
                | Request::Verify(_)
        );
        if self.model.update(cx, |m, cx| m.run(request, cx)) {
            self.locked.set(lock);
            self.error = None;
            cx.notify();
        }
    }
    fn receive(&mut self, outcome: &Outcome, w: &mut Window, cx: &mut Context<Self>) {
        if !matches!(
            self.model.read(cx).job(),
            Some(Job::Check | Job::Apply | Job::Install | Job::Verify)
        ) {
            self.locked.set(false);
        }
        match outcome {
            Outcome::Done(Reply::Document(doc)) if matches!(&self.mode,Mode::Detail(name,_) if name==&doc.skill_name) =>
            {
                self.document = Some(doc.clone());
            }
            Outcome::Done(Reply::Plans(plans)) => self.plans = plans.clone(),
            Outcome::Done(Reply::Placed(action, result, skipped)) => {
                let text = t_with(
                    if *action == Mutation::Link {
                        k::batch::linkPartial
                    } else {
                        k::batch::unlinkPartial
                    },
                    &[
                        ("succeeded", &result.succeeded.len().to_string()),
                        ("failed", &result.failed.len().to_string()),
                        ("skipped", &(skipped + result.skipped.len()).to_string()),
                    ],
                );
                if result.failed.is_empty() {
                    if matches!(self.mode, Mode::Batch(_)) {
                        ui::close_dialog(KEY, w, cx);
                    }
                    Toast::success(text).push(w, cx);
                } else {
                    if let Mode::Batch(names) = &mut self.mode {
                        names.retain(|name| result.failed.iter().any(|f| &f.skill_name == name));
                    }
                    self.error = Some(text);
                }
                self.confirm_unlink = None;
            }
            Outcome::Batch {
                kind: Job::Remove,
                succeeded,
                failed,
            } => {
                let text = t_with(
                    k::batch::removePartial,
                    &[
                        ("succeeded", &succeeded.to_string()),
                        ("failed", &failed.len().to_string()),
                    ],
                );
                if failed.is_empty() {
                    ui::close_dialog(KEY, w, cx);
                    Toast::success(text).push(w, cx);
                } else {
                    self.error = Some(
                        format!(
                            "{} · {} · {}",
                            text,
                            failed[0].0,
                            i18n::format_backend_error(&failed[0].1)
                        )
                        .into(),
                    );
                    let names = failed.iter().map(|(name, _)| name.clone()).collect();
                    self.mode = Mode::Remove(names);
                    self.plans.clear();
                    self.force = false;
                }
            }
            Outcome::Batch {
                kind: Job::Apply,
                succeeded,
                failed,
            } => {
                if failed.is_empty() {
                    ui::close_dialog(KEY, w, cx);
                    Toast::success(t_with(
                        k::updates::applySuccess,
                        &[("count", &succeeded.to_string())],
                    ))
                    .push(w, cx);
                } else {
                    if let Mode::Updates(names) = &mut self.mode {
                        names.retain(|name| failed.iter().any(|(failed, _)| name == failed));
                    }
                    self.error = Some(
                        format!(
                            "{}  {}",
                            failed[0].0,
                            i18n::format_backend_error(&failed[0].1)
                        )
                        .into(),
                    );
                }
            }
            Outcome::Failed(_, err) => self.error = Some(i18n::format_backend_error(err)),
            Outcome::Done(Reply::Preview(preview)) => {
                self.install.publish(
                    &preview.source,
                    preview.skills.clone(),
                    &self.data.snapshot.skills,
                    &self.data.targets,
                );
            }
            Outcome::Done(Reply::Installed(summary, warning)) => {
                ui::close_dialog(KEY, w, cx);
                let message = t_with(
                    k::addSuccess,
                    &[
                        ("count", &summary.installed_skills.to_string()),
                        ("platforms", &summary.targeted_platforms.to_string()),
                    ],
                );
                Toast::success(message).push(w, cx);
                if let Some(error) = warning {
                    Toast::warning(t_with(
                        k::install::recentPushWarning,
                        &[("error", &i18n::format_backend_error(error))],
                    ))
                    .push(w, cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }
    fn choices(
        &mut self,
        count: usize,
        render: fn(&Self, usize, &Context<Self>) -> Div,
        cx: &Context<Self>,
    ) -> Div {
        let heights = self.sizes.sizes(count);
        div().h(size::LIST_ROW * count.min(7) as f32).child(
            ui::virtual_list(
                cx.entity(),
                "cli-choices",
                heights,
                move |this, range, _, cx| {
                    range
                        .map(|i| render(this, i, cx).h(size::LIST_ROW).truncate())
                        .collect()
                },
            )
            .track_scroll(&self.scroll)
            .size_full(),
        )
    }
}

impl Render for Panel {
    fn render(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match &self.mode {
            Mode::Census => self.census(cx),
            Mode::Updates(names) => self.update_view(names, cx),
            Mode::Cleanup => self.cleanup_view(cx),
            Mode::Install => self.install_view(cx),
            Mode::Detail(name, links) => self.detail(name.clone(), *links, cx),
            Mode::Remove(names) => self.remove(names.clone(), cx),
            Mode::Batch(names) => self.batch(names, cx),
        };
        column()
            .track_focus(&self.focus)
            .children(
                self.error
                    .clone()
                    .map(|e| div().text_color(theme::tokens(cx).danger).child(e)),
            )
            .child(content)
    }
}
