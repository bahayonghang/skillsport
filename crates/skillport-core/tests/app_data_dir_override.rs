//! The desktop `--data-dir` override moves every app-data path. Runs in its
//! own test process because the override is process-wide and once-only.

use std::path::PathBuf;

use skillport_core::{logging, paths};

#[test]
fn every_app_data_path_follows_the_override() {
    let isolated = std::env::temp_dir().join("skillport-app-data-override-test");
    paths::set_app_data_dir_override(&isolated).expect("first override before any resolution");

    assert_eq!(paths::app_data_dir_override(), Some(isolated.as_path()));
    assert_eq!(paths::app_data_dir(), isolated);
    assert_eq!(paths::app_database_path(), isolated.join("db.sqlite"));
    assert_eq!(logging::logs_dir(), isolated.join("logs"));
    assert_eq!(
        paths::central_mutation_lock_path(),
        isolated.join("locks").join("central-mutation.lock")
    );
    assert!(paths::skills_cli_update_recovery_dir().starts_with(&isolated));
    assert_ne!(paths::default_app_data_dir(), isolated);

    assert_eq!(
        paths::set_app_data_dir_override(PathBuf::from("second")),
        Err(paths::AppDataDirOverrideError::AlreadySet)
    );
    assert_eq!(paths::app_data_dir(), isolated);
}
