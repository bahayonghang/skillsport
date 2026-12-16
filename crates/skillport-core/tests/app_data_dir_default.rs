//! Without an override every app-data path is the 1.x default, and an
//! override that arrives after the first resolution is refused. Own process:
//! the override slot is process-wide.

use skillport_core::{logging, paths};

#[test]
fn paths_are_the_defaults_and_a_late_override_is_refused() {
    let default = paths::default_app_data_dir();
    assert_eq!(paths::app_data_dir_override(), None);
    assert_eq!(paths::app_data_dir(), default);
    assert_eq!(paths::app_database_path(), default.join("db.sqlite"));
    assert_eq!(logging::logs_dir(), default.join("logs"));
    assert_eq!(
        paths::central_mutation_lock_path(),
        default.join("locks").join("central-mutation.lock")
    );

    assert_eq!(
        paths::set_app_data_dir_override(std::env::temp_dir().join("late")),
        Err(paths::AppDataDirOverrideError::AlreadyResolved)
    );
    assert_eq!(paths::app_data_dir(), default);
}
