//! Allocation-bounded readers for untrusted HTTP bodies and local files.
//!
//! This module owns only the incremental read mechanisms. Callers choose the
//! policy and map these errors into their domain-specific error enums.

use futures_util::StreamExt;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadLimit {
    pub label: &'static str,
    pub max_bytes: u64,
}

impl ReadLimit {
    pub const fn new(label: &'static str, max_bytes: u64) -> Self {
        Self { label, max_bytes }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BoundedReadError {
    #[error("{label} exceeds the resource budget ({actual} bytes > {limit} bytes).")]
    LimitExceeded {
        label: &'static str,
        actual: u64,
        limit: u64,
    },

    #[error("Failed to read {label}.")]
    Http { label: &'static str },

    #[error("Timed out while reading {label}.")]
    Timeout { label: &'static str },

    #[error("Failed to read {label}: {source}")]
    Io {
        label: &'static str,
        #[source]
        source: io::Error,
    },

    #[error("{label} is not valid UTF-8.")]
    InvalidUtf8 { label: &'static str },
}

impl BoundedReadError {
    pub fn actual_and_limit(&self) -> Option<(u64, u64)> {
        match self {
            Self::LimitExceeded { actual, limit, .. } => Some((*actual, *limit)),
            _ => None,
        }
    }
}

pub async fn read_response_bytes_bounded(
    response: reqwest::Response,
    limit: ReadLimit,
) -> Result<Vec<u8>, BoundedReadError> {
    read_response_bytes_with_progress(response, limit, |_| {}).await
}

/// Report cumulative bytes only after accepting each chunk under the budget.
pub async fn read_response_bytes_with_progress(
    response: reqwest::Response,
    limit: ReadLimit,
    mut progress: impl FnMut(u64),
) -> Result<Vec<u8>, BoundedReadError> {
    if let Some(content_length) = response.content_length() {
        reject_size(limit, content_length)?;
    }

    let capacity = response
        .content_length()
        .unwrap_or(0)
        .min(limit.max_bytes)
        .try_into()
        .unwrap_or(usize::MAX);
    let mut output = Vec::with_capacity(capacity);
    let mut total = 0_u64;
    let mut stream = response.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| {
            if is_reqwest_timeout(&error) {
                BoundedReadError::Timeout { label: limit.label }
            } else {
                BoundedReadError::Http { label: limit.label }
            }
        })?;
        let chunk_len = u64::try_from(chunk.len()).map_err(|_| limit_overflow(limit))?;
        total = total
            .checked_add(chunk_len)
            .ok_or_else(|| limit_overflow(limit))?;
        reject_size(limit, total)?;
        output.extend_from_slice(&chunk);
        progress(total);
    }

    Ok(output)
}

pub async fn read_response_text_bounded(
    response: reqwest::Response,
    limit: ReadLimit,
) -> Result<String, BoundedReadError> {
    let bytes = read_response_bytes_bounded(response, limit).await?;
    String::from_utf8(bytes).map_err(|_| BoundedReadError::InvalidUtf8 { label: limit.label })
}

pub fn read_file_bytes_bounded(path: &Path, limit: ReadLimit) -> Result<Vec<u8>, BoundedReadError> {
    let file = File::open(path).map_err(|source| BoundedReadError::Io {
        label: limit.label,
        source,
    })?;
    let metadata_len = file
        .metadata()
        .map_err(|source| BoundedReadError::Io {
            label: limit.label,
            source,
        })?
        .len();
    read_open_file_bounded(file, metadata_len, limit)
}

pub fn read_file_text_bounded(path: &Path, limit: ReadLimit) -> Result<String, BoundedReadError> {
    let bytes = read_file_bytes_bounded(path, limit)?;
    String::from_utf8(bytes).map_err(|_| BoundedReadError::InvalidUtf8 { label: limit.label })
}

fn read_open_file_bounded(
    file: File,
    metadata_len: u64,
    limit: ReadLimit,
) -> Result<Vec<u8>, BoundedReadError> {
    reject_size(limit, metadata_len)?;
    let capacity = metadata_len
        .min(limit.max_bytes)
        .try_into()
        .unwrap_or(usize::MAX);
    let mut output = Vec::with_capacity(capacity);
    let read_limit = limit.max_bytes.saturating_add(1);
    file.take(read_limit)
        .read_to_end(&mut output)
        .map_err(|source| BoundedReadError::Io {
            label: limit.label,
            source,
        })?;
    let actual = u64::try_from(output.len()).map_err(|_| limit_overflow(limit))?;
    reject_size(limit, actual)?;
    Ok(output)
}

pub fn safe_utf8_prefix_bytes(value: &str, max_bytes: usize) -> &str {
    if value.len() <= max_bytes {
        return value;
    }
    let mut end = max_bytes;
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    &value[..end]
}

pub fn truncate_chars(value: &str, max_chars: usize) -> (&str, bool) {
    let Some((byte_index, _)) = value.char_indices().nth(max_chars) else {
        return (value, false);
    };
    (&value[..byte_index], true)
}

fn is_reqwest_timeout(error: &reqwest::Error) -> bool {
    if error.is_timeout() {
        return true;
    }
    let mut source = std::error::Error::source(error);
    while let Some(current) = source {
        if let Some(io_error) = current.downcast_ref::<io::Error>() {
            if io_error.kind() == io::ErrorKind::TimedOut {
                return true;
            }
        }
        source = current.source();
    }
    false
}

fn reject_size(limit: ReadLimit, actual: u64) -> Result<(), BoundedReadError> {
    if actual > limit.max_bytes {
        return Err(BoundedReadError::LimitExceeded {
            label: limit.label,
            actual,
            limit: limit.max_bytes,
        });
    }
    Ok(())
}

fn limit_overflow(limit: ReadLimit) -> BoundedReadError {
    BoundedReadError::LimitExceeded {
        label: limit.label,
        actual: u64::MAX,
        limit: limit.max_bytes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Seek, SeekFrom, Write};

    #[test]
    fn local_reader_rejects_growth_after_metadata() {
        let mut fixture = tempfile::NamedTempFile::new().unwrap();
        fixture.write_all(b"1234").unwrap();
        fixture.flush().unwrap();

        let mut reader = File::open(fixture.path()).unwrap();
        let metadata_len = reader.metadata().unwrap().len();
        fixture.as_file_mut().seek(SeekFrom::End(0)).unwrap();
        fixture.write_all(b"56789").unwrap();
        fixture.flush().unwrap();
        reader.seek(SeekFrom::Start(0)).unwrap();

        let error = read_open_file_bounded(reader, metadata_len, ReadLimit::new("test file", 8))
            .unwrap_err();
        assert_eq!(error.actual_and_limit(), Some((9, 8)));
    }

    #[test]
    fn local_text_reader_rejects_invalid_utf8_without_content_in_error() {
        let mut fixture = tempfile::NamedTempFile::new().unwrap();
        fixture
            .write_all(&[0xff, b's', b'e', b'c', b'r', b'e', b't'])
            .unwrap();
        let error =
            read_file_text_bounded(fixture.path(), ReadLimit::new("skill file", 64)).unwrap_err();
        assert!(matches!(error, BoundedReadError::InvalidUtf8 { .. }));
        assert!(!error.to_string().contains("secret"));
    }

    #[test]
    fn utf8_helpers_preserve_scalar_and_byte_boundaries() {
        let value = format!("{}{}e\u{301}", "中".repeat(8_000), "🙂");
        let (prefix, truncated) = truncate_chars(&value, 8_000);
        assert!(truncated);
        assert_eq!(prefix.chars().count(), 8_000);
        assert!(prefix.chars().all(|ch| ch == '中'));

        assert_eq!(safe_utf8_prefix_bytes("中🙂a", 0), "");
        assert_eq!(safe_utf8_prefix_bytes("中🙂a", 3), "中");
        assert_eq!(safe_utf8_prefix_bytes("中🙂a", 6), "中");
        assert_eq!(safe_utf8_prefix_bytes("中🙂a", 7), "中🙂");
        assert_eq!(safe_utf8_prefix_bytes("ascii", 99), "ascii");
    }

    #[tokio::test]
    async fn response_reader_classifies_stalled_chunked_stream_as_timeout() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::mpsc;
        use std::time::Duration;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("addr");
        let (release_tx, release_rx) = mpsc::channel::<()>();

        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut request_buf = [0_u8; 2048];
            let _ = stream.read(&mut request_buf);
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\nhello\r\n",
            );
            let _ = stream.flush();
            let _ = release_rx.recv_timeout(Duration::from_secs(2));
        });

        let client = reqwest::Client::builder()
            .no_proxy()
            .read_timeout(Duration::from_millis(150))
            .timeout(Duration::from_secs(5))
            .build()
            .expect("client");

        let response = client
            .get(format!("http://{address}/stalled"))
            .send()
            .await
            .expect("headers should arrive before read timeout");
        let error = read_response_bytes_bounded(response, ReadLimit::new("test archive", 1024))
            .await
            .expect_err("stalled stream should fail");

        let _ = release_tx.send(());
        server.join().expect("server join");

        assert!(
            matches!(
                error,
                BoundedReadError::Timeout {
                    label: "test archive"
                }
            ),
            "expected Timeout, got: {error:?}"
        );
        assert_eq!(error.to_string(), "Timed out while reading test archive.");
    }

    #[tokio::test]
    async fn response_reader_classifies_abrupt_socket_drop_as_http() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::time::Duration;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("addr");

        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut request_buf = [0_u8; 2048];
            let _ = stream.read(&mut request_buf);
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 64\r\nConnection: close\r\n\r\npartial",
            );
            let _ = stream.flush();
            drop(stream);
        });

        let client = reqwest::Client::builder()
            .no_proxy()
            .read_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(5))
            .build()
            .expect("client");

        let response = client
            .get(format!("http://{address}/truncated"))
            .send()
            .await
            .expect("headers should arrive");
        let error = read_response_bytes_bounded(response, ReadLimit::new("test archive", 1024))
            .await
            .expect_err("abrupt disconnect should fail");

        server.join().expect("server join");

        assert!(
            matches!(
                error,
                BoundedReadError::Http {
                    label: "test archive"
                }
            ),
            "expected Http, got: {error:?}"
        );
    }
}
