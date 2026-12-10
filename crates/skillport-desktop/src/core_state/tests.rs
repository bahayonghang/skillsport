use std::sync::Arc;
use std::time::Duration;

use skillport_core::secrets::SystemSecretStore;
use skillport_core::{db, AppState};

use super::CoreState;

async fn fresh_state(dir: &tempfile::TempDir) -> AppState {
    let pool = db::open_database(&dir.path().join("db.sqlite"))
        .await
        .expect("open a fresh database");
    AppState::new(pool, Arc::new(SystemSecretStore::default()))
}

#[tokio::test]
async fn pending_state_waits_for_the_installation() {
    let dir = tempfile::tempdir().unwrap();
    let core = CoreState::pending();
    let waiting = tokio::spawn({
        let core = core.clone();
        async move { core.get().await.map(|state| Arc::as_ptr(&state) as usize) }
    });
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert!(!waiting.is_finished(), "nothing is installed yet");

    assert!(core.install(fresh_state(&dir).await));
    let installed = core.get().await.unwrap();
    let seen = tokio::time::timeout(Duration::from_secs(5), waiting)
        .await
        .expect("the waiter wakes up")
        .unwrap()
        .unwrap();
    assert_eq!(seen, Arc::as_ptr(&installed) as usize);
}

#[tokio::test]
async fn a_second_installation_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let core = CoreState::pending();
    assert!(core.install(fresh_state(&dir).await));
    let first = core.get().await.unwrap();
    assert!(!core.install(fresh_state(&dir).await));
    assert!(Arc::ptr_eq(&first, &core.get().await.unwrap()));
}

#[tokio::test]
async fn lazy_state_opens_its_database_on_first_use() {
    let dir = tempfile::tempdir().unwrap();
    let core = CoreState::new(dir.path().join("db.sqlite"));
    let first = core.get().await.unwrap();
    assert!(Arc::ptr_eq(&first, &core.get().await.unwrap()));
    assert!(dir.path().join("db.sqlite").is_file());
}
