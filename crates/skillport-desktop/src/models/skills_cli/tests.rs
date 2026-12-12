use super::*;
use gpui::{AppContext as _, TestAppContext};

struct Pending;
impl Source for Pending {
    fn call(&self, _job: String, _request: Request) -> CoreFuture<Reply> {
        Box::pin(std::future::pending())
    }
}

#[gpui::test]
fn progress_notifies_once_per_frame_and_keeps_terminal_failures(cx: &mut TestAppContext) {
    let model = cx.new(|_| SkillsCliModel::new(Arc::new(Pending)));
    let mut event = model.update(cx, |m, cx| {
        m.set_local(true, cx);
        assert!(m.run(Request::Check, cx));
        SkillsCliUpdateProgress {
            job_id: m.job_id().unwrap().into(),
            phase: "checking".into(),
            repository_total: 5,
            repository_completed: 0,
            current_repository_key: None,
            selected_total: 0,
            selected_completed: 0,
            terminal_status: None,
        }
    });
    let notices = cx.new(|cx: &mut gpui::Context<Vec<SkillsCliUpdateProgress>>| {
        cx.observe(&model, |notices, observed, cx| {
            if let Some(p) = &observed.read(cx).progress {
                notices.push(p.clone());
            }
        })
        .detach();
        vec![]
    });
    let cx = cx.add_empty_window();
    for i in 1..=4 {
        event.repository_completed = i;
        cx.update(|_, cx| model.update(cx, |m, cx| m.on_progress(&event, cx)));
    }
    cx.update(|_, cx| assert!(notices.read(cx).is_empty()));
    cx.update(|w, cx| w.simulate_next_frame(cx));
    cx.update(|_, cx| assert_eq!(notices.read(cx), &[event.clone()]));
    let mut failed = event.clone();
    failed.terminal_status = Some("failed".into());
    for p in [&event, &failed, &event] {
        cx.update(|_, cx| model.update(cx, |m, cx| m.on_progress(p, cx)));
    }
    cx.update(|w, cx| w.simulate_next_frame(cx));
    cx.update(|_, cx| assert_eq!(notices.read(cx), &[event, failed]));
}

#[gpui::test]
fn local_selection_and_progress_do_not_survive_switches(cx: &mut TestAppContext) {
    let model = cx.new(|_| SkillsCliModel::new(Arc::new(Pending)));
    model.update(cx, |m, cx| {
        assert!(!m.run(Request::Load, cx));
        m.set_local(true, cx);
        assert!(m.run(Request::Check, cx));
        assert!(!m.run(Request::Check, cx));
        let old = m.job_id().unwrap().to_owned();
        let progress = SkillsCliUpdateProgress {
            job_id: old.clone(),
            phase: "checking".into(),
            repository_total: 3,
            repository_completed: 1,
            current_repository_key: None,
            selected_total: 0,
            selected_completed: 0,
            terminal_status: None,
        };
        m.on_progress(&progress, cx);
        assert!(m.progress.is_some());
        let mut terminal = progress.clone();
        terminal.terminal_status = Some("succeeded".into());
        m.on_progress(&terminal, cx);
        m.on_progress(&progress, cx);
        assert_eq!(m.progress.as_ref(), Some(&terminal));
        m.set_local(false, cx);
        assert!(!m.run(Request::Check, cx));
        assert!(m.progress.is_none());
        m.set_local(true, cx);
        assert!(m.run(Request::Check, cx));
        assert_ne!(m.job_id(), Some(old.as_str()));
        m.on_progress(&progress, cx);
        assert!(m.progress.is_none());
    });
}
