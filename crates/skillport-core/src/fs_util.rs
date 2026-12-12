//! Cross-domain filesystem helper: the canonical `spawn_blocking` wrapper for
//! running synchronous `std::fs` work from async contexts.
//!
//! Heavy IO (recursive copy/delete/traversal, batch writes, directory moves)
//! must go through [`run_blocking_fs_with`] (typed domain errors) so the
//! async runtime workers are never blocked by disk latency. The closure runs
//! on the process-wide core runtime's blocking pool
//! ([`crate::runtime::spawn_blocking`]), whatever executor awaits the wrapper. Domain
//! modules re-export or import this wrapper directly — do not introduce a
//! second wrapping pattern.

/// Run a synchronous filesystem task on the core runtime's blocking-thread
/// pool, mapping a failed join (panic, cancellation, runtime shutdown) into the
/// caller's error type via `join_error`.
///
/// Typed-error domains (e.g. `InstallationError`, `ScannerError`) call this
/// with their own join-error constructor so the task error type flows through
/// unchanged.
pub async fn run_blocking_fs_with<T, E, F>(
    label: &'static str,
    task: F,
    join_error: fn(&'static str, String) -> E,
) -> Result<T, E>
where
    T: Send + 'static,
    E: Send + 'static,
    F: FnOnce() -> Result<T, E> + Send + 'static,
{
    #[cfg(test)]
    let _benchmark_span = tracing::info_span!("blocking_fs_await", phase = label);
    match crate::runtime::spawn_blocking(task).await {
        Ok(result) => result,
        Err(e) => Err(join_error(label, e.to_string())),
    }
}

pub(crate) const RENAME_DELAY: std::time::Duration = std::time::Duration::from_millis(50);

pub(crate) fn can_retry_rename(error: &std::io::Error, attempt: usize) -> bool {
    cfg!(windows) && attempt < 40 && matches!(error.raw_os_error(), Some(5 | 32))
}

/// `std::fs::rename` that retries transient Windows sharing/access failures.
///
/// On Windows, antivirus or the indexer can briefly hold a handle inside a
/// directory that was just written, so renaming it fails with OS error 5
/// (access denied) or 32 (sharing violation). Retries for up to ~2 s; other
/// platforms and other errors return immediately. Blocking: call it inside a
/// `run_blocking_fs_with` closure.
pub(crate) fn rename_with_retry(
    source: &std::path::Path,
    target: &std::path::Path,
) -> std::io::Result<()> {
    for attempt in 1.. {
        match std::fs::rename(source, target) {
            Ok(()) => return Ok(()),
            Err(error) if can_retry_rename(&error, attempt) => {
                std::thread::sleep(RENAME_DELAY);
            }
            Err(error) => return Err(error),
        }
    }
    unreachable!("rename retry loop always returns")
}

#[cfg(test)]
mod tests {
    use super::run_blocking_fs_with;
    use crate::runtime::tests::block_on_without_tokio;

    #[derive(Debug, PartialEq)]
    enum TestError {
        Domain(&'static str),
        Join(&'static str, String),
    }

    fn join_error(label: &'static str, message: String) -> TestError {
        TestError::Join(label, message)
    }

    #[test]
    fn runs_blocking_work_without_an_ambient_tokio_runtime() {
        let result = block_on_without_tokio(run_blocking_fs_with(
            "probe",
            || Ok::<_, TestError>(std::thread::current().name().map(str::to_owned)),
            join_error,
        ));
        assert_eq!(result, Ok(Some("skillport-core".to_owned())));
    }

    #[tokio::test]
    async fn preserves_the_closure_domain_error() {
        let result: Result<(), _> =
            run_blocking_fs_with("copy", || Err(TestError::Domain("denied")), join_error).await;
        assert_eq!(result, Err(TestError::Domain("denied")));
    }

    #[tokio::test]
    async fn maps_a_panicking_closure_to_the_join_error() {
        let result: Result<(), TestError> =
            run_blocking_fs_with("copy", || panic!("disk gone"), join_error).await;
        assert_eq!(
            result,
            Err(TestError::Join(
                "copy",
                "task panicked: disk gone".to_owned()
            ))
        );
    }
}
