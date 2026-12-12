use std::path::{Path, PathBuf};

use super::{assess, ProtocolRegistration, ProtocolSnapshot, ProtocolStatus};

const EXE: &str = r"C:\Users\example\AppData\Local\SkillPort\skillport.exe";

fn registration(exe: &str) -> ProtocolRegistration {
    ProtocolRegistration::new(
        "skillport",
        "com.bahayonghang.skillport",
        PathBuf::from(exe),
    )
}

fn snapshot(url_protocol: bool, command: Option<&str>) -> ProtocolSnapshot {
    ProtocolSnapshot {
        url_protocol: url_protocol.then(String::new),
        command: command.map(str::to_string),
    }
}

fn nothing_exists(_: &Path) -> bool {
    false
}

#[test]
fn isolated_launches_never_request_production_registration() {
    let select =
        |dir: Option<&Path>| ProtocolRegistration::for_startup("skillport", "app", dir).unwrap();
    assert!(select(Some(Path::new("fixture"))).is_none());
    assert_eq!(select(None).unwrap().scheme(), "skillport");
}

#[test]
fn values_match_the_installer_layout() {
    let registration = registration(EXE);
    assert_eq!(registration.key_path(), r"Software\Classes\skillport");
    assert_eq!(
        registration.description(),
        "URL:com.bahayonghang.skillport protocol"
    );
    assert_eq!(registration.icon(), format!("\"{EXE}\",0"));
    assert_eq!(registration.command(), format!("\"{EXE}\" \"%1\""));
}

#[test]
fn the_verbatim_prefix_is_stripped_from_the_executable() {
    let registration = registration(&format!(r"\\?\{EXE}"));
    assert_eq!(registration.command(), format!("\"{EXE}\" \"%1\""));
}

#[test]
fn a_matching_registration_is_left_as_is() {
    let current = snapshot(true, Some(&format!("\"{EXE}\" \"%1\"")));
    assert_eq!(
        assess(&registration(EXE), &current, nothing_exists),
        ProtocolStatus::Registered
    );
    let other_case = snapshot(true, Some(&format!("\"{}\" \"%1\"", EXE.to_uppercase())));
    assert_eq!(
        assess(&registration(EXE), &other_case, nothing_exists),
        ProtocolStatus::Registered
    );
}

#[test]
fn a_missing_key_or_value_needs_repair() {
    let registration = registration(EXE);
    assert_eq!(
        assess(&registration, &snapshot(false, None), nothing_exists),
        ProtocolStatus::Missing
    );
    assert_eq!(
        assess(&registration, &snapshot(true, None), nothing_exists),
        ProtocolStatus::Missing
    );
    let command = format!("\"{EXE}\" \"%1\"");
    assert_eq!(
        assess(
            &registration,
            &snapshot(false, Some(&command)),
            nothing_exists
        ),
        ProtocolStatus::Incomplete
    );
    assert!(ProtocolStatus::Missing.needs_repair());
    assert!(ProtocolStatus::Incomplete.needs_repair());
}

#[test]
fn a_registration_pointing_at_a_deleted_executable_is_stale() {
    let current = snapshot(true, Some(r#""D:\old\skillport.exe" "%1""#));
    let status = assess(&registration(EXE), &current, nothing_exists);
    assert_eq!(status, ProtocolStatus::Stale);
    assert!(status.needs_repair());
}

#[test]
fn another_existing_installation_is_not_hijacked() {
    // e.g. a development build started next to the installed app.
    let current = snapshot(true, Some(r#""D:\installed\skillport.exe" "%1""#));
    let status = assess(&registration(EXE), &current, |path| {
        path == Path::new(r"D:\installed\skillport.exe")
    });
    assert_eq!(status, ProtocolStatus::OwnedElsewhere);
    assert!(!status.needs_repair());
}

#[test]
fn an_unparseable_command_is_repaired() {
    let current = snapshot(true, Some("notepad.exe %1"));
    assert_eq!(
        assess(&registration(EXE), &current, |_| true),
        ProtocolStatus::Stale
    );
}

#[cfg(windows)]
mod registry {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::super::{
        ensure_registered, registry, ProtocolRegistration, ProtocolStatus, RepairOutcome,
    };

    /// A throwaway scheme under HKCU\Software\Classes, deleted on drop. Never
    /// the real `skillport` key that an installed 1.x owns.
    struct IsolatedScheme(ProtocolRegistration);

    impl IsolatedScheme {
        fn new(exe: PathBuf) -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let scheme = format!(
                "skillport-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            assert_ne!(scheme, "skillport");
            let registration = ProtocolRegistration::new(&scheme, "com.example.test", exe);
            registry::delete(&registration).expect("clean slate");
            Self(registration)
        }
    }

    impl Drop for IsolatedScheme {
        fn drop(&mut self) {
            registry::delete(&self.0).expect("delete the isolated scheme");
            assert_eq!(
                registry::read(&self.0).expect("read after delete"),
                Default::default()
            );
        }
    }

    fn this_exe() -> PathBuf {
        std::env::current_exe().expect("test binary path")
    }

    #[test]
    fn a_missing_scheme_is_registered_with_the_installer_values() {
        let scheme = IsolatedScheme::new(this_exe());
        assert_eq!(
            ensure_registered(&scheme.0).expect("self-check"),
            RepairOutcome::Repaired(ProtocolStatus::Missing)
        );
        let written = registry::read_all(&scheme.0).expect("read back");
        assert_eq!(
            written.description.as_deref(),
            Some(scheme.0.description().as_str())
        );
        assert_eq!(written.url_protocol.as_deref(), Some(""));
        assert_eq!(written.icon.as_deref(), Some(scheme.0.icon().as_str()));
        assert_eq!(
            written.command.as_deref(),
            Some(scheme.0.command().as_str())
        );

        assert_eq!(
            ensure_registered(&scheme.0).expect("second self-check"),
            RepairOutcome::Unchanged(ProtocolStatus::Registered)
        );
    }

    #[test]
    fn a_stale_command_is_rewritten() {
        let scheme = IsolatedScheme::new(this_exe());
        let gone = ProtocolRegistration::new(
            scheme.0.scheme(),
            "com.example.test",
            PathBuf::from(r"C:\definitely\missing\skillport.exe"),
        );
        registry::write(&gone).expect("plant a stale registration");
        assert_eq!(
            ensure_registered(&scheme.0).expect("self-check"),
            RepairOutcome::Repaired(ProtocolStatus::Stale)
        );
        assert_eq!(
            registry::read(&scheme.0).expect("read back").command,
            Some(scheme.0.command())
        );
    }

    #[test]
    fn a_partial_key_is_completed() {
        let scheme = IsolatedScheme::new(this_exe());
        registry::write(&scheme.0).expect("write");
        registry::delete_value(&scheme.0, "URL Protocol").expect("drop URL Protocol");
        assert_eq!(
            ensure_registered(&scheme.0).expect("self-check"),
            RepairOutcome::Repaired(ProtocolStatus::Incomplete)
        );
        assert_eq!(
            registry::read(&scheme.0)
                .expect("read")
                .url_protocol
                .as_deref(),
            Some("")
        );
    }

    #[test]
    fn an_existing_other_installation_is_left_alone() {
        let scheme =
            IsolatedScheme::new(PathBuf::from(r"C:\dev\target\debug\skillport-desktop.exe"));
        let installed =
            ProtocolRegistration::new(scheme.0.scheme(), "com.example.test", this_exe());
        registry::write(&installed).expect("plant the installed registration");
        assert_eq!(
            ensure_registered(&scheme.0).expect("self-check"),
            RepairOutcome::Unchanged(ProtocolStatus::OwnedElsewhere)
        );
        assert_eq!(
            registry::read(&scheme.0).expect("read").command,
            Some(installed.command())
        );
    }
}
