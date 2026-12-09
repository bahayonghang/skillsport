use crate::services::bounded_ingestion::{
    read_response_bytes_bounded, BoundedReadError, ReadLimit,
};
use crate::services::resource_budget::ResourceBudget;

use super::*;

mod denial;
mod validation;

pub(super) use denial::*;
pub(super) use validation::{
    github_endpoint_url, raw_file_url, validate_repo_branch, validate_repo_name,
    validate_repo_owner, validate_repo_ref,
};
use validation::{is_mirror_in_cooldown, record_mirror_cooldown, validate_endpoint_request};
#[cfg(test)]
pub(super) use validation::{reset_mirror_cooldowns, validate_github_endpoint_request};

pub(crate) async fn fetch_raw_text(
    client: &reqwest::Client,
    repo: &GitHubRepoRef,
    file_path: &str,
    auth_token: Option<&str>,
) -> Result<String, GithubImportError> {
    let bytes = fetch_raw_bytes(client, repo, file_path, auth_token).await?;
    String::from_utf8(bytes)
        .map_err(|e| GithubImportError::Parse(format!("Skill metadata is not valid UTF-8: {}", e)))
}

/// Download a single raw blob through the fixed GitHub/mirror endpoint set.
/// The renderer and callers provide repository identity plus a repository-
/// relative path; they never provide the request authority.
pub(super) async fn fetch_raw_bytes(
    client: &reqwest::Client,
    repo: &GitHubRepoRef,
    file_path: &str,
    auth_token: Option<&str>,
) -> Result<Vec<u8>, GithubImportError> {
    fetch_raw_bytes_with_budget(
        client,
        repo,
        file_path,
        auth_token,
        RawBytesBudget::Metadata,
    )
    .await
}

pub(super) async fn fetch_raw_repo_file(
    client: &reqwest::Client,
    repo: &GitHubRepoRef,
    file_path: &str,
    auth_token: Option<&str>,
) -> Result<Vec<u8>, GithubImportError> {
    fetch_raw_bytes_with_budget(
        client,
        repo,
        file_path,
        auth_token,
        RawBytesBudget::RepositoryFile,
    )
    .await
}

#[derive(Debug, Clone, Copy)]
pub(super) enum RawBytesBudget {
    Metadata,
    RepositoryFile,
}

async fn fetch_raw_bytes_with_budget(
    client: &reqwest::Client,
    repo: &GitHubRepoRef,
    file_path: &str,
    auth_token: Option<&str>,
    budget_kind: RawBytesBudget,
) -> Result<Vec<u8>, GithubImportError> {
    validate_repo_ref(repo)?;
    let file_path = normalize_repo_path(file_path)?;
    if file_path.is_empty() {
        return Err(GithubImportError::UnsupportedRepoPath(
            file_path.to_string(),
        ));
    }

    let (failure_prefix, operation) = match budget_kind {
        RawBytesBudget::Metadata => (
            "Failed to download skill metadata",
            "downloading skill metadata",
        ),
        RawBytesBudget::RepositoryFile => (
            "Failed to download repository file",
            "downloading repository file",
        ),
    };
    let response = send_github_request_with_fallback(
        client,
        GitHubFetchSurface::Raw,
        |endpoint| raw_file_url(endpoint, repo, &file_path),
        failure_prefix,
        auth_token,
    )
    .await?;

    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(GithubImportError::RepoFileGone(file_path));
    }
    if !response.status().is_success() {
        let status = response.status();
        return Err(classify_github_denial_response(response, operation)
            .await
            .unwrap_or_else(|| GithubImportError::HttpStatus {
                message: format!("{}.", failure_prefix),
                status: status.as_u16(),
            }));
    }

    read_raw_response_with_budget(
        response,
        ResourceBudget::default_skill(),
        budget_kind,
        &file_path,
    )
    .await
}

pub(super) async fn read_raw_response_with_budget(
    response: reqwest::Response,
    budget: ResourceBudget,
    budget_kind: RawBytesBudget,
    path: &str,
) -> Result<Vec<u8>, GithubImportError> {
    let limit = match budget_kind {
        RawBytesBudget::Metadata => ReadLimit::new("GitHub skill metadata", budget.file_bytes),
        RawBytesBudget::RepositoryFile => {
            ReadLimit::new("GitHub repository file", budget.archive_entry_bytes)
        }
    };
    read_response_bytes_bounded(response, limit)
        .await
        .map_err(|error| map_raw_read_error(error, budget, budget_kind, path))
}

fn map_raw_read_error(
    error: BoundedReadError,
    budget: ResourceBudget,
    budget_kind: RawBytesBudget,
    path: &str,
) -> GithubImportError {
    if let Some((actual, _)) = error.actual_and_limit() {
        let budget_error = match budget_kind {
            RawBytesBudget::Metadata => budget.reject_file_read_size(path, actual),
            RawBytesBudget::RepositoryFile => budget.reject_archive_entry_size(path, actual),
        }
        .expect_err("bounded reader reported an over-limit size");
        return GithubImportError::Budget(budget_error);
    }
    GithubImportError::Http("Failed to read skill metadata.".to_string())
}

pub(super) async fn send_github_request_with_fallback<F>(
    client: &reqwest::Client,
    surface: GitHubFetchSurface,
    build_url: F,
    failure_prefix: &str,
    auth_token: Option<&str>,
) -> Result<reqwest::Response, GithubImportError>
where
    F: Fn(&GitHubMirrorEndpoint) -> String,
{
    send_github_request_with_endpoints(
        client,
        RequestPolicy::standard(surface),
        GITHUB_MIRROR_ENDPOINTS,
        true,
        build_url,
        failure_prefix,
        auth_token,
    )
    .await
    .map(|response| response.response)
}

pub(super) async fn send_github_request_with_accept_and_fallback<F>(
    client: &reqwest::Client,
    surface: GitHubFetchSurface,
    accept_header: &'static str,
    build_url: F,
    failure_prefix: &str,
    auth_token: Option<&str>,
) -> Result<reqwest::Response, GithubImportError>
where
    F: Fn(&GitHubMirrorEndpoint) -> String,
{
    send_github_request_with_endpoints(
        client,
        RequestPolicy::standard_with_accept(surface, accept_header),
        GITHUB_MIRROR_ENDPOINTS,
        true,
        build_url,
        failure_prefix,
        auth_token,
    )
    .await
    .map(|response| response.response)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GitHubEndpointProvenance {
    TrustedDirect,
    Mirror,
}

pub(super) struct GitHubArchiveInitialResponse {
    pub(super) response: reqwest::Response,
    pub(super) provenance: GitHubEndpointProvenance,
    pub(super) used_anonymous_fallback: bool,
}

pub(super) async fn send_github_archive_request_with_fallback<F>(
    client: &reqwest::Client,
    build_url: F,
    failure_prefix: &str,
    auth_token: Option<&str>,
) -> Result<GitHubArchiveInitialResponse, GithubImportError>
where
    F: Fn(&GitHubMirrorEndpoint) -> String,
{
    send_github_request_with_endpoints(
        client,
        RequestPolicy::archive(),
        GITHUB_MIRROR_ENDPOINTS,
        true,
        build_url,
        failure_prefix,
        auth_token,
    )
    .await
}

#[cfg(test)]
pub(super) async fn send_github_request_with_test_endpoints<F>(
    client: &reqwest::Client,
    surface: GitHubFetchSurface,
    endpoints: &[GitHubMirrorEndpoint],
    build_url: F,
    failure_prefix: &str,
    auth_token: Option<&str>,
) -> Result<reqwest::Response, GithubImportError>
where
    F: Fn(&GitHubMirrorEndpoint) -> String,
{
    send_github_request_with_test_endpoints_and_cooldown(
        client,
        surface,
        endpoints,
        build_url,
        failure_prefix,
        auth_token,
        DEFAULT_GITHUB_MIRROR_COOLDOWN,
    )
    .await
}

#[cfg(test)]
pub(super) async fn send_github_request_with_test_endpoints_and_cooldown<F>(
    client: &reqwest::Client,
    surface: GitHubFetchSurface,
    endpoints: &[GitHubMirrorEndpoint],
    build_url: F,
    failure_prefix: &str,
    auth_token: Option<&str>,
    cooldown_duration: TokioDuration,
) -> Result<reqwest::Response, GithubImportError>
where
    F: Fn(&GitHubMirrorEndpoint) -> String,
{
    send_github_request_with_endpoints(
        client,
        RequestPolicy::standard(surface).with_mirror_cooldown(cooldown_duration),
        endpoints,
        false,
        build_url,
        failure_prefix,
        auth_token,
    )
    .await
    .map(|response| response.response)
}

#[cfg(test)]
pub(super) async fn send_github_request_with_accept_and_test_endpoints<F>(
    client: &reqwest::Client,
    surface: GitHubFetchSurface,
    accept_header: &'static str,
    endpoints: &[GitHubMirrorEndpoint],
    build_url: F,
    failure_prefix: &str,
    auth_token: Option<&str>,
) -> Result<reqwest::Response, GithubImportError>
where
    F: Fn(&GitHubMirrorEndpoint) -> String,
{
    send_github_request_with_endpoints(
        client,
        RequestPolicy::standard_with_accept(surface, accept_header),
        endpoints,
        false,
        build_url,
        failure_prefix,
        auth_token,
    )
    .await
    .map(|response| response.response)
}

#[cfg(test)]
pub(super) async fn send_github_archive_request_with_test_endpoints<F>(
    client: &reqwest::Client,
    endpoints: &[GitHubMirrorEndpoint],
    build_url: F,
    failure_prefix: &str,
    auth_token: Option<&str>,
) -> Result<GitHubArchiveInitialResponse, GithubImportError>
where
    F: Fn(&GitHubMirrorEndpoint) -> String,
{
    send_github_request_with_endpoints(
        client,
        RequestPolicy::archive(),
        endpoints,
        false,
        build_url,
        failure_prefix,
        auth_token,
    )
    .await
}

#[derive(Clone, Copy)]
enum ResponseAcceptance {
    SuccessOnly,
    ArchiveInitialRedirect,
}

impl ResponseAcceptance {
    fn accepts(self, status: reqwest::StatusCode) -> bool {
        status.is_success()
            || matches!(self, Self::ArchiveInitialRedirect)
                && matches!(
                    status,
                    reqwest::StatusCode::MOVED_PERMANENTLY | reqwest::StatusCode::FOUND
                )
    }
}

#[derive(Clone, Copy)]
struct RequestPolicy {
    surface: GitHubFetchSurface,
    acceptance: ResponseAcceptance,
    accept_header: Option<&'static str>,
    mirror_cooldown: TokioDuration,
}

impl RequestPolicy {
    fn standard(surface: GitHubFetchSurface) -> Self {
        Self {
            surface,
            acceptance: ResponseAcceptance::SuccessOnly,
            accept_header: None,
            mirror_cooldown: DEFAULT_GITHUB_MIRROR_COOLDOWN,
        }
    }

    fn standard_with_accept(surface: GitHubFetchSurface, accept_header: &'static str) -> Self {
        Self {
            surface,
            acceptance: ResponseAcceptance::SuccessOnly,
            accept_header: Some(accept_header),
            mirror_cooldown: DEFAULT_GITHUB_MIRROR_COOLDOWN,
        }
    }

    fn archive() -> Self {
        Self {
            surface: GitHubFetchSurface::Api,
            acceptance: ResponseAcceptance::ArchiveInitialRedirect,
            accept_header: None,
            mirror_cooldown: DEFAULT_GITHUB_MIRROR_COOLDOWN,
        }
    }

    #[cfg(test)]
    fn with_mirror_cooldown(mut self, mirror_cooldown: TokioDuration) -> Self {
        self.mirror_cooldown = mirror_cooldown;
        self
    }
}

async fn send_github_request_with_endpoints<F>(
    client: &reqwest::Client,
    policy: RequestPolicy,
    endpoints: &[GitHubMirrorEndpoint],
    require_https: bool,
    build_url: F,
    failure_prefix: &str,
    auth_token: Option<&str>,
) -> Result<GitHubArchiveInitialResponse, GithubImportError>
where
    F: Fn(&GitHubMirrorEndpoint) -> String,
{
    let surface = policy.surface;
    let cooldown_duration = policy.mirror_cooldown;
    let mut attempts = Vec::new();
    let mut last_retryable_denial = None;
    let mut last_archive_error = None;

    let endpoint_urls = endpoints
        .iter()
        .map(|endpoint| {
            let url = build_url(endpoint);
            validate_endpoint_request(endpoint, surface, &url, require_https)?;
            Ok((*endpoint, url))
        })
        .collect::<Result<Vec<_>, GithubImportError>>()?;

    for (endpoint, url) in &endpoint_urls {
        let mirrors_share_same_url = endpoint_urls
            .iter()
            .filter(|(candidate, _)| candidate.label != "github")
            .any(|(_, candidate_url)| candidate_url == url);
        let provenance = if endpoint.label == "github" && !mirrors_share_same_url {
            GitHubEndpointProvenance::TrustedDirect
        } else {
            GitHubEndpointProvenance::Mirror
        };
        if provenance == GitHubEndpointProvenance::Mirror
            && is_mirror_in_cooldown(endpoint, Instant::now())
        {
            attempts.push(MirrorAttemptOutcome {
                status: None,
                error_message: format!(
                    "{} mirror '{}' skipped due to active cooldown",
                    surface_label(surface),
                    endpoint.label
                ),
            });
            continue;
        }
        let sent_auth =
            provenance == GitHubEndpointProvenance::TrustedDirect && auth_token.is_some();

        wait_for_github_host_slot(url).await?;
        let mut request = client.get(url);
        if let Some(accept) = policy.accept_header {
            request = request.header(reqwest::header::ACCEPT, accept);
        }
        if sent_auth {
            if let Some(token) = auth_token {
                request = request.bearer_auth(token);
            }
        }
        match request.send().await {
            Ok(response) => {
                let status = response.status();
                if matches!(
                    status,
                    reqwest::StatusCode::UNAUTHORIZED
                        | reqwest::StatusCode::FORBIDDEN
                        | reqwest::StatusCode::TOO_MANY_REQUESTS
                ) {
                    let denial =
                        parse_github_denial_response(response, "contacting GitHub", sent_auth)
                            .await;
                    if provenance == GitHubEndpointProvenance::Mirror {
                        record_mirror_cooldown(endpoint, cooldown_duration);
                        let rate_limited_suffix = if denial.as_ref().is_some_and(|denial| {
                            matches!(denial.kind, GitHubAccessDenialKind::RateLimited { .. })
                        }) {
                            " due to rate limiting"
                        } else {
                            ""
                        };
                        attempts.push(MirrorAttemptOutcome {
                            status: Some(status),
                            error_message: format!(
                                "{} mirror '{}' returned HTTP {}{}",
                                surface_label(surface),
                                endpoint.label,
                                status,
                                rate_limited_suffix
                            ),
                        });
                        continue;
                    }
                    let can_retry_public_mirror = !sent_auth
                        && denial.as_ref().is_some_and(|denial| {
                            matches!(denial.kind, GitHubAccessDenialKind::RateLimited { .. })
                        });
                    if can_retry_public_mirror {
                        last_retryable_denial = denial;
                        attempts.push(MirrorAttemptOutcome {
                            status: Some(status),
                            error_message: format!(
                                "{} mirror '{}' returned HTTP {} due to rate limiting",
                                surface_label(surface),
                                endpoint.label,
                                status
                            ),
                        });
                        continue;
                    }

                    if provenance == GitHubEndpointProvenance::TrustedDirect
                        && sent_auth
                        && status == reqwest::StatusCode::FORBIDDEN
                        && denial
                            .as_ref()
                            .is_some_and(GitHubAccessDenial::is_permission_denied)
                    {
                        wait_for_github_host_slot(url).await?;
                        let mut anon_request = client.get(url);
                        if let Some(accept) = policy.accept_header {
                            anon_request = anon_request.header(reqwest::header::ACCEPT, accept);
                        }
                        if let Ok(anon_response) = anon_request.send().await {
                            if policy.acceptance.accepts(anon_response.status()) {
                                tracing::warn!(
                                    target: "skillport::github_import",
                                    action = "github.anonymous_fallback",
                                    surface = surface_label(surface),
                                    status = 403_u16,
                                    "Configured GitHub token was denied (HTTP 403) on a public repository; anonymous direct fallback succeeded"
                                );
                                return Ok(GitHubArchiveInitialResponse {
                                    response: anon_response,
                                    provenance: GitHubEndpointProvenance::TrustedDirect,
                                    used_anonymous_fallback: true,
                                });
                            }
                        }
                    }

                    return Err(denial
                        .map(GithubImportError::from_denial)
                        .unwrap_or_else(|| GithubImportError::HttpStatus {
                            message: format!("{}: HTTP {}", failure_prefix, status),
                            status: status.as_u16(),
                        }));
                }

                if policy.acceptance.accepts(status) {
                    return Ok(GitHubArchiveInitialResponse {
                        response,
                        provenance,
                        used_anonymous_fallback: false,
                    });
                }

                if status == reqwest::StatusCode::NOT_FOUND {
                    if last_retryable_denial.is_some() && auth_token.is_none() {
                        attempts.push(MirrorAttemptOutcome {
                            status: Some(status),
                            error_message: format!(
                                "{} mirror '{}' returned HTTP 404 after a prior rate-limit denial",
                                surface_label(surface),
                                endpoint.label
                            ),
                        });
                        continue;
                    }
                    return Ok(GitHubArchiveInitialResponse {
                        response,
                        provenance,
                        used_anonymous_fallback: false,
                    });
                }

                if should_retry_via_mirror_status(surface, status) {
                    if provenance == GitHubEndpointProvenance::Mirror {
                        record_mirror_cooldown(endpoint, cooldown_duration);
                    }
                    if matches!(
                        policy.acceptance,
                        ResponseAcceptance::ArchiveInitialRedirect
                    ) {
                        last_archive_error = Some(GithubImportError::ArchiveStatusExhausted);
                    }
                    attempts.push(MirrorAttemptOutcome {
                        status: Some(status),
                        error_message: format!(
                            "{} mirror '{}' returned HTTP {}",
                            surface_label(surface),
                            endpoint.label,
                            status
                        ),
                    });
                    continue;
                }

                return Err(GithubImportError::HttpStatus {
                    message: format!("{}: HTTP {}", failure_prefix, status),
                    status: status.as_u16(),
                });
            }
            Err(error) => {
                if provenance == GitHubEndpointProvenance::Mirror {
                    record_mirror_cooldown(endpoint, cooldown_duration);
                }
                let archive_error = matches!(
                    policy.acceptance,
                    ResponseAcceptance::ArchiveInitialRedirect
                )
                .then(|| GithubImportError::from_archive_transport(&error));
                if is_retryable_github_transport_error(&error) {
                    if let Some(error) = archive_error {
                        last_archive_error = Some(error);
                    }
                    attempts.push(MirrorAttemptOutcome {
                        status: error.status(),
                        error_message: format!(
                            "{} mirror '{}' failed: {}",
                            surface_label(surface),
                            endpoint.label,
                            sanitized_github_transport_error(&error)
                        ),
                    });
                    continue;
                }

                if let Some(error) = archive_error {
                    return Err(error);
                }
                return Err(GithubImportError::Http(format!(
                    "{}: {}",
                    failure_prefix,
                    sanitized_github_transport_error(&error)
                )));
            }
        }
    }

    if let Some(denial) = last_retryable_denial {
        return Err(GithubImportError::from_denial(denial));
    }

    if let Some(error) = last_archive_error {
        return Err(error);
    }

    Err(GithubImportError::Http(format!(
        "{}. Direct GitHub access and built-in mirrors were unreachable. Retry later or try a different network path. Last errors: {}",
        failure_prefix,
        summarize_mirror_attempts(&attempts)
    )))
}

#[cfg(test)]
mod tests;
