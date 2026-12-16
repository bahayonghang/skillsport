mod error;

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use fs2::FileExt;
use sha2::{Digest, Sha256};

use crate::fs_util::run_blocking_fs_with;
use crate::targets::{ActiveTarget, TargetKind};

pub use error::CentralMutationError;

const RETRY_INTERVAL: Duration = Duration::from_millis(25);
pub const DEFAULT_CENTRAL_MUTATION_TIMEOUT: Duration = Duration::from_secs(10);

#[cfg(test)]
static DEFAULT_LOCK_TEST_MUTEX: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[cfg(test)]
thread_local! {
    static TEST_LOCK_PATH: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Scoped Local lock isolation for current-thread service benchmarks.
#[cfg(test)]
pub(crate) struct TestMutationLockPathGuard {
    previous: Option<PathBuf>,
    _current_thread: std::marker::PhantomData<std::rc::Rc<()>>,
}

#[cfg(test)]
pub(crate) fn use_test_mutation_lock_path(path: PathBuf) -> TestMutationLockPathGuard {
    TestMutationLockPathGuard {
        previous: TEST_LOCK_PATH.with(|cell| cell.replace(Some(path))),
        _current_thread: std::marker::PhantomData,
    }
}

#[cfg(test)]
impl Drop for TestMutationLockPathGuard {
    fn drop(&mut self) {
        TEST_LOCK_PATH.with(|cell| cell.replace(self.previous.take()));
    }
}

#[derive(Debug)]
pub struct CentralMutationGuard {
    file: File,
    operation: &'static str,
    waited: Duration,
    #[cfg(test)]
    _test_guard: Option<tokio::sync::MutexGuard<'static, ()>>,
}

impl CentralMutationGuard {
    pub fn operation(&self) -> &'static str {
        self.operation
    }

    pub fn waited(&self) -> Duration {
        self.waited
    }
}

impl Drop for CentralMutationGuard {
    fn drop(&mut self) {
        if FileExt::unlock(&self.file).is_err() {
            tracing::warn!(
                operation = self.operation,
                "failed to unlock Central mutation file"
            );
        }
    }
}

pub async fn acquire_central_mutation_guard(
    operation: &'static str,
    timeout: Duration,
) -> Result<CentralMutationGuard, CentralMutationError> {
    acquire_default_mutation_guard_at(
        crate::paths::central_mutation_lock_path(),
        true,
        operation,
        timeout,
    )
    .await
}

pub async fn acquire_target_mutation_guard(
    target: &ActiveTarget,
    operation: &'static str,
    timeout: Duration,
) -> Result<CentralMutationGuard, CentralMutationError> {
    acquire_target_mutation_guard_by_id(target.id(), target.kind(), operation, timeout).await
}

pub(crate) async fn acquire_target_mutation_guard_by_id(
    target_id: &str,
    target_kind: TargetKind,
    operation: &'static str,
    timeout: Duration,
) -> Result<CentralMutationGuard, CentralMutationError> {
    let path = target_mutation_lock_path(target_id, target_kind);
    acquire_default_mutation_guard_at(
        path,
        matches!(target_kind, TargetKind::Local),
        operation,
        timeout,
    )
    .await
}

#[cfg(not(test))]
async fn acquire_default_mutation_guard_at(
    path: PathBuf,
    _use_default_test_mutex: bool,
    operation: &'static str,
    timeout: Duration,
) -> Result<CentralMutationGuard, CentralMutationError> {
    acquire_central_mutation_guard_at(path, operation, timeout).await
}

#[cfg(test)]
async fn acquire_default_mutation_guard_at(
    path: PathBuf,
    use_default_test_mutex: bool,
    operation: &'static str,
    timeout: Duration,
) -> Result<CentralMutationGuard, CentralMutationError> {
    if let Some(isolated_path) = TEST_LOCK_PATH.with(|cell| cell.borrow().clone()) {
        return acquire_central_mutation_guard_at(isolated_path, operation, timeout).await;
    }
    if !use_default_test_mutex {
        return acquire_central_mutation_guard_at(path, operation, timeout).await;
    }
    let test_guard = if timeout.is_zero() {
        DEFAULT_LOCK_TEST_MUTEX
            .try_lock()
            .map_err(|_| CentralMutationError::Busy { operation })?
    } else {
        // Unrelated parallel tests sharing the default Local lock serialize here without
        // consuming the caller's production timeout; real file-lock contention still
        // enforces `timeout` inside `acquire_central_mutation_guard_at`.
        DEFAULT_LOCK_TEST_MUTEX.lock().await
    };
    let mut guard = acquire_central_mutation_guard_at(path, operation, timeout).await?;
    guard._test_guard = Some(test_guard);
    Ok(guard)
}

fn target_mutation_lock_path(target_id: &str, target_kind: TargetKind) -> PathBuf {
    if matches!(target_kind, TargetKind::Local) {
        return crate::paths::central_mutation_lock_path();
    }

    let kind = match target_kind {
        TargetKind::Local => "local",
        TargetKind::Ssh => "ssh",
        TargetKind::Wsl => "wsl",
    };
    let digest = crate::hashing::encode_lower_hex(Sha256::digest(target_id.as_bytes()).as_ref());
    remote_target_lock_dir().join(format!("central-mutation-{kind}-{digest}.lock"))
}

#[cfg(not(test))]
fn remote_target_lock_dir() -> PathBuf {
    crate::paths::central_mutation_lock_path()
        .parent()
        .expect("Central mutation lock path always has a locks directory")
        .to_path_buf()
}

#[cfg(test)]
fn remote_target_lock_dir() -> PathBuf {
    std::env::temp_dir()
        .join(format!(
            "skillport-central-mutation-tests-{}",
            std::process::id()
        ))
        .join("locks")
}

pub(crate) async fn acquire_central_mutation_guard_at(
    path: PathBuf,
    operation: &'static str,
    timeout: Duration,
) -> Result<CentralMutationGuard, CentralMutationError> {
    run_blocking_fs_with(
        "acquire Central mutation lock",
        move || acquire_lock_blocking(&path, operation, timeout),
        CentralMutationError::task_join,
    )
    .await
}

fn acquire_lock_blocking(
    path: &Path,
    operation: &'static str,
    timeout: Duration,
) -> Result<CentralMutationGuard, CentralMutationError> {
    let parent = path.parent().ok_or_else(|| {
        CentralMutationError::io(
            "Central mutation lock path has no parent",
            std::io::Error::new(std::io::ErrorKind::InvalidInput, path.display().to_string()),
        )
    })?;
    std::fs::create_dir_all(parent).map_err(|error| {
        CentralMutationError::io("Failed to create Central mutation lock directory", error)
    })?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|error| CentralMutationError::io("Failed to open Central mutation lock", error))?;

    let started = Instant::now();
    loop {
        match file.try_lock_exclusive() {
            Ok(()) => {
                let waited = started.elapsed();
                tracing::debug!(
                    operation,
                    waited_ms = waited.as_millis(),
                    "acquired Central mutation lock"
                );
                return Ok(CentralMutationGuard {
                    file,
                    operation,
                    waited,
                    #[cfg(test)]
                    _test_guard: None,
                });
            }
            Err(error) if is_lock_contention(&error) => {
                if timeout.is_zero() {
                    return Err(CentralMutationError::Busy { operation });
                }
                if started.elapsed() >= timeout {
                    return Err(CentralMutationError::Timeout {
                        operation,
                        timeout_ms: timeout.as_millis(),
                    });
                }
                std::thread::sleep(RETRY_INTERVAL.min(timeout.saturating_sub(started.elapsed())));
            }
            Err(error) => {
                return Err(CentralMutationError::io(
                    "Failed to acquire Central mutation lock",
                    error,
                ));
            }
        }
    }
}

fn is_lock_contention(error: &std::io::Error) -> bool {
    #[cfg(windows)]
    {
        // Windows reports sharing/lock violations as Uncategorized.
        error.kind() == std::io::ErrorKind::WouldBlock
            || matches!(error.raw_os_error(), Some(32 | 33))
    }

    #[cfg(not(windows))]
    {
        error.kind() == std::io::ErrorKind::WouldBlock
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    const HELPER_ENV: &str = "SKILLPORT_CENTRAL_LOCK_HELPER";
    const LOCK_PATH_ENV: &str = "SKILLPORT_CENTRAL_LOCK_PATH";
    const READY_PATH_ENV: &str = "SKILLPORT_CENTRAL_LOCK_READY";

    #[tokio::test]
    async fn central_mutation_lock_process_helper() {
        if std::env::var_os(HELPER_ENV).is_none() {
            return;
        }
        let lock_path = PathBuf::from(std::env::var_os(LOCK_PATH_ENV).unwrap());
        let ready_path = PathBuf::from(std::env::var_os(READY_PATH_ENV).unwrap());
        let _guard =
            acquire_central_mutation_guard_at(lock_path, "process helper", Duration::from_secs(5))
                .await
                .unwrap();
        std::fs::write(&ready_path, b"ready").unwrap();
        std::thread::sleep(Duration::from_secs(30));
    }

    #[tokio::test]
    async fn independent_process_contention_times_out_and_crash_releases_lock() {
        let temp = tempfile::tempdir().unwrap();
        let lock_path = temp.path().join("central-mutation.lock");
        let ready_path = temp.path().join("ready");
        let mut child = Command::new(std::env::current_exe().unwrap())
            .arg("central_mutation_lock_process_helper")
            .arg("--nocapture")
            .env(HELPER_ENV, "1")
            .env(LOCK_PATH_ENV, &lock_path)
            .env(READY_PATH_ENV, &ready_path)
            .spawn()
            .unwrap();

        let started = Instant::now();
        while !ready_path.exists() && started.elapsed() < Duration::from_secs(10) {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(
            ready_path.exists(),
            "helper process did not acquire the lock"
        );

        let error = acquire_central_mutation_guard_at(
            lock_path.clone(),
            "contender",
            Duration::from_millis(100),
        )
        .await
        .unwrap_err();
        assert!(
            matches!(error, CentralMutationError::Timeout { .. }),
            "unexpected contention error: {error:?}"
        );

        child.kill().unwrap();
        child.wait().unwrap();
        let _guard =
            acquire_central_mutation_guard_at(lock_path, "after crash", Duration::from_secs(2))
                .await
                .unwrap();
    }

    #[test]
    fn remote_target_lock_paths_are_digest_scoped_and_local_stays_compatible() {
        assert_eq!(
            target_mutation_lock_path("local", TargetKind::Local),
            crate::paths::central_mutation_lock_path()
        );
        let ssh_a = target_mutation_lock_path("ssh-a", TargetKind::Ssh);
        let ssh_a_again = target_mutation_lock_path("ssh-a", TargetKind::Ssh);
        let ssh_b = target_mutation_lock_path("ssh-b", TargetKind::Ssh);
        let wsl_a = target_mutation_lock_path("ssh-a", TargetKind::Wsl);
        assert_eq!(ssh_a, ssh_a_again);
        assert_ne!(ssh_a, ssh_b);
        assert_ne!(ssh_a, wsl_a);
        let filename = ssh_a.file_name().unwrap().to_string_lossy();
        assert!(!filename.contains("ssh-a"));
        assert!(filename.starts_with("central-mutation-ssh-"));
        assert_ne!(
            ssh_a.parent(),
            crate::paths::central_mutation_lock_path().parent(),
            "remote target tests must not write into the user's app-data locks directory"
        );
    }

    #[tokio::test]
    async fn different_target_guards_do_not_contend() {
        let temp = tempfile::tempdir().unwrap();
        let first = temp.path().join("target-a.lock");
        let second = temp.path().join("target-b.lock");
        let _first =
            acquire_central_mutation_guard_at(first, "target a", Duration::from_millis(100))
                .await
                .unwrap();
        let _second =
            acquire_central_mutation_guard_at(second, "target b", Duration::from_millis(100))
                .await
                .unwrap();
    }

    #[tokio::test]
    async fn same_target_file_lock_serializes_without_default_mutex() {
        let temp = tempfile::tempdir().unwrap();
        let lock = temp.path().join("same-target.lock");
        let _holder =
            acquire_central_mutation_guard_at(lock.clone(), "holder", Duration::from_secs(2))
                .await
                .unwrap();
        let error =
            acquire_central_mutation_guard_at(lock, "import or delete", Duration::from_millis(80))
                .await
                .unwrap_err();
        assert!(
            matches!(error, CentralMutationError::Timeout { .. }),
            "same-target import/delete/update must serialize: {error:?}"
        );
    }

    #[tokio::test]
    async fn default_test_mutex_wait_does_not_consume_positive_timeout() {
        let holder = acquire_target_mutation_guard(
            &ActiveTarget::Local,
            "unrelated test holder",
            Duration::from_secs(5),
        )
        .await
        .unwrap();

        let waiter = tokio::spawn(async {
            acquire_target_mutation_guard(
                &ActiveTarget::Local,
                "queued test waiter",
                Duration::from_millis(50),
            )
            .await
        });

        tokio::time::sleep(Duration::from_millis(120)).await;
        drop(holder);

        let guard = waiter
            .await
            .unwrap()
            .expect("waiting on unrelated tests in DEFAULT_LOCK_TEST_MUTEX must not time out");
        assert_eq!(guard.operation(), "queued test waiter");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn isolated_and_remote_guards_do_not_block_behind_default_test_mutex() {
        let temp = tempfile::tempdir().unwrap();
        let _local_holder = acquire_target_mutation_guard(
            &ActiveTarget::Local,
            "local holder",
            Duration::from_secs(5),
        )
        .await
        .unwrap();

        let busy = acquire_target_mutation_guard(
            &ActiveTarget::Local,
            "local zero-timeout probe",
            Duration::ZERO,
        )
        .await
        .unwrap_err();
        assert!(
            matches!(busy, CentralMutationError::Busy { .. }),
            "{busy:?}"
        );

        let remote_id = format!("isolated-ssh-{}", uuid::Uuid::new_v4());
        let _remote = acquire_target_mutation_guard_by_id(
            &remote_id,
            TargetKind::Ssh,
            "remote guard",
            Duration::ZERO,
        )
        .await
        .expect("remote target guard must not contend with Local default test mutex");

        let _isolated_scope = use_test_mutation_lock_path(temp.path().join("isolated.lock"));
        let _isolated = acquire_target_mutation_guard(
            &ActiveTarget::Local,
            "isolated local guard",
            Duration::ZERO,
        )
        .await
        .expect("isolated TEST_LOCK_PATH guard must not contend with Local default test mutex");
    }
}
