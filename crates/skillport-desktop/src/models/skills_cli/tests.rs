use super::*;
use gpui::{AppContext as _, TestAppContext};

struct Pending;
impl Source for Pending {
    fn call(&self, _job: String, _request: Request) -> CoreFuture<Reply> {
        Box::pin(std::future::pending())
    }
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
