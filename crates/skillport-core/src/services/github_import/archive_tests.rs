use super::*;
use crate::services::github_import::pat::{
    build_github_archive_client, github_archive_client, GITHUB_ARCHIVE_CONNECT_TIMEOUT,
    GITHUB_ARCHIVE_READ_TIMEOUT, GITHUB_ARCHIVE_TOTAL_TIMEOUT,
};
use flate2::{write::GzEncoder, Compression};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

fn test_repo_ref() -> GitHubRepoRef {
    GitHubRepoRef {
        owner: "openai".to_string(),
        repo: "skills".to_string(),
        branch: "main".to_string(),
        normalized_url: "https://github.com/openai/skills".to_string(),
    }
}

fn direct_endpoint(base_url: String) -> [GitHubMirrorEndpoint; 1] {
    let leaked: &'static str = Box::leak(base_url.into_boxed_str());
    [GitHubMirrorEndpoint {
        label: "github",
        api_base: leaked,
        raw_base: leaked,
    }]
}

fn build_test_tar_gz(files: &[(&str, &[u8])]) -> Vec<u8> {
    let encoder = GzEncoder::new(Vec::new(), Compression::default());
    let mut tar = tar::Builder::new(encoder);
    for (path, content) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        tar.append_data(&mut header, format!("openai-skills-main/{path}"), *content)
            .expect("append archive entry");
    }
    tar.into_inner()
        .expect("finish tar")
        .finish()
        .expect("finish gzip")
}

fn write_http_chunk(stream: &mut TcpStream, bytes: &[u8]) {
    let header = format!("{:x}\r\n", bytes.len());
    stream.write_all(header.as_bytes()).expect("chunk size");
    stream.write_all(bytes).expect("chunk payload");
    stream.write_all(b"\r\n").expect("chunk crlf");
    stream.flush().expect("flush chunk");
}

fn drip_chunked_response(
    stream: &mut TcpStream,
    body: &[u8],
    chunk_count: usize,
    delay: Duration,
) -> Duration {
    let started = Instant::now();
    stream
        .write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n")
        .expect("write headers");
    stream.flush().expect("flush headers");

    let chunk_size = body.len().div_ceil(chunk_count).max(1);
    for (index, chunk) in body.chunks(chunk_size).enumerate() {
        if index > 0 {
            std::thread::sleep(delay);
        }
        write_http_chunk(stream, chunk);
    }
    stream.write_all(b"0\r\n\r\n").expect("write eof chunk");
    stream.flush().expect("flush eof");
    started.elapsed()
}

fn read_request_head(stream: &mut TcpStream) -> String {
    let mut buf = [0_u8; 4096];
    let n = stream.read(&mut buf).expect("read request");
    String::from_utf8_lossy(&buf[..n]).to_string()
}

#[tokio::test]
async fn github_archive_client_disables_automatic_redirects_and_uses_streaming_timeouts() {
    assert_eq!(GITHUB_ARCHIVE_CONNECT_TIMEOUT, Duration::from_secs(10));
    assert_eq!(GITHUB_ARCHIVE_READ_TIMEOUT, Duration::from_secs(30));
    assert_eq!(GITHUB_ARCHIVE_TOTAL_TIMEOUT, Duration::from_secs(300));

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("addr");
    let request_count = Arc::new(Mutex::new(0_usize));
    let count_clone = Arc::clone(&request_count);

    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let _ = read_request_head(&mut stream);
        *count_clone.lock().expect("lock") += 1;
        let response = format!(
            "HTTP/1.1 302 Found\r\nLocation: http://{address}/must-not-follow\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(response.as_bytes()).expect("write 302");
    });

    let client = github_archive_client().expect("archive client");
    let response = client
        .get(format!("http://{address}/initial"))
        .send()
        .await
        .expect("send request");
    assert_eq!(response.status(), StatusCode::FOUND);

    server.join().expect("server join");
    assert_eq!(*request_count.lock().expect("lock"), 1);
}

#[tokio::test]
async fn slow_drip_direct_200_archive_stream_succeeds_past_read_timeout() {
    let skill_body = format!(
        "---\nname: slow-drip\ndescription: slow drip archive test\n---\n{}\n",
        "payload-line-0123456789\n".repeat(40)
    );
    let archive = build_test_tar_gz(&[("skills/demo/SKILL.md", skill_body.as_bytes())]);
    let expected = archive.clone();

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("addr");
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let _ = read_request_head(&mut stream);
        drip_chunked_response(&mut stream, &archive, 10, Duration::from_millis(100))
    });

    let client = build_github_archive_client(
        Duration::from_secs(2),
        Duration::from_millis(600),
        Duration::from_secs(10),
    )
    .expect("test archive client");

    let base_url = format!("http://{address}");
    let endpoints = direct_endpoint(base_url.clone());
    let downloaded = download_repository_archive_with_test_endpoints(
        &client,
        &test_repo_ref(),
        None,
        ResourceBudget::default_skill(),
        &endpoints,
        &base_url,
    )
    .await
    .expect("slow-drip direct archive should succeed");

    let drip_duration = server.join().expect("server join");
    assert_eq!(downloaded, expected);
    assert!(
        drip_duration >= Duration::from_millis(700),
        "expected stream drip duration ({drip_duration:?}) to exceed 600ms read_timeout"
    );
    let snapshot = snapshot_from_repository_archive(&downloaded).expect("decode snapshot");
    assert!(snapshot.files.contains_key("skills/demo/SKILL.md"));
}

#[tokio::test]
async fn slow_drip_redirected_codeload_archive_stream_succeeds_without_forwarding_bearer() {
    let skill_body = format!(
        "---\nname: slow-drip-codeload\ndescription: redirected slow drip archive\n---\n{}\n",
        "codeload-line-9876543210\n".repeat(40)
    );
    let archive = build_test_tar_gz(&[("skills/demo/SKILL.md", skill_body.as_bytes())]);
    let expected = archive.clone();

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("addr");
    let requests = Arc::new(Mutex::new(Vec::<String>::new()));
    let requests_clone = Arc::clone(&requests);

    let server = std::thread::spawn(move || {
        let mut drip_duration = Duration::ZERO;
        for request_index in 0..2 {
            let (mut stream, _) = listener.accept().expect("accept");
            let request = read_request_head(&mut stream);
            requests_clone.lock().expect("lock").push(request);

            if request_index == 0 {
                let location =
                    format!("http://{address}/openai/skills/legacy.tar.gz/refs/heads/main");
                let response = format!(
                    "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                stream.write_all(response.as_bytes()).expect("write 302");
            } else {
                drip_duration =
                    drip_chunked_response(&mut stream, &archive, 10, Duration::from_millis(100));
            }
        }
        drip_duration
    });

    let client = build_github_archive_client(
        Duration::from_secs(2),
        Duration::from_millis(600),
        Duration::from_secs(10),
    )
    .expect("test archive client");

    let base_url = format!("http://{address}");
    let endpoints = direct_endpoint(base_url.clone());
    let downloaded = download_repository_archive_with_test_endpoints(
        &client,
        &test_repo_ref(),
        Some("test-pat-token"),
        ResourceBudget::default_skill(),
        &endpoints,
        &base_url,
    )
    .await
    .expect("slow-drip codeload archive should succeed");

    let drip_duration = server.join().expect("server join");
    assert_eq!(downloaded, expected);
    assert!(
        drip_duration >= Duration::from_millis(700),
        "expected codeload stream drip duration ({drip_duration:?}) to exceed 600ms read_timeout"
    );

    let captured = requests.lock().expect("lock");
    assert_eq!(captured.len(), 2);
    assert!(captured[0]
        .to_ascii_lowercase()
        .contains("authorization: bearer test-pat-token"));
    assert!(
        !captured[1].to_ascii_lowercase().contains("authorization:"),
        "codeload hop must not receive Authorization header"
    );

    let snapshot = snapshot_from_repository_archive(&downloaded).expect("decode snapshot");
    assert!(snapshot.files.contains_key("skills/demo/SKILL.md"));
}

#[tokio::test]
async fn stalled_direct_archive_stream_maps_to_archive_timeout() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("addr");
    let (release_tx, release_rx) = mpsc::channel::<()>();

    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let _ = read_request_head(&mut stream);
        let _ = stream.write_all(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\nhello\r\n",
        );
        let _ = stream.flush();
        let _ = release_rx.recv_timeout(Duration::from_secs(2));
    });

    let client = build_github_archive_client(
        Duration::from_secs(2),
        Duration::from_millis(150),
        Duration::from_secs(5),
    )
    .expect("test archive client");

    let base_url = format!("http://{address}");
    let endpoints = direct_endpoint(base_url.clone());
    let error = download_repository_archive_with_test_endpoints(
        &client,
        &test_repo_ref(),
        None,
        ResourceBudget::default_skill(),
        &endpoints,
        &base_url,
    )
    .await
    .expect_err("stalled direct archive stream must time out");

    let _ = release_tx.send(());
    server.join().expect("server join");

    assert!(
        matches!(error, GithubImportError::ArchiveTimeout),
        "expected ArchiveTimeout, got: {error:?}"
    );
    assert_eq!(
        error.snapshot_diagnostic_category(),
        "github_import.archive_timeout"
    );
    assert!(error.is_snapshot_retryable());
    assert_eq!(
        error.ipc_error_code(),
        Some("github_import.transport_failed")
    );
}

#[tokio::test]
async fn stalled_codeload_archive_stream_maps_to_archive_timeout() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("addr");
    let (release_tx, release_rx) = mpsc::channel::<()>();

    let server = std::thread::spawn(move || {
        for request_index in 0..2 {
            let (mut stream, _) = listener.accept().expect("accept");
            let _ = read_request_head(&mut stream);
            if request_index == 0 {
                let location =
                    format!("http://{address}/openai/skills/legacy.tar.gz/refs/heads/main");
                let response = format!(
                    "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(response.as_bytes());
            } else {
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\nhello\r\n",
                );
                let _ = stream.flush();
                let _ = release_rx.recv_timeout(Duration::from_secs(2));
            }
        }
    });

    let client = build_github_archive_client(
        Duration::from_secs(2),
        Duration::from_millis(150),
        Duration::from_secs(5),
    )
    .expect("test archive client");

    let base_url = format!("http://{address}");
    let endpoints = direct_endpoint(base_url.clone());
    let error = download_repository_archive_with_test_endpoints(
        &client,
        &test_repo_ref(),
        Some("test-pat-token"),
        ResourceBudget::default_skill(),
        &endpoints,
        &base_url,
    )
    .await
    .expect_err("stalled codeload archive stream must time out");

    let _ = release_tx.send(());
    server.join().expect("server join");

    assert!(
        matches!(error, GithubImportError::ArchiveTimeout),
        "expected ArchiveTimeout, got: {error:?}"
    );
    assert_eq!(
        error.snapshot_diagnostic_category(),
        "github_import.archive_timeout"
    );
    assert!(error.is_snapshot_retryable());
    assert_eq!(
        error.ipc_error_code(),
        Some("github_import.transport_failed")
    );
}

#[tokio::test]
async fn abrupt_disconnect_mid_archive_body_maps_to_archive_response_body() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("addr");

    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let _ = read_request_head(&mut stream);
        let _ = stream.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Length: 512\r\nConnection: close\r\n\r\npartial-archive",
        );
        let _ = stream.flush();
        drop(stream);
    });

    let client = build_github_archive_client(
        Duration::from_secs(2),
        Duration::from_secs(2),
        Duration::from_secs(5),
    )
    .expect("test archive client");

    let base_url = format!("http://{address}");
    let endpoints = direct_endpoint(base_url.clone());
    let error = download_repository_archive_with_test_endpoints(
        &client,
        &test_repo_ref(),
        None,
        ResourceBudget::default_skill(),
        &endpoints,
        &base_url,
    )
    .await
    .expect_err("abrupt disconnect mid-body must fail");

    server.join().expect("server join");

    assert!(
        matches!(error, GithubImportError::ArchiveResponseBody),
        "expected ArchiveResponseBody, got: {error:?}"
    );
    assert_eq!(
        error.snapshot_diagnostic_category(),
        "github_import.archive_response_body"
    );
}

#[tokio::test]
async fn over_budget_chunked_archive_fails_with_budget_before_eof() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("addr");
    let (release_tx, release_rx) = mpsc::channel::<()>();

    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let _ = read_request_head(&mut stream);
        let _ = stream.write_all(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
        );
        let _ = stream.write_all(b"14\r\n01234567890123456789\r\n");
        let _ = stream.write_all(b"14\r\n01234567890123456789\r\n");
        let _ = stream.flush();
        let flushed_at = Instant::now();
        // Intentionally hold open without sending EOF chunk `0\r\n\r\n`.
        let released_by_client = release_rx.recv_timeout(Duration::from_secs(5)).is_ok();
        (flushed_at, released_by_client)
    });

    let client = build_github_archive_client(
        Duration::from_secs(2),
        Duration::from_secs(5),
        Duration::from_secs(10),
    )
    .expect("test archive client");

    let mut budget = ResourceBudget::default_skill();
    budget.archive_bytes = 32;

    let base_url = format!("http://{address}");
    let endpoints = direct_endpoint(base_url.clone());
    let error = download_repository_archive_with_test_endpoints(
        &client,
        &test_repo_ref(),
        None,
        budget,
        &endpoints,
        &base_url,
    )
    .await
    .expect_err("over-budget chunked stream must reject before EOF");
    let finished_at = Instant::now();

    let _ = release_tx.send(());
    let (flushed_at, released_by_client) = server.join().expect("server join");

    assert!(
        matches!(error, GithubImportError::Budget(_)),
        "expected Budget error, got: {error:?}"
    );
    assert_eq!(
        error.ipc_error_code(),
        Some("github_import.budget_exceeded")
    );
    assert!(
        released_by_client,
        "client should abort before server wait expires"
    );
    let abort_latency = finished_at.saturating_duration_since(flushed_at);
    assert!(
        abort_latency < Duration::from_secs(1),
        "over-budget stream should abort immediately before EOF/timeout, took {abort_latency:?}"
    );
}
