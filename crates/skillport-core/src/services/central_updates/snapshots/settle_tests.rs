//! When each repository is reported as settled, and which order the failures
//! and the retry queue keep.

use super::*;
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::Notify;
use SnapshotProgressStatus::{RepositoryCompleted, RepositoryFailed, RepositoryStarted};

type Events = Arc<Mutex<Vec<SnapshotProgressEvent>>>;

fn repos(names: &[&str]) -> Vec<GitHubRepoRef> {
    names
        .iter()
        .map(|name| GitHubRepoRef {
            owner: "owner".into(),
            repo: (*name).into(),
            branch: "main".into(),
            normalized_url: format!("https://github.com/owner/{name}"),
        })
        .collect()
}

fn snapshot() -> CentralUpdateRepositorySnapshot {
    let snapshot = GitHubRepoSnapshot::default();
    let digest = github_import::repository_snapshot_digest_from_local(&snapshot);
    CentralUpdateRepositorySnapshot::new("a".repeat(40), digest, snapshot)
}

fn recorder() -> (Events, SnapshotProgressReporter) {
    let events = Events::default();
    let recorded = Arc::clone(&events);
    (
        events,
        Arc::new(move |event| recorded.lock().unwrap().push(event)),
    )
}

/// `(status, repository, completed)` of the events that settle a repository.
fn settled(events: &Events) -> Vec<(SnapshotProgressStatus, String, usize)> {
    events
        .lock()
        .unwrap()
        .iter()
        .filter(|event| matches!(event.status, RepositoryCompleted | RepositoryFailed))
        .map(|event| {
            let name = event.repository_name.clone().unwrap();
            (event.status, name, event.completed)
        })
        .collect()
}

fn expected(
    rows: &[(SnapshotProgressStatus, &str)],
) -> Vec<(SnapshotProgressStatus, String, usize)> {
    rows.iter()
        .enumerate()
        .map(|(index, (status, name))| (*status, format!("owner/{name}"), index + 1))
        .collect()
}

async fn until(what: &str, done: impl Fn() -> bool) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {what}"));
}

#[tokio::test]
async fn a_repository_is_reported_as_soon_as_it_settles_and_a_retry_settles_it_once() {
    let repos = repos(&["blocked", "ready", "denied", "flaky", "broken"]);
    let gates: Arc<HashMap<&str, Notify>> = Arc::new(HashMap::from([
        ("blocked", Notify::new()),
        ("flaky", Notify::new()),
        ("broken", Notify::new()),
    ]));
    let attempts = Arc::new(Mutex::new(HashMap::<String, usize>::new()));
    let attempts_of = |name: &str| attempts.lock().unwrap().get(name).copied().unwrap_or(0);
    let downloader = {
        let (gates, attempts) = (Arc::clone(&gates), Arc::clone(&attempts));
        move |repo: GitHubRepoRef| {
            let (gates, attempts) = (Arc::clone(&gates), Arc::clone(&attempts));
            async move {
                let name = repo.repo.as_str();
                let attempt = {
                    let mut attempts = attempts.lock().unwrap();
                    let attempt = attempts.entry(repo.repo.clone()).or_default();
                    *attempt += 1;
                    *attempt
                };
                match (name, attempt) {
                    ("ready", _) => Ok(snapshot()),
                    ("denied", _) => Err(GithubImportError::RepoNotFound),
                    ("blocked", _) => {
                        gates[name].notified().await;
                        Ok(snapshot())
                    }
                    (_, 1) => Err(GithubImportError::ArchiveTimeout),
                    _ => {
                        gates[name].notified().await;
                        if name == "flaky" {
                            Ok(snapshot())
                        } else {
                            Err(GithubImportError::ArchiveTimeout)
                        }
                    }
                }
            }
        }
    };
    let (events, progress) = recorder();
    let cache = CentralUpdateSnapshotCache::default();
    let acquisition = prepare_snapshots_for_repo_refs_collecting_failures_with_downloader(
        &repos,
        &cache,
        SnapshotCachePolicy::Bypass,
        Some(progress),
        SNAPSHOT_DOWNLOAD_CONCURRENCY,
        downloader,
    );
    let first_pass = [(RepositoryCompleted, "ready"), (RepositoryFailed, "denied")];
    let driver = async {
        // The first download still blocks while the others already settled.
        until("the first pass", || {
            settled(&events).len() >= 2 && attempts_of("broken") == 1
        })
        .await;
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(settled(&events), expected(&first_pass));

        // A retry starts only after the whole first pass, and stays unsettled.
        assert_eq!(attempts_of("flaky"), 1);
        gates["blocked"].notify_one();
        until("the first retry", || attempts_of("flaky") == 2).await;
        let blocked = [
            first_pass[0],
            first_pass[1],
            (RepositoryCompleted, "blocked"),
        ];
        assert_eq!(settled(&events), expected(&blocked));
        gates["flaky"].notify_one();
        until("the second retry", || attempts_of("broken") == 2).await;
        gates["broken"].notify_one();
    };
    let (acquisition, ()) = tokio::join!(acquisition, driver);
    let acquisition = acquisition.unwrap();

    assert_eq!(
        settled(&events),
        expected(&[
            first_pass[0],
            first_pass[1],
            (RepositoryCompleted, "blocked"),
            (RepositoryCompleted, "flaky"),
            (RepositoryFailed, "broken"),
        ]),
        "every repository settles exactly once"
    );
    let events = events.lock().unwrap();
    assert!(events
        .windows(2)
        .all(|pair| pair[0].completed <= pair[1].completed && pair[1].total == 5));
    let started: Vec<_> = events
        .iter()
        .filter(|event| event.status == RepositoryStarted)
        .filter_map(|event| event.repository_name.as_deref())
        .collect();
    assert_eq!(
        started,
        [
            "owner/blocked",
            "owner/ready",
            "owner/denied",
            "owner/flaky",
            "owner/broken"
        ]
    );

    let mut acquired: Vec<_> = acquisition.snapshots.keys().cloned().collect();
    acquired.sort();
    let mut healthy: Vec<_> = [&repos[0], &repos[1], &repos[3]]
        .into_iter()
        .map(repo_cache_key)
        .collect();
    healthy.sort();
    assert_eq!(acquired, healthy);
    for key in &healthy {
        assert!(cache.get_fresh(key).is_some());
    }
    assert_eq!(
        (acquisition.retry_attempted, acquisition.retry_recovered),
        (2, 1)
    );
}

#[tokio::test]
async fn failures_and_retries_keep_the_acquisition_order_when_downloads_finish_in_reverse() {
    let names = ["denied-a", "retry-a", "retry-b", "denied-b", "healthy"];
    let repos = repos(&names);
    // Each repository waits until the one behind it has finished.
    let gates: Arc<Vec<Notify>> = Arc::new(names.iter().map(|_| Notify::new()).collect());
    gates[names.len() - 1].notify_one();
    let attempts = Arc::new(Mutex::new(Vec::<String>::new()));
    let downloader = {
        let (gates, attempts) = (Arc::clone(&gates), Arc::clone(&attempts));
        move |repo: GitHubRepoRef| {
            let (gates, attempts) = (Arc::clone(&gates), Arc::clone(&attempts));
            async move {
                let index = names.iter().position(|name| *name == repo.repo).unwrap();
                let retry = attempts.lock().unwrap().contains(&repo.repo);
                if !retry {
                    gates[index].notified().await;
                    if index > 0 {
                        gates[index - 1].notify_one();
                    }
                }
                attempts.lock().unwrap().push(repo.repo.clone());
                match repo.repo.as_str() {
                    "denied-a" => Err(GithubImportError::RepoNotFound),
                    "denied-b" => Err(GithubImportError::PreviewSnapshotIntegrity),
                    "retry-b" if retry => Ok(snapshot()),
                    "retry-a" | "retry-b" => Err(GithubImportError::ArchiveTimeout),
                    _ => Ok(snapshot()),
                }
            }
        }
    };
    let (events, progress) = recorder();

    let acquisition = prepare_snapshots_for_repo_refs_collecting_failures_with_downloader(
        &repos,
        &CentralUpdateSnapshotCache::default(),
        SnapshotCachePolicy::Bypass,
        Some(progress),
        names.len(),
        downloader,
    )
    .await
    .unwrap();

    assert_eq!(
        attempts.lock().unwrap().as_slice(),
        ["healthy", "denied-b", "retry-b", "retry-a", "denied-a", "retry-a", "retry-b"],
        "downloads finish in reverse, retries follow the acquisition order"
    );
    assert_eq!(
        settled(&events),
        expected(&[
            (RepositoryCompleted, "healthy"),
            (RepositoryFailed, "denied-b"),
            (RepositoryFailed, "denied-a"),
            (RepositoryFailed, "retry-a"),
            (RepositoryCompleted, "retry-b"),
        ])
    );
    // Fail-fast callers return the first of these.
    let failures: Vec<_> = acquisition
        .failures
        .iter()
        .map(|failure| failure.repo.repo.as_str())
        .collect();
    assert_eq!(failures, ["denied-a", "denied-b", "retry-a"]);
    assert_eq!(
        (acquisition.retry_attempted, acquisition.retry_recovered),
        (2, 1)
    );
}
