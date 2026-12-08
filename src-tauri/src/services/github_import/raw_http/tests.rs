use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration as StdDuration;

use super::*;

struct TestHttpServer {
    url: String,
    requests: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl TestHttpServer {
    fn spawn<F>(build_responses: F) -> Self
    where
        F: FnOnce(SocketAddr) -> Vec<Vec<u8>>,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local test listener");
        let address = listener.local_addr().expect("local listener address");
        listener
            .set_nonblocking(true)
            .expect("set nonblocking listener");
        let responses = build_responses(address);
        let requests = Arc::new(Mutex::new(Vec::new()));
        let captured_requests = Arc::clone(&requests);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);

        let handle = std::thread::spawn(move || {
            let mut index = 0;
            while index < responses.len() && !stop_flag.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(StdDuration::from_secs(2)));
                        let mut buffer = [0_u8; 4096];
                        let bytes_read = stream.read(&mut buffer).unwrap_or(0);
                        captured_requests
                            .lock()
                            .expect("capture lock")
                            .push(String::from_utf8_lossy(&buffer[..bytes_read]).to_string());
                        let _ = stream.write_all(&responses[index]);
                        index += 1;
                    }
                    Err(err) if err.kind() == ErrorKind::WouldBlock => {
                        std::thread::sleep(StdDuration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });

        Self {
            url: format!("http://{address}"),
            requests,
            stop,
            handle: Some(handle),
        }
    }

    fn url(&self) -> String {
        self.url.clone()
    }

    fn finish(mut self) -> Vec<String> {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            handle.join().expect("server thread finished");
        }
        self.requests.lock().expect("capture lock").clone()
    }
}

impl Drop for TestHttpServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn spawn_raw_http_sequence<F>(
    build_responses: F,
) -> (String, Arc<Mutex<Vec<String>>>, TestHttpServer)
where
    F: FnOnce(SocketAddr) -> Vec<Vec<u8>>,
{
    let server = TestHttpServer::spawn(build_responses);
    let url = server.url();
    let requests = Arc::clone(&server.requests);
    (url, requests, server)
}

fn http_response_with_headers(
    status: &str,
    extra_headers: &[(&str, &str)],
    body: &[u8],
) -> Vec<u8> {
    let headers_block = extra_headers
        .iter()
        .map(|(name, value)| format!("{name}: {value}\r\n"))
        .collect::<String>();
    let head = format!(
        "HTTP/1.1 {status}\r\n{headers_block}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let mut response = head.into_bytes();
    response.extend_from_slice(body);
    response
}

async fn send_single_response(response_bytes: Vec<u8>) -> reqwest::Response {
    let (base_url, _requests, server) = spawn_raw_http_sequence(move |_| vec![response_bytes]);
    let client = github_client().expect("github client");
    let response = client
        .get(format!("{base_url}/test"))
        .send()
        .await
        .expect("send request to local server");
    let _ = server.finish();
    response
}

#[tokio::test]
async fn non_rate_limited_403_with_ratelimit_resource_header_is_permission_denial() {
    let response = send_single_response(http_response_with_headers(
        "403 Forbidden",
        &[
            ("Content-Type", "application/json"),
            ("X-RateLimit-Resource", "core"),
            ("X-RateLimit-Remaining", "4999"),
        ],
        br#"{"message":"Resource not accessible by personal access token"}"#,
    ))
    .await;

    let denial = parse_github_denial_response(response, "contacting GitHub", true)
        .await
        .expect("403 must produce a denial");

    assert_eq!(
        denial.kind,
        GitHubAccessDenialKind::AuthenticationOrPermission
    );
    assert_eq!(denial.status, reqwest::StatusCode::FORBIDDEN);
    assert!(denial.used_auth);
    assert_eq!(
        denial.auth_denial_reason(),
        Some(GitHubAuthDenialReason::PermissionDenied)
    );
    assert!(denial.is_permission_denied());
    assert!(!denial.is_invalid_credentials());
    assert!(denial
        .to_string()
        .contains("A configured GitHub token was used"));
}

#[tokio::test]
async fn non_rate_limited_401_with_ratelimit_resource_header_is_auth_denial() {
    let response = send_single_response(http_response_with_headers(
        "401 Unauthorized",
        &[
            ("Content-Type", "application/json"),
            ("X-RateLimit-Resource", "core"),
            ("X-RateLimit-Remaining", "5000"),
        ],
        br#"{"message":"Bad credentials"}"#,
    ))
    .await;

    let denial = parse_github_denial_response(response, "contacting GitHub", true)
        .await
        .expect("401 must produce a denial");

    assert_eq!(
        denial.kind,
        GitHubAccessDenialKind::AuthenticationOrPermission
    );
    assert_eq!(denial.status, reqwest::StatusCode::UNAUTHORIZED);
    assert!(denial.used_auth);
    assert_eq!(
        denial.auth_denial_reason(),
        Some(GitHubAuthDenialReason::InvalidCredentials)
    );
    assert!(denial.is_invalid_credentials());
    assert!(!denial.is_permission_denied());
    let rendered = denial.to_string();
    assert!(rendered.contains("A configured GitHub token was used"));
    assert!(rendered.contains("invalid or expired"));
}

#[tokio::test]
async fn rate_limit_classification_triggers_on_429_remaining_zero_retry_after_and_messages() {
    let cases = [
        (
            "429 Too Many Requests",
            vec![("X-RateLimit-Remaining", "10")],
            br#"{"message":"slow down"}"#.as_slice(),
        ),
        (
            "403 Forbidden",
            vec![
                ("X-RateLimit-Remaining", "0"),
                ("X-RateLimit-Reset", "1786576453"),
            ],
            br#"{"message":"Forbidden"}"#.as_slice(),
        ),
        (
            "403 Forbidden",
            vec![("X-RateLimit-Remaining", "4500"), ("Retry-After", "60")],
            br#"{"message":"Please wait before retrying"}"#.as_slice(),
        ),
        (
            "403 Forbidden",
            vec![("X-RateLimit-Remaining", "4500")],
            br#"{"message":"You have exceeded a secondary rate limit"}"#.as_slice(),
        ),
        (
            "403 Forbidden",
            vec![("X-RateLimit-Remaining", "4500")],
            br#"{"message":"You have triggered an abuse detection mechanism"}"#.as_slice(),
        ),
    ];

    for (status, headers, body) in cases {
        let response =
            send_single_response(http_response_with_headers(status, &headers, body)).await;
        let denial = parse_github_denial_response(response, "contacting GitHub", false)
            .await
            .expect("rate limit case must produce a denial");
        assert!(
            matches!(denial.kind, GitHubAccessDenialKind::RateLimited { .. }),
            "expected RateLimited for status={status}, headers={headers:?}, got {:?}",
            denial.kind
        );
        assert_eq!(denial.auth_denial_reason(), None);
    }
}

fn leak_str(value: String) -> &'static str {
    Box::leak(value.into_boxed_str())
}

fn build_test_endpoints(
    direct_url: String,
    mirrors: Vec<(&'static str, String)>,
) -> Vec<GitHubMirrorEndpoint> {
    let direct = leak_str(direct_url);
    let mut endpoints = vec![GitHubMirrorEndpoint {
        label: "github",
        api_base: direct,
        raw_base: direct,
    }];
    for (label, url) in mirrors {
        let leaked = leak_str(url);
        endpoints.push(GitHubMirrorEndpoint {
            label,
            api_base: leaked,
            raw_base: leaked,
        });
    }
    endpoints
}

fn has_bearer_header(request_text: &str, token: &str) -> bool {
    let lower = request_text.to_ascii_lowercase();
    lower.contains(&format!(
        "authorization: bearer {}",
        token.to_ascii_lowercase()
    ))
}

#[tokio::test]
async fn mirror_401_or_403_with_configured_token_tries_next_mirror_and_never_blames_token() {
    let (direct_url, direct_reqs, direct_srv) = spawn_raw_http_sequence(|_| {
        vec![http_response_with_headers(
            "503 Service Unavailable",
            &[],
            b"upstream down",
        )]
    });
    let (mirror1_url, mirror1_reqs, mirror1_srv) = spawn_raw_http_sequence(|_| {
        vec![http_response_with_headers(
            "403 Forbidden",
            &[
                ("X-RateLimit-Resource", "core"),
                ("X-RateLimit-Remaining", "4999"),
            ],
            br#"{"message":"mirror blocked"}"#,
        )]
    });
    let (mirror2_url, mirror2_reqs, mirror2_srv) =
        spawn_raw_http_sequence(|_| vec![http_response_with_headers("200 OK", &[], b"mirror-ok")]);

    let endpoints = build_test_endpoints(
        direct_url,
        vec![("mirror-one", mirror1_url), ("mirror-two", mirror2_url)],
    );
    let client = github_client().expect("client");

    let response = send_github_request_with_test_endpoints(
        &client,
        GitHubFetchSurface::Api,
        &endpoints,
        |ep| github_endpoint_url(ep, GitHubFetchSurface::Api, "/repos/o/r"),
        "request failed",
        Some("test-pat-value"),
    )
    .await
    .expect("mirror-two should succeed after mirror-one 403");
    assert_eq!(response.status(), reqwest::StatusCode::OK);

    let direct_captured = direct_srv.finish();
    let mirror1_captured = mirror1_srv.finish();
    let mirror2_captured = mirror2_srv.finish();
    let _ = (direct_reqs, mirror1_reqs, mirror2_reqs);
    assert!(has_bearer_header(&direct_captured[0], "test-pat-value"));
    assert!(!has_bearer_header(&mirror1_captured[0], "test-pat-value"));
    assert!(!has_bearer_header(&mirror2_captured[0], "test-pat-value"));
}

#[tokio::test]
async fn all_mirrors_returning_401_or_403_never_returns_configured_token_access_denied() {
    let (direct_url, _direct_reqs, direct_srv) = spawn_raw_http_sequence(|_| {
        vec![http_response_with_headers(
            "503 Service Unavailable",
            &[],
            b"down",
        )]
    });
    let (mirror1_url, _m1_reqs, m1_srv) = spawn_raw_http_sequence(|_| {
        vec![http_response_with_headers(
            "401 Unauthorized",
            &[],
            br#"{"message":"Bad credentials"}"#,
        )]
    });
    let (mirror2_url, _m2_reqs, m2_srv) = spawn_raw_http_sequence(|_| {
        vec![http_response_with_headers(
            "403 Forbidden",
            &[],
            br#"{"message":"Forbidden"}"#,
        )]
    });

    let endpoints = build_test_endpoints(
        direct_url,
        vec![("mirror-one", mirror1_url), ("mirror-two", mirror2_url)],
    );
    let client = github_client().expect("client");

    let error = send_github_request_with_test_endpoints(
        &client,
        GitHubFetchSurface::Api,
        &endpoints,
        |ep| github_endpoint_url(ep, GitHubFetchSurface::Api, "/repos/o/r"),
        "request failed",
        Some("test-pat-value"),
    )
    .await
    .expect_err("all endpoints failed");

    let _ = direct_srv.finish();
    let _ = m1_srv.finish();
    let _ = m2_srv.finish();

    assert!(
        !matches!(error, GithubImportError::ConfiguredTokenAccessDenied(_)),
        "mirror 401/403 must never be attributed as ConfiguredTokenAccessDenied: {error:?}"
    );
    assert!(
        matches!(error, GithubImportError::Http(_)),
        "expected transport/unreachable Http error, got {error:?}"
    );
}

#[tokio::test]
async fn mirror_401_or_403_does_not_overwrite_prior_direct_rate_limit_denial() {
    let (direct_url, _d_reqs, d_srv) = spawn_raw_http_sequence(|_| {
        vec![http_response_with_headers(
            "403 Forbidden",
            &[
                ("X-RateLimit-Remaining", "0"),
                ("X-RateLimit-Reset", "1786576453"),
            ],
            br#"{"message":"API rate limit exceeded"}"#,
        )]
    });
    let (mirror1_url, _m1_reqs, m1_srv) = spawn_raw_http_sequence(|_| {
        vec![http_response_with_headers(
            "403 Forbidden",
            &[],
            br#"{"message":"proxy forbidden"}"#,
        )]
    });
    let (mirror2_url, _m2_reqs, m2_srv) = spawn_raw_http_sequence(|_| {
        vec![http_response_with_headers(
            "401 Unauthorized",
            &[],
            br#"{"message":"proxy unauthorized"}"#,
        )]
    });

    let endpoints = build_test_endpoints(
        direct_url,
        vec![("mirror-one", mirror1_url), ("mirror-two", mirror2_url)],
    );
    let client = github_client().expect("client");

    let error = send_github_request_with_test_endpoints(
        &client,
        GitHubFetchSurface::Api,
        &endpoints,
        |ep| github_endpoint_url(ep, GitHubFetchSurface::Api, "/repos/o/r"),
        "request failed",
        None,
    )
    .await
    .expect_err("should fail with prior direct rate limit");

    let _ = d_srv.finish();
    let _ = m1_srv.finish();
    let _ = m2_srv.finish();

    assert!(
        matches!(error, GithubImportError::RateLimited(_)),
        "expected original direct RateLimited error, got {error:?}"
    );
}

#[tokio::test]
async fn mirror_401_or_429_does_not_overwrite_prior_direct_archive_error() {
    let (direct_url, _d_reqs, d_srv) = spawn_raw_http_sequence(|_| {
        vec![http_response_with_headers(
            "503 Service Unavailable",
            &[],
            b"direct down",
        )]
    });
    let (mirror1_url, _m1_reqs, m1_srv) = spawn_raw_http_sequence(|_| {
        vec![http_response_with_headers(
            "401 Unauthorized",
            &[],
            br#"{"message":"proxy auth"}"#,
        )]
    });
    let (mirror2_url, _m2_reqs, m2_srv) = spawn_raw_http_sequence(|_| {
        vec![http_response_with_headers(
            "429 Too Many Requests",
            &[("Retry-After", "60")],
            br#"{"message":"proxy throttled"}"#,
        )]
    });

    let endpoints = build_test_endpoints(
        direct_url,
        vec![("mirror-one", mirror1_url), ("mirror-two", mirror2_url)],
    );
    let client = github_client().expect("client");

    let error = send_github_archive_request_with_test_endpoints(
        &client,
        &endpoints,
        |ep| github_endpoint_url(ep, GitHubFetchSurface::Api, "/repos/o/r/tarball/main"),
        "archive failed",
        Some("test-pat-value"),
    )
    .await
    .err()
    .expect("should preserve direct archive error");

    let _ = d_srv.finish();
    let _ = m1_srv.finish();
    let _ = m2_srv.finish();

    assert!(
        matches!(error, GithubImportError::ArchiveStatusExhausted),
        "expected prior direct ArchiveStatusExhausted, got {error:?}"
    );
}

#[tokio::test]
async fn direct_authenticated_403_retries_once_anonymously_and_succeeds_for_public_repo() {
    let (direct_url, _d_reqs, d_srv) = spawn_raw_http_sequence(|_| {
        vec![
            http_response_with_headers(
                "403 Forbidden",
                &[
                    ("X-RateLimit-Resource", "core"),
                    ("X-RateLimit-Remaining", "4999"),
                ],
                br#"{"message":"Resource not accessible by personal access token"}"#,
            ),
            http_response_with_headers("200 OK", &[], b"public-repo-ok"),
        ]
    });
    let (mirror_url, _m_reqs, m_srv) = spawn_raw_http_sequence(|_| {
        vec![http_response_with_headers("200 OK", &[], b"should-not-hit")]
    });

    let endpoints = build_test_endpoints(direct_url, vec![("mirror-one", mirror_url)]);
    let client = github_client().expect("client");

    let response = send_github_request_with_test_endpoints(
        &client,
        GitHubFetchSurface::Api,
        &endpoints,
        |ep| github_endpoint_url(ep, GitHubFetchSurface::Api, "/repos/o/r"),
        "request failed",
        Some("scoped-pat"),
    )
    .await
    .expect("anonymous direct retry should succeed on public repo");
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let body = response.text().await.expect("body text");
    assert_eq!(body, "public-repo-ok");

    let direct_captured = d_srv.finish();
    let mirror_captured = m_srv.finish();
    assert_eq!(
        direct_captured.len(),
        2,
        "expected 1 authed + 1 anon request"
    );
    assert!(has_bearer_header(&direct_captured[0], "scoped-pat"));
    assert!(!has_bearer_header(&direct_captured[1], "scoped-pat"));
    assert!(mirror_captured.is_empty(), "mirror must not be contacted");
}

#[tokio::test]
async fn direct_authenticated_403_archive_fallback_accepts_302_redirect() {
    let (direct_url, _d_reqs, d_srv) = spawn_raw_http_sequence(|addr| {
        vec![
            http_response_with_headers(
                "403 Forbidden",
                &[
                    ("X-RateLimit-Resource", "core"),
                    ("X-RateLimit-Remaining", "4999"),
                ],
                br#"{"message":"Resource not accessible by personal access token"}"#,
            ),
            http_response_with_headers(
                "302 Found",
                &[(
                    "Location",
                    &format!("http://{addr}/codeload/archive.tar.gz"),
                )],
                b"",
            ),
        ]
    });

    let endpoints = build_test_endpoints(direct_url, vec![]);
    let client = github_client().expect("client");

    let initial = send_github_archive_request_with_test_endpoints(
        &client,
        &endpoints,
        |ep| github_endpoint_url(ep, GitHubFetchSurface::Api, "/repos/o/r/tarball/main"),
        "archive failed",
        Some("scoped-pat"),
    )
    .await
    .expect("archive 302 after anonymous fallback should succeed");
    assert_eq!(initial.response.status(), reqwest::StatusCode::FOUND);
    assert_eq!(initial.provenance, GitHubEndpointProvenance::TrustedDirect);
    assert!(initial.used_anonymous_fallback);

    let direct_captured = d_srv.finish();
    assert_eq!(direct_captured.len(), 2);
    assert!(has_bearer_header(&direct_captured[0], "scoped-pat"));
    assert!(!has_bearer_header(&direct_captured[1], "scoped-pat"));

    // Verify normal direct archive response keeps used_anonymous_fallback == false.
    let (normal_url, _n_reqs, n_srv) = spawn_raw_http_sequence(|addr| {
        vec![http_response_with_headers(
            "302 Found",
            &[(
                "Location",
                &format!("http://{addr}/codeload/archive.tar.gz"),
            )],
            b"",
        )]
    });
    let normal_endpoints = build_test_endpoints(normal_url, vec![]);
    let normal_initial = send_github_archive_request_with_test_endpoints(
        &client,
        &normal_endpoints,
        |ep| github_endpoint_url(ep, GitHubFetchSurface::Api, "/repos/o/r/tarball/main"),
        "archive failed",
        Some("scoped-pat"),
    )
    .await
    .expect("normal archive 302 should succeed");
    assert!(!normal_initial.used_anonymous_fallback);
    let _ = n_srv.finish();
}

#[tokio::test]
async fn direct_authenticated_403_anonymous_retry_failure_returns_original_configured_token_denial()
{
    for retry_status in ["404 Not Found", "403 Forbidden", "401 Unauthorized"] {
        let (direct_url, _d_reqs, d_srv) = spawn_raw_http_sequence(move |_| {
            vec![
                http_response_with_headers(
                    "403 Forbidden",
                    &[
                        ("X-RateLimit-Resource", "core"),
                        ("X-RateLimit-Remaining", "4999"),
                    ],
                    br#"{"message":"Resource not accessible by personal access token"}"#,
                ),
                http_response_with_headers(retry_status, &[], br#"{"message":"Not Found"}"#),
            ]
        });
        let (mirror_url, _m_reqs, m_srv) = spawn_raw_http_sequence(|_| {
            vec![http_response_with_headers("200 OK", &[], b"should-not-hit")]
        });

        let endpoints = build_test_endpoints(direct_url, vec![("mirror-one", mirror_url)]);
        let client = github_client().expect("client");

        let error = send_github_request_with_test_endpoints(
            &client,
            GitHubFetchSurface::Api,
            &endpoints,
            |ep| github_endpoint_url(ep, GitHubFetchSurface::Api, "/repos/o/private"),
            "request failed",
            Some("scoped-pat"),
        )
        .await
        .expect_err("failed anonymous retry must fail closed");

        let direct_captured = d_srv.finish();
        let mirror_captured = m_srv.finish();

        assert!(
            matches!(error, GithubImportError::ConfiguredTokenAccessDenied(_)),
            "retry_status={retry_status} should return original ConfiguredTokenAccessDenied, got {error:?}"
        );
        assert!(
            error.to_string().contains("HTTP 403"),
            "should preserve original 403 denial text: {error}"
        );
        assert_eq!(
            direct_captured.len(),
            2,
            "must try anonymous retry exactly once"
        );
        assert!(has_bearer_header(&direct_captured[0], "scoped-pat"));
        assert!(!has_bearer_header(&direct_captured[1], "scoped-pat"));
        assert!(
            mirror_captured.is_empty(),
            "must not fall through to mirrors"
        );
    }
}

#[tokio::test]
async fn direct_authenticated_401_never_retries_anonymously() {
    let (direct_url, _d_reqs, d_srv) = spawn_raw_http_sequence(|_| {
        vec![
            http_response_with_headers(
                "401 Unauthorized",
                &[
                    ("X-RateLimit-Resource", "core"),
                    ("X-RateLimit-Remaining", "5000"),
                ],
                br#"{"message":"Bad credentials"}"#,
            ),
            http_response_with_headers("200 OK", &[], b"should-never-be-called"),
        ]
    });
    let (mirror_url, _m_reqs, m_srv) = spawn_raw_http_sequence(|_| {
        vec![http_response_with_headers("200 OK", &[], b"should-not-hit")]
    });

    let endpoints = build_test_endpoints(direct_url, vec![("mirror-one", mirror_url)]);
    let client = github_client().expect("client");

    let error = send_github_request_with_test_endpoints(
        &client,
        GitHubFetchSurface::Api,
        &endpoints,
        |ep| github_endpoint_url(ep, GitHubFetchSurface::Api, "/repos/o/r"),
        "request failed",
        Some("bad-pat"),
    )
    .await
    .expect_err("401 must fail closed immediately");

    let direct_captured = d_srv.finish();
    let mirror_captured = m_srv.finish();

    assert!(matches!(
        error,
        GithubImportError::ConfiguredTokenAccessDenied(_)
    ));
    assert_eq!(
        direct_captured.len(),
        1,
        "401 must never issue an anonymous retry"
    );
    assert!(mirror_captured.is_empty());
}

#[tokio::test]
async fn direct_authenticated_403_rate_limited_never_retries_anonymously() {
    let (direct_url, _d_reqs, d_srv) = spawn_raw_http_sequence(|_| {
        vec![
            http_response_with_headers(
                "403 Forbidden",
                &[
                    ("X-RateLimit-Remaining", "0"),
                    ("X-RateLimit-Reset", "1786576453"),
                ],
                br#"{"message":"API rate limit exceeded"}"#,
            ),
            http_response_with_headers("200 OK", &[], b"should-never-be-called"),
        ]
    });

    let endpoints = build_test_endpoints(direct_url, vec![]);
    let client = github_client().expect("client");

    let error = send_github_request_with_test_endpoints(
        &client,
        GitHubFetchSurface::Api,
        &endpoints,
        |ep| github_endpoint_url(ep, GitHubFetchSurface::Api, "/repos/o/r"),
        "request failed",
        Some("rate-limited-pat"),
    )
    .await
    .expect_err("rate-limited 403 must fail as RateLimited");

    let direct_captured = d_srv.finish();
    assert!(matches!(error, GithubImportError::RateLimited(_)));
    assert_eq!(
        direct_captured.len(),
        1,
        "rate-limited 403 must not issue an anonymous retry"
    );
}

static COOLDOWN_TEST_GUARD: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

async fn lock_cooldown_tests() -> tokio::sync::MutexGuard<'static, ()> {
    COOLDOWN_TEST_GUARD
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await
}

#[tokio::test]
async fn mirror_cooldown_skips_failed_mirror_on_subsequent_request() {
    let _guard = lock_cooldown_tests().await;
    let (direct_url, _d_reqs, d_srv) = spawn_raw_http_sequence(|_| {
        vec![
            http_response_with_headers("503 Service Unavailable", &[], b"down-1"),
            http_response_with_headers("503 Service Unavailable", &[], b"down-2"),
        ]
    });
    let (mirror1_url, _m1_reqs, m1_srv) = spawn_raw_http_sequence(|_| {
        vec![
            http_response_with_headers("502 Bad Gateway", &[], b"mirror1-fail"),
            http_response_with_headers("200 OK", &[], b"mirror1-should-be-skipped"),
        ]
    });
    let (mirror2_url, _m2_reqs, m2_srv) = spawn_raw_http_sequence(|_| {
        vec![
            http_response_with_headers("200 OK", &[], b"m2-first"),
            http_response_with_headers("200 OK", &[], b"m2-second"),
        ]
    });

    let endpoints = build_test_endpoints(
        direct_url,
        vec![("mirror-one", mirror1_url), ("mirror-two", mirror2_url)],
    );
    let client = github_client().expect("client");
    let cooldown = TokioDuration::from_secs(60);

    let first = send_github_request_with_test_endpoints_and_cooldown(
        &client,
        GitHubFetchSurface::Api,
        &endpoints,
        |ep| github_endpoint_url(ep, GitHubFetchSurface::Api, "/repos/o/r"),
        "request failed",
        None,
        cooldown,
    )
    .await
    .expect("first request succeeds via mirror-two");
    assert_eq!(first.text().await.expect("body"), "m2-first");

    // Cooldown is active now and would expire after the cooldown window elapses.
    let now = Instant::now();
    assert!(is_mirror_in_cooldown(&endpoints[1], now));

    let second = send_github_request_with_test_endpoints_and_cooldown(
        &client,
        GitHubFetchSurface::Api,
        &endpoints,
        |ep| github_endpoint_url(ep, GitHubFetchSurface::Api, "/repos/o/r"),
        "request failed",
        None,
        cooldown,
    )
    .await
    .expect("second request succeeds via mirror-two while mirror-one cools down");
    assert_eq!(second.text().await.expect("body"), "m2-second");

    let d_captured = d_srv.finish();
    let m1_captured = m1_srv.finish();
    let m2_captured = m2_srv.finish();

    assert_eq!(
        d_captured.len(),
        2,
        "TrustedDirect must never enter cooldown"
    );
    assert_eq!(
        m1_captured.len(),
        1,
        "mirror-one must be skipped during active cooldown"
    );
    assert_eq!(m2_captured.len(), 2);
}

#[tokio::test]
async fn mirror_cooldown_resumes_after_window_expires() {
    let _guard = lock_cooldown_tests().await;
    let (direct_url, _d_reqs, d_srv) = spawn_raw_http_sequence(|_| {
        vec![
            http_response_with_headers("503 Service Unavailable", &[], b"down-1"),
            http_response_with_headers("503 Service Unavailable", &[], b"down-2"),
        ]
    });
    let (mirror1_url, _m1_reqs, m1_srv) = spawn_raw_http_sequence(|_| {
        vec![
            http_response_with_headers("502 Bad Gateway", &[], b"mirror1-fail"),
            http_response_with_headers("200 OK", &[], b"m1-recovered"),
        ]
    });
    let (mirror2_url, _m2_reqs, m2_srv) = spawn_raw_http_sequence(|_| {
        vec![
            http_response_with_headers("200 OK", &[], b"m2-first"),
            http_response_with_headers("200 OK", &[], b"m2-should-not-hit"),
        ]
    });

    let endpoints = build_test_endpoints(
        direct_url,
        vec![("mirror-one", mirror1_url), ("mirror-two", mirror2_url)],
    );
    let client = github_client().expect("client");
    let short_cooldown = TokioDuration::from_millis(50);

    let first = send_github_request_with_test_endpoints_and_cooldown(
        &client,
        GitHubFetchSurface::Api,
        &endpoints,
        |ep| github_endpoint_url(ep, GitHubFetchSurface::Api, "/repos/o/r"),
        "request failed",
        None,
        short_cooldown,
    )
    .await
    .expect("first request succeeds via mirror-two");
    assert_eq!(first.text().await.expect("body"), "m2-first");

    sleep(TokioDuration::from_millis(80)).await;
    assert!(
        !is_mirror_in_cooldown(&endpoints[1], Instant::now()),
        "expired mirror cooldown should clear cleanly"
    );

    let second = send_github_request_with_test_endpoints_and_cooldown(
        &client,
        GitHubFetchSurface::Api,
        &endpoints,
        |ep| github_endpoint_url(ep, GitHubFetchSurface::Api, "/repos/o/r"),
        "request failed",
        None,
        short_cooldown,
    )
    .await
    .expect("second request retries mirror-one after cooldown expiry");
    assert_eq!(second.text().await.expect("body"), "m1-recovered");

    let d_captured = d_srv.finish();
    let m1_captured = m1_srv.finish();
    let m2_captured = m2_srv.finish();

    assert_eq!(d_captured.len(), 2);
    assert_eq!(m1_captured.len(), 2);
    assert_eq!(m2_captured.len(), 1);
}

#[tokio::test]
async fn mirror_cooldown_triggers_on_403_429_and_transport_error_and_respects_reset() {
    let _guard = lock_cooldown_tests().await;

    // Bind and immediately drop a TCP listener to obtain a reliably unreachable local port.
    let closed_port_url = {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let addr = listener.local_addr().expect("ephemeral addr");
        drop(listener);
        format!("http://{addr}")
    };

    let (direct_url, _d_reqs, d_srv) = spawn_raw_http_sequence(|_| {
        vec![
            http_response_with_headers("503 Service Unavailable", &[], b"down-1"),
            http_response_with_headers("503 Service Unavailable", &[], b"down-2"),
            http_response_with_headers("503 Service Unavailable", &[], b"down-3"),
        ]
    });
    let (mirror_403_url, _m403_reqs, m403_srv) = spawn_raw_http_sequence(|_| {
        vec![
            http_response_with_headers("403 Forbidden", &[], br#"{"message":"blocked"}"#),
            http_response_with_headers("200 OK", &[], b"m403-after-reset"),
        ]
    });
    let (mirror_429_url, _m429_reqs, m429_srv) = spawn_raw_http_sequence(|_| {
        vec![http_response_with_headers(
            "429 Too Many Requests",
            &[("Retry-After", "60")],
            br#"{"message":"throttled"}"#,
        )]
    });

    let endpoints = build_test_endpoints(
        direct_url,
        vec![
            ("mirror-403", mirror_403_url),
            ("mirror-429", mirror_429_url),
            ("mirror-closed", closed_port_url),
        ],
    );
    let client = github_client().expect("client");
    let long_cooldown = TokioDuration::from_secs(60);

    // Call 1: direct 503, all three mirrors fail (403, 429, connect error) and enter cooldown.
    let err1 = send_github_request_with_test_endpoints_and_cooldown(
        &client,
        GitHubFetchSurface::Api,
        &endpoints,
        |ep| github_endpoint_url(ep, GitHubFetchSurface::Api, "/repos/o/r"),
        "request failed",
        Some("test-pat"),
        long_cooldown,
    )
    .await
    .expect_err("all endpoints failed on call 1");
    assert!(matches!(err1, GithubImportError::Http(_)));

    // Call 2: all three mirrors are skipped via active cooldown without making HTTP requests.
    let err2 = send_github_request_with_test_endpoints_and_cooldown(
        &client,
        GitHubFetchSurface::Api,
        &endpoints,
        |ep| github_endpoint_url(ep, GitHubFetchSurface::Api, "/repos/o/r"),
        "request failed",
        Some("test-pat"),
        long_cooldown,
    )
    .await
    .expect_err("all mirrors skipped on call 2");
    let err2_msg = err2.to_string();
    assert!(
        err2_msg.contains("mirror-403") && err2_msg.contains("cooldown"),
        "expected active cooldown note in error summary: {err2_msg}"
    );
    assert!(
        err2_msg.contains("mirror-429") && err2_msg.contains("mirror-closed"),
        "expected all cooled-down mirrors in error summary: {err2_msg}"
    );

    // Reset clears cooldown so mirror-403 is immediately tried on call 3.
    reset_mirror_cooldowns();
    let res3 = send_github_request_with_test_endpoints_and_cooldown(
        &client,
        GitHubFetchSurface::Api,
        &endpoints,
        |ep| github_endpoint_url(ep, GitHubFetchSurface::Api, "/repos/o/r"),
        "request failed",
        Some("test-pat"),
        long_cooldown,
    )
    .await
    .expect("mirror-403 should succeed immediately after reset_mirror_cooldowns");
    assert_eq!(res3.text().await.expect("body"), "m403-after-reset");

    let d_captured = d_srv.finish();
    let m403_captured = m403_srv.finish();
    let m429_captured = m429_srv.finish();

    assert_eq!(d_captured.len(), 3, "TrustedDirect must never cool down");
    assert_eq!(
        m403_captured.len(),
        2,
        "mirror-403 hit once before cooldown, skipped on call 2, hit again after reset"
    );
    assert_eq!(m429_captured.len(), 1, "mirror-429 skipped on call 2");
}

fn sample_commit_repo() -> GitHubRepoRef {
    GitHubRepoRef {
        owner: "owner".to_string(),
        repo: "repo".to_string(),
        branch: "main".to_string(),
        normalized_url: "https://github.com/owner/repo".to_string(),
    }
}

fn has_accept_header(request_text: &str, expected_value: &str) -> bool {
    request_text
        .to_ascii_lowercase()
        .contains(&format!("accept: {}", expected_value.to_ascii_lowercase()))
}

#[tokio::test]
async fn resolve_commit_sha_sends_sha_accept_header_and_parses_plain_text_sha() {
    let expected_sha = "0123456789abcdef0123456789abcdef01234567";
    let body = format!("{expected_sha}\n");
    let (direct_url, _d_reqs, d_srv) = spawn_raw_http_sequence(move |_| {
        vec![http_response_with_headers(
            "200 OK",
            &[("Content-Type", "application/vnd.github.sha; charset=utf-8")],
            body.as_bytes(),
        )]
    });

    let endpoints = build_test_endpoints(direct_url, vec![]);
    let client = github_client().expect("client");
    let sha =
        resolve_commit_sha_with_test_endpoints(&client, &sample_commit_repo(), &endpoints, None)
            .await
            .expect("plain-text SHA response should parse");
    assert_eq!(sha, expected_sha);

    let captured = d_srv.finish();
    assert_eq!(captured.len(), 1);
    assert!(
        has_accept_header(&captured[0], "application/vnd.github.sha"),
        "commit SHA lookup must send Accept: application/vnd.github.sha, got: {}",
        captured[0]
    );
}

#[tokio::test]
async fn resolve_commit_sha_falls_back_to_json_payload_when_server_ignores_accept_header() {
    let expected_sha = "abcdef0123456789abcdef0123456789abcdef01";
    let body = format!(r#"{{"sha":"{expected_sha}","commit":{{"message":"init"}}}}"#);
    let (direct_url, _d_reqs, d_srv) = spawn_raw_http_sequence(move |_| {
        vec![http_response_with_headers(
            "200 OK",
            &[("Content-Type", "application/json")],
            body.as_bytes(),
        )]
    });

    let endpoints = build_test_endpoints(direct_url, vec![]);
    let client = github_client().expect("client");
    let sha =
        resolve_commit_sha_with_test_endpoints(&client, &sample_commit_repo(), &endpoints, None)
            .await
            .expect("JSON fallback response should parse");
    assert_eq!(sha, expected_sha);

    let captured = d_srv.finish();
    assert_eq!(captured.len(), 1);
    assert!(has_accept_header(
        &captured[0],
        "application/vnd.github.sha"
    ));
}

#[tokio::test]
async fn resolve_commit_sha_preserves_accept_header_on_403_anonymous_fallback() {
    let expected_sha = "fedcba9876543210fedcba9876543210fedcba98";
    let (direct_url, _d_reqs, d_srv) = spawn_raw_http_sequence(move |_| {
        vec![
            http_response_with_headers(
                "403 Forbidden",
                &[
                    ("X-RateLimit-Resource", "core"),
                    ("X-RateLimit-Remaining", "4999"),
                ],
                br#"{"message":"Resource not accessible by personal access token"}"#,
            ),
            http_response_with_headers(
                "200 OK",
                &[("Content-Type", "application/vnd.github.sha")],
                expected_sha.as_bytes(),
            ),
        ]
    });

    let endpoints = build_test_endpoints(direct_url, vec![]);
    let client = github_client().expect("client");
    let sha = resolve_commit_sha_with_test_endpoints(
        &client,
        &sample_commit_repo(),
        &endpoints,
        Some("scoped-pat"),
    )
    .await
    .expect("anonymous 403 fallback should resolve plain-text SHA");
    assert_eq!(sha, expected_sha);

    let captured = d_srv.finish();
    assert_eq!(captured.len(), 2);
    assert!(has_bearer_header(&captured[0], "scoped-pat"));
    assert!(has_accept_header(
        &captured[0],
        "application/vnd.github.sha"
    ));
    assert!(!has_bearer_header(&captured[1], "scoped-pat"));
    assert!(has_accept_header(
        &captured[1],
        "application/vnd.github.sha"
    ));
}

#[tokio::test]
async fn resolve_commit_sha_maps_422_404_and_invalid_bodies() {
    let client = github_client().expect("client");
    let repo = sample_commit_repo();

    // 422 -> BranchNotFound
    let (url_422, _, srv_422) = spawn_raw_http_sequence(|_| {
        vec![http_response_with_headers(
            "422 Unprocessable Entity",
            &[],
            br#"{"message":"No commit found for SHA"}"#,
        )]
    });
    let ep_422 = build_test_endpoints(url_422, vec![]);
    let err_422 = resolve_commit_sha_with_test_endpoints(&client, &repo, &ep_422, None)
        .await
        .expect_err("422 must fail");
    let _ = srv_422.finish();
    assert!(matches!(err_422, GithubImportError::BranchNotFound));

    // 404 -> RepoNotFound
    let (url_404, _, srv_404) = spawn_raw_http_sequence(|_| {
        vec![http_response_with_headers(
            "404 Not Found",
            &[],
            br#"{"message":"Not Found"}"#,
        )]
    });
    let ep_404 = build_test_endpoints(url_404, vec![]);
    let err_404 = resolve_commit_sha_with_test_endpoints(&client, &repo, &ep_404, None)
        .await
        .expect_err("404 must fail");
    let _ = srv_404.finish();
    assert!(matches!(err_404, GithubImportError::RepoNotFound));

    // Malformed non-SHA non-JSON body -> Parse
    let (url_bad, _, srv_bad) =
        spawn_raw_http_sequence(|_| vec![http_response_with_headers("200 OK", &[], b"not-a-sha")]);
    let ep_bad = build_test_endpoints(url_bad, vec![]);
    let err_bad = resolve_commit_sha_with_test_endpoints(&client, &repo, &ep_bad, None)
        .await
        .expect_err("invalid body must fail");
    let _ = srv_bad.finish();
    assert!(matches!(err_bad, GithubImportError::Parse(_)));

    // JSON with invalid SHA -> PreviewCommitUnresolved
    let (url_short, _, srv_short) = spawn_raw_http_sequence(|_| {
        vec![http_response_with_headers(
            "200 OK",
            &[],
            br#"{"sha":"too-short"}"#,
        )]
    });
    let ep_short = build_test_endpoints(url_short, vec![]);
    let err_short = resolve_commit_sha_with_test_endpoints(&client, &repo, &ep_short, None)
        .await
        .expect_err("short SHA must fail");
    let _ = srv_short.finish();
    assert!(matches!(
        err_short,
        GithubImportError::PreviewCommitUnresolved
    ));
}

#[tokio::test]
async fn resolve_commit_sha_maps_body_read_timeout_to_retryable_http_error() {
    use std::sync::mpsc;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("addr");
    let (release_tx, release_rx) = mpsc::channel::<()>();

    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut request_buf = [0_u8; 2048];
        let _ = stream.read(&mut request_buf);
        let _ = stream.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: application/vnd.github.sha\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n4\r\n0123\r\n",
        );
        let _ = stream.flush();
        let _ = release_rx.recv_timeout(StdDuration::from_secs(2));
    });

    let client = reqwest::Client::builder()
        .no_proxy()
        .read_timeout(StdDuration::from_millis(150))
        .timeout(StdDuration::from_secs(5))
        .build()
        .expect("client");
    let endpoints = build_test_endpoints(format!("http://{address}"), vec![]);

    let error =
        resolve_commit_sha_with_test_endpoints(&client, &sample_commit_repo(), &endpoints, None)
            .await
            .expect_err("stalled commit SHA body must time out");

    let _ = release_tx.send(());
    server.join().expect("server join");

    assert!(
        matches!(error, GithubImportError::Http(ref msg) if msg.contains("Timed out reading")),
        "commit SHA body timeout must map to GithubImportError::Http, got: {error:?}"
    );
    assert_eq!(
        error.ipc_error_code(),
        Some("github_import.transport_failed"),
        "commit SHA body timeout must classify as transport_failed, not response_invalid"
    );
    assert_eq!(
        error.snapshot_diagnostic_category(),
        "github_import.transport_unknown",
        "commit SHA body timeout must not classify as archive_integrity"
    );
}
