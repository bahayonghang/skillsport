//! Single instance (spec D31): one primary process per data directory.
//!
//! Windows: a named mutex (`CreateMutexW`) decides who is primary; the primary
//! listens on a named pipe. Unix: the local socket itself is the lock (connect
//! succeeds -> secondary). Both use `interprocess` local sockets, which reject
//! remote pipe clients on Windows.
//!
//! Wire protocol, one connection per forward:
//! 1. primary -> secondary: primary PID, `u32` little endian. On Windows the
//!    secondary passes it to `AllowSetForegroundWindow` so the primary may take
//!    the foreground (the secondary was started by the user and owns it).
//! 2. secondary -> primary: `u32` LE length + JSON [`ForwardFrame`], at most
//!    [`MAX_FRAME_BYTES`].
//! 3. primary -> secondary: one ack byte after the argv reached the sink.
//!
//! The argv is untrusted: the receiver validates it with
//! [`super::launch_args::classify_args`] like a cold-start argv. Nothing is
//! logged except error kinds.

use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use interprocess::local_socket::{prelude::*, GenericNamespaced, ListenerOptions, Name, Stream};
use serde::{Deserialize, Serialize};

/// Largest accepted argv frame. A Windows command line is at most 32 767 UTF-16
/// units; 64 KiB of JSON is above any real launch.
pub const MAX_FRAME_BYTES: usize = 64 * 1024;
/// How long a second launch waits for the primary's pipe (it may still be
/// starting).
pub const FORWARD_TIMEOUT: Duration = Duration::from_secs(5);
const FRAME_VERSION: u32 = 1;
const ACK: u8 = 1;
const RETRY_INTERVAL: Duration = Duration::from_millis(25);

/// Mutex and pipe names of one instance scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceName {
    seed: String,
    mutex: String,
    pipe: String,
}

impl InstanceName {
    /// Names scoped to `app_id` and the data directory, so a development build
    /// on an isolated data dir never forwards to the installed app, and two
    /// users never share a pipe. The 1.x Tauri plugin used other names, so a
    /// running 1.x instance is never mistaken for a 2.0 primary.
    pub fn for_data_dir(app_id: &str, data_dir: &Path) -> Self {
        let scope = format!("{:016x}", fnv1a(normalized(data_dir).as_bytes()));
        Self {
            seed: app_id.to_string(),
            mutex: format!(r"Local\{app_id}.{scope}"),
            pipe: format!("{app_id}.{scope}.ipc"),
        }
    }

    pub fn mutex(&self) -> &str {
        &self.mutex
    }

    pub fn pipe(&self) -> &str {
        &self.pipe
    }

    #[cfg(test)]
    pub(crate) fn seed(&self) -> &str {
        &self.seed
    }

    fn socket_name(&self) -> io::Result<Name<'_>> {
        self.pipe.as_str().to_ns_name::<GenericNamespaced>()
    }
}

/// Result of [`acquire`].
pub enum Acquired {
    /// This process is the primary and is listening for forwards.
    Primary(PrimaryInstance),
    /// Another process is primary; call [`forward`] and exit.
    Secondary,
}

/// Holds the instance lock and the listener thread. Dropping it releases both.
pub struct PrimaryInstance {
    name: InstanceName,
    stop: Arc<AtomicBool>,
    listener: Option<thread::JoinHandle<()>>,
    #[cfg(windows)]
    _mutex: windows_mutex::NamedMutex,
}

impl Drop for PrimaryInstance {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wake the blocking accept so the listener thread sees the flag. The
        // wake connection must stay open until the accept returned: Windows
        // `ConnectNamedPipe` silently skips a client that already hung up.
        let wake = self.name.socket_name().and_then(Stream::connect).ok();
        // The pipe name is free again only once the listener is dropped. If
        // the wake connection failed the thread is left to the process exit
        // rather than risking a hang here.
        if let (Some(_wake), Some(listener)) = (wake, self.listener.take()) {
            let _ = listener.join();
        }
    }
}

/// What the secondary learned from a successful forward.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForwardReceipt {
    pub primary_pid: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum ForwardError {
    #[error("the primary instance did not accept a connection")]
    Unreachable(#[source] io::Error),
    #[error("the primary instance closed the connection")]
    Protocol(#[source] io::Error),
    #[error("the launch arguments are too large to forward")]
    TooLarge,
}

#[derive(Debug, Serialize, Deserialize)]
struct ForwardFrame {
    version: u32,
    argv: Vec<String>,
}

/// Become primary or learn that another instance is. As primary, every argv a
/// later launch forwards is passed to `on_forward` on a listener thread.
pub fn acquire<F>(name: &InstanceName, on_forward: F) -> io::Result<Acquired>
where
    F: Fn(Vec<String>) + Send + Sync + 'static,
{
    #[cfg(windows)]
    let mutex = match windows_mutex::NamedMutex::create(name.mutex())? {
        Some(mutex) => mutex,
        None => return Ok(Acquired::Secondary),
    };
    #[cfg(not(windows))]
    if Stream::connect(name.socket_name()?).is_ok() {
        return Ok(Acquired::Secondary);
    }

    let listener = ListenerOptions::new()
        .name(name.socket_name()?)
        .try_overwrite(cfg!(not(windows)))
        .create_sync()?;
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    let on_forward = Arc::new(on_forward);
    let listener = thread::Builder::new()
        .name("skillport-single-instance".into())
        .spawn(move || {
            for connection in listener.incoming() {
                if thread_stop.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(connection) = connection else {
                    tracing::warn!(code = "single_instance_accept_failed", "Accept failed");
                    continue;
                };
                let on_forward = on_forward.clone();
                // One short thread per connection so a stalled client cannot
                // block later launches.
                let _ = thread::Builder::new()
                    .name("skillport-single-instance-conn".into())
                    .spawn(move || {
                        if let Err(error) = serve(connection, &*on_forward) {
                            tracing::warn!(
                                code = "single_instance_forward_rejected",
                                kind = ?error.kind(),
                                "Rejected a forwarded launch"
                            );
                        }
                    });
            }
        })?;

    Ok(Acquired::Primary(PrimaryInstance {
        name: name.clone(),
        stop,
        listener: Some(listener),
        #[cfg(windows)]
        _mutex: mutex,
    }))
}

/// Send `argv` to the primary, retrying the connection until `timeout`.
pub fn forward(
    name: &InstanceName,
    argv: &[String],
    timeout: Duration,
) -> Result<ForwardReceipt, ForwardError> {
    let payload = serde_json::to_vec(&ForwardFrame {
        version: FRAME_VERSION,
        argv: argv.to_vec(),
    })
    .map_err(|error| ForwardError::Protocol(error.into()))?;
    let length = u32::try_from(payload.len()).map_err(|_| ForwardError::TooLarge)?;

    let mut stream = connect_with_retry(name, timeout).map_err(ForwardError::Unreachable)?;
    let primary_pid = read_u32(&mut stream).map_err(ForwardError::Protocol)?;
    #[cfg(windows)]
    super::foreground::allow_foreground(primary_pid);

    let mut ack = [0u8; 1];
    stream
        .write_all(&length.to_le_bytes())
        .and_then(|()| stream.write_all(&payload))
        .and_then(|()| stream.read_exact(&mut ack))
        .map_err(ForwardError::Protocol)?;
    if ack[0] != ACK {
        return Err(ForwardError::Protocol(io::ErrorKind::InvalidData.into()));
    }
    Ok(ForwardReceipt { primary_pid })
}

fn connect_with_retry(name: &InstanceName, timeout: Duration) -> io::Result<Stream> {
    let deadline = Instant::now() + timeout;
    loop {
        match Stream::connect(name.socket_name()?) {
            Ok(stream) => return Ok(stream),
            Err(error) if Instant::now() >= deadline => return Err(error),
            Err(_) => thread::sleep(RETRY_INTERVAL),
        }
    }
}

fn serve(mut stream: Stream, on_forward: &dyn Fn(Vec<String>)) -> io::Result<()> {
    stream.write_all(&std::process::id().to_le_bytes())?;
    let length = read_u32(&mut stream)? as usize;
    if length > MAX_FRAME_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut payload = vec![0u8; length];
    stream.read_exact(&mut payload)?;
    let frame: ForwardFrame = serde_json::from_slice(&payload)
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
    if frame.version != FRAME_VERSION {
        return Err(io::ErrorKind::InvalidData.into());
    }
    on_forward(frame.argv);
    stream.write_all(&[ACK])
}

fn read_u32(stream: &mut Stream) -> io::Result<u32> {
    let mut bytes = [0u8; 4];
    stream.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

/// The data dir as a scope key: Windows paths compare case-insensitively.
fn normalized(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text.into_owned()
    }
}

/// FNV-1a 64: stable across Rust releases, unlike `DefaultHasher`, so two
/// builds of 2.0 agree on the names.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[cfg(windows)]
mod windows_mutex {
    use std::io;

    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    /// A named mutex handle held for the primary's lifetime. It is never
    /// locked: its existence is the instance marker, and the kernel drops it
    /// when the last handle closes (including on crash).
    pub struct NamedMutex(HANDLE);

    // SAFETY: a mutex HANDLE is a process-wide kernel handle; closing it from
    // another thread is allowed.
    unsafe impl Send for NamedMutex {}
    unsafe impl Sync for NamedMutex {}

    impl NamedMutex {
        /// `Ok(None)` when another process already created the mutex.
        pub fn create(name: &str) -> io::Result<Option<Self>> {
            let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            // SAFETY: `wide` is a NUL-terminated UTF-16 string that outlives
            // the call; null security attributes mean the default DACL.
            let handle = unsafe { CreateMutexW(std::ptr::null(), 0, wide.as_ptr()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: reads the calling thread's last-error value set by
            // CreateMutexW above.
            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                // SAFETY: `handle` is a valid handle we own.
                unsafe { CloseHandle(handle) };
                return Ok(None);
            }
            Ok(Some(Self(handle)))
        }
    }

    impl Drop for NamedMutex {
        fn drop(&mut self) {
            // SAFETY: `self.0` is a valid handle owned by this value.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(test)]
mod tests;
