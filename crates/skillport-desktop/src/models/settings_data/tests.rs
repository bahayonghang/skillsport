//! Public settings operations over a real in-memory SQLite pool. The core
//! harness supplies a MockSecretStore, never the operating system keyring.
use super::*;
use crate::core_state::CoreState;
use gpui::{Entity, TestAppContext};
use skillport_core::{runtime, test_support};
use std::sync::Arc;
use std::time::Duration;

fn source() -> Arc<CoreSettingsDataSource> {
    let core = CoreState::pending();
    let install = core.clone();
    runtime::spawn(async move {
        let pool = test_support::mem_pool_single_conn().await;
        install.install(test_support::app_state(pool));
    })
    .detach();
    Arc::new(CoreSettingsDataSource::new(core))
}

fn wait<T: 'static>(cx: &mut TestAppContext, model: &Entity<T>, ready: impl Fn(&T) -> bool) {
    for _ in 0..500 {
        cx.run_until_parked();
        if model.read_with(cx, |m, _| ready(m)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("settings operation did not finish");
}

#[gpui::test]
fn a_second_click_cannot_race_the_pending_update_policy_write(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source = source();
    let model = cx.update(|cx| SkillSourcesModel::create(source.clone(), cx));
    model.update(cx, |m, cx| m.ensure_loaded(cx));
    wait(cx, &model, |m| m.load().is_ready());
    model.update(cx, |m, cx| {
        m.set_mode(UpdateCheckMode::Sync, cx);
        m.set_mode(UpdateCheckMode::Regular, cx);
        assert_eq!(m.mode(), UpdateCheckMode::Sync);
    });
    wait(cx, &model, |m| !m.is_adding() && !m.saving_mode());
    model.update(cx, |m, cx| m.reload(cx));
    wait(cx, &model, |m| m.load().is_ready());
    model.read_with(cx, |m, _| assert_eq!(m.mode(), UpdateCheckMode::Sync));
}
#[gpui::test]
fn custom_folders_are_trimmed_and_available_on_reopening(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_string_lossy();
    let model = cx.update(|cx| SkillSourcesModel::create(source(), cx));
    model.update(cx, |m, cx| {
        m.add(
            format!("  {path}  "),
            Box::new(|result, _| result.unwrap()),
            cx,
        )
    });
    wait(cx, &model, |m| !m.is_adding());
    model.update(cx, |m, cx| m.reload(cx));
    wait(cx, &model, |m| m.load().is_ready());
    model.read_with(cx, |m, _| {
        assert!(m
            .directories()
            .iter()
            .any(|d| d.path == path && !d.is_builtin))
    });
}

#[gpui::test]
fn directory_changes_trigger_refresh_only_after_the_core_accepts_them(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let model = cx.update(|cx| SkillSourcesModel::create(source(), cx));
    let count = std::rc::Rc::new(std::cell::Cell::new(0));
    let seen = count.clone();
    cx.update(|cx| {
        cx.subscribe(&model, move |_, _: &DirectoriesChanged, _| {
            seen.set(seen.get() + 1)
        })
        .detach()
    });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_string_lossy();
    model.update(cx, |m, cx| {
        m.add(path.to_string(), Box::new(|result, _| result.unwrap()), cx)
    });
    wait(cx, &model, |m| !m.is_adding());
    assert_eq!(count.get(), 1);
    model.update(cx, |m, cx| m.set_active(&path, false, cx));
    wait(cx, &model, |_| count.get() == 2);
    model.update(cx, |m, cx| m.remove(&path, cx));
    wait(cx, &model, |_| count.get() == 3);
    model.update(cx, |m, cx| m.reload(cx));
    wait(cx, &model, |m| m.load().is_ready());
    model.read_with(cx, |m, _| {
        assert!(!m.directories().iter().any(|d| d.path == path))
    });
}

#[gpui::test]
fn github_token_reloads_as_status_and_clears_in_the_mock_store(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source = source();
    let one = cx.update(|cx| IntegrationsModel::create(source.clone(), cx));
    one.update(cx, |m, cx| {
        m.save_pat("fictional-token-for-in-memory-store".into(), cx)
    });
    wait(cx, &one, |m| !m.pat_busy());
    let two = cx.update(|cx| IntegrationsModel::create(source, cx));
    two.update(cx, |m, cx| m.ensure_loaded(cx));
    wait(cx, &two, |m| m.load().is_ready());
    two.read_with(cx, |m, _| {
        let pat = m.pat().unwrap();
        assert!(pat.configured);
        assert!(pat.fingerprint.is_none());
        assert!(!format!("{pat:?}").contains("fictional-token"));
    });
    two.update(cx, |m, cx| m.clear_pat(cx));
    wait(cx, &two, |m| !m.pat_busy());
    two.read_with(cx, |m, _| assert!(!m.pat().unwrap().configured));
}

#[gpui::test]
fn key_status_stays_with_the_provider_during_a_save(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let model = cx.update(|cx| IntegrationsModel::create(source(), cx));
    model.update(cx, |m, cx| m.ensure_loaded(cx));
    wait(cx, &model, |m| m.load().is_ready());
    model.update(cx, |m, cx| {
        m.save_ai_key("fictional-key-for-in-memory-store".into(), cx);
        m.switch_provider("custom", cx);
        assert_eq!(m.form().provider, "claude");
    });
    wait(cx, &model, |m| !m.ai_busy());
    model.read_with(cx, |m, _| assert!(m.ai_key().unwrap().configured));
    model.update(cx, |m, cx| m.switch_provider("custom", cx));
    wait(cx, &model, |m| !m.ai_busy() && m.ai_key().is_some());
    model.read_with(cx, |m, _| assert!(!m.ai_key().unwrap().configured));
    model.update(cx, |m, cx| m.switch_provider("claude", cx));
    wait(cx, &model, |m| !m.ai_busy() && m.ai_key().is_some());
    model.read_with(cx, |m, _| assert!(m.ai_key().unwrap().configured));
    model.update(cx, |m, cx| m.clear_ai_key(cx));
    wait(cx, &model, |m| !m.ai_busy());
    model.read_with(cx, |m, _| assert!(!m.ai_key().unwrap().configured));
}
