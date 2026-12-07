use super::super::*;

pub(crate) fn validate_repo_ref(repo: &GitHubRepoRef) -> Result<(), GithubImportError> {
    validate_repo_owner(&repo.owner)?;
    validate_repo_name(&repo.repo)?;
    validate_repo_branch(&repo.branch)
}

fn invalid_repo_component(field: &'static str, value: &str) -> GithubImportError {
    GithubImportError::InvalidRepoComponent {
        field,
        value: value.to_string(),
    }
}

pub(crate) fn validate_repo_owner(value: &str) -> Result<(), GithubImportError> {
    if value.is_empty()
        || value.trim() != value
        || value.starts_with('-')
        || value.ends_with('-')
        || !value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
    {
        return Err(invalid_repo_component("owner", value));
    }
    Ok(())
}

pub(crate) fn validate_repo_name(value: &str) -> Result<(), GithubImportError> {
    if value.is_empty()
        || value.trim() != value
        || matches!(value, "." | "..")
        || !value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
    {
        return Err(invalid_repo_component("name", value));
    }
    Ok(())
}

pub(crate) fn validate_repo_branch(value: &str) -> Result<(), GithubImportError> {
    if value.is_empty()
        || value.trim() != value
        || matches!(value, "." | "..")
        || value
            .chars()
            .any(|ch| ch.is_control() || matches!(ch, '/' | '\\'))
    {
        return Err(invalid_repo_component("branch", value));
    }
    Ok(())
}

pub(crate) fn github_endpoint_url(
    endpoint: &GitHubMirrorEndpoint,
    surface: GitHubFetchSurface,
    path: &str,
) -> String {
    let base = endpoint_base(endpoint, surface);
    format!("{}{}", base.trim_end_matches('/'), path)
}

pub(crate) fn raw_file_url(
    endpoint: &GitHubMirrorEndpoint,
    repo: &GitHubRepoRef,
    file_path: &str,
) -> String {
    let mut url = reqwest::Url::parse(endpoint.raw_base)
        .expect("built-in GitHub raw endpoint must be a valid base URL");
    {
        let mut segments = url
            .path_segments_mut()
            .expect("built-in GitHub raw endpoint must be hierarchical");
        segments.pop_if_empty();
        for value in [&repo.owner, &repo.repo, &repo.branch] {
            segments.push(value);
        }
        for segment in file_path.trim_matches('/').split('/') {
            if !segment.is_empty() {
                segments.push(segment);
            }
        }
    }
    url.to_string()
}

fn endpoint_base(endpoint: &GitHubMirrorEndpoint, surface: GitHubFetchSurface) -> &'static str {
    match surface {
        GitHubFetchSurface::Api => endpoint.api_base,
        GitHubFetchSurface::Raw => endpoint.raw_base,
    }
}

#[cfg(test)]
pub(crate) fn validate_github_endpoint_request(
    endpoint: &GitHubMirrorEndpoint,
    surface: GitHubFetchSurface,
    request_url: &str,
) -> Result<(), GithubImportError> {
    validate_endpoint_request(endpoint, surface, request_url, true)
}

pub(super) fn validate_endpoint_request(
    endpoint: &GitHubMirrorEndpoint,
    surface: GitHubFetchSurface,
    request_url: &str,
    require_https: bool,
) -> Result<(), GithubImportError> {
    let base_url = reqwest::Url::parse(endpoint_base(endpoint, surface)).map_err(|e| {
        GithubImportError::InvalidUrl(format!(
            "Invalid built-in GitHub endpoint '{}': {}",
            endpoint.label, e
        ))
    })?;
    let request_url = reqwest::Url::parse(request_url).map_err(|e| {
        GithubImportError::InvalidUrl(format!("Invalid GitHub URL '{}': {}", request_url, e))
    })?;

    let base_path = base_url.path().trim_end_matches('/');
    let request_path = request_url.path();
    let within_base_path = base_path.is_empty()
        || request_path == base_path
        || request_path
            .strip_prefix(base_path)
            .is_some_and(|suffix| suffix.starts_with('/'));
    let valid_scheme = if require_https {
        request_url.scheme() == "https" && base_url.scheme() == "https"
    } else {
        request_url.scheme() == base_url.scheme()
    };
    let valid_port = if require_https {
        request_url.port_or_known_default() == Some(443)
            && base_url.port_or_known_default() == Some(443)
    } else {
        request_url.port_or_known_default() == base_url.port_or_known_default()
    };
    let valid = valid_scheme
        && request_url.username().is_empty()
        && request_url.password().is_none()
        && request_url.fragment().is_none()
        && request_url.host_str() == base_url.host_str()
        && valid_port
        && within_base_path;

    if !valid {
        return Err(GithubImportError::InvalidUrl(format!(
            "GitHub request URL is outside the built-in '{}' endpoint policy.",
            endpoint.label
        )));
    }
    Ok(())
}

fn github_mirror_cooldowns() -> &'static Mutex<HashMap<String, Instant>> {
    types::GITHUB_MIRROR_COOLDOWNS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn mirror_cooldown_key(endpoint: &GitHubMirrorEndpoint) -> String {
    format!(
        "{}|{}|{}",
        endpoint.label, endpoint.api_base, endpoint.raw_base
    )
}

pub(super) fn is_mirror_in_cooldown(endpoint: &GitHubMirrorEndpoint, now: Instant) -> bool {
    let key = mirror_cooldown_key(endpoint);
    let mut map = github_mirror_cooldowns()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match map.get(&key).copied() {
        Some(deadline) if deadline > now => true,
        Some(_) => {
            map.remove(&key);
            false
        }
        None => false,
    }
}

pub(super) fn record_mirror_cooldown(endpoint: &GitHubMirrorEndpoint, duration: TokioDuration) {
    if duration.is_zero() {
        return;
    }
    let key = mirror_cooldown_key(endpoint);
    let deadline = Instant::now() + duration;
    let mut map = github_mirror_cooldowns()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    map.insert(key, deadline);
}

#[cfg(test)]
pub(crate) fn reset_mirror_cooldowns() {
    let mut map = github_mirror_cooldowns()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    map.clear();
}
