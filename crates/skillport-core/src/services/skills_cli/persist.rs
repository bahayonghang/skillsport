//! Retry only the same synced temporary file, never replay a mutation.
//! Call only on the blocking pool, with any existing guard and lease held.
use super::SkillsCliError;
use std::path::Path;
use tempfile::NamedTempFile;

#[cfg(not(windows))]
pub(super) fn persist(
    temp: NamedTempFile,
    path: &Path,
    _: Option<&[u8]>,
) -> Result<(), SkillsCliError> {
    temp.persist(path).map(drop).map_err(failure)
}

fn failure(error: tempfile::PersistError) -> SkillsCliError {
    SkillsCliError::Io {
        context: "replace Skills CLI lock",
        source: error.error,
    }
}

#[cfg(windows)]
pub(super) fn persist(
    mut temp: NamedTempFile,
    path: &Path,
    expected: Option<&[u8]>,
) -> Result<(), SkillsCliError> {
    let original = snapshot(path);
    if let Some(expected) = expected {
        match &original {
            Some(Snapshot::File(_, _, bytes)) if bytes == expected => {}
            Some(_) => return Err(SkillsCliError::RecoveryRequired),
            None => {} // Unverifiable: retain single-attempt behaviour.
        }
    }

    let mut attempt = 1;
    loop {
        let error = match temp.persist(path) {
            Ok(_) => return Ok(()),
            Err(error) => error,
        };
        if !crate::fs_util::can_retry_rename(&error.error, attempt) || original.is_none() {
            return Err(failure(error));
        }
        temp = error.file;
        #[cfg(test)]
        if !test::on_retry(path, attempt) {
            std::thread::sleep(crate::fs_util::RENAME_DELAY);
        }
        #[cfg(not(test))]
        std::thread::sleep(crate::fs_util::RENAME_DELAY);
        if snapshot(path) != original {
            return Err(SkillsCliError::RecoveryRequired);
        }
        attempt += 1;
    }
}

#[cfg(windows)]
#[derive(PartialEq)]
enum Snapshot {
    Missing,
    File(u64, u64, Vec<u8>),
}

// Do not follow reparse points or read an unbounded export to enable retries.
#[cfg(windows)]
fn snapshot(path: &Path) -> Option<Snapshot> {
    use std::fs::File;
    use std::io::Read;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
    };
    let file = match File::options()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Some(Snapshot::Missing)
        }
        Err(_) => return None,
    };
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return None;
    }
    const LIMIT: u64 = 1_048_576;
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 == meta.len() && meta.len() <= LIMIT)
        .then(|| Snapshot::File(meta.creation_time(), meta.last_write_time(), bytes))
}

#[cfg(all(test, windows))]
pub(super) mod test {
    use super::*;
    use std::cell::RefCell;
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};

    type Hook = Box<dyn FnMut(&Path, usize)>;
    thread_local! {
        static HOOK: RefCell<Option<Hook>> = const { RefCell::new(None) };
    }
    pub(super) fn on_retry(path: &Path, attempt: usize) -> bool {
        HOOK.with_borrow_mut(|hook| {
            hook.as_mut().is_some_and(|f| {
                f(path, attempt);
                true
            })
        })
    }
    pub(crate) fn deny_delete(
        path: &Path,
        then: impl FnMut(&Path, usize) + 'static,
        write: impl FnOnce(),
    ) {
        let mut held = Some(
            std::fs::File::options()
                .read(true)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .open(path)
                .unwrap(),
        );
        let mut then = then;
        HOOK.set(Some(Box::new(move |path, attempt| {
            drop(held.take());
            then(path, attempt);
        })));
        write();
        HOOK.set(None);
    }

    #[test]
    fn only_windows_sharing_and_access_denials_can_retry_before_the_limit() {
        use crate::fs_util::can_retry_rename;
        for code in [5, 32] {
            let error = std::io::Error::from_raw_os_error(code);
            assert!(can_retry_rename(&error, 39));
            assert!(!can_retry_rename(&error, 40));
        }
        assert!(!can_retry_rename(&std::io::Error::from_raw_os_error(2), 1));
    }
}
