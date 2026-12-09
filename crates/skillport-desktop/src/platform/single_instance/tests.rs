use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use super::{acquire, forward, Acquired, ForwardError, InstanceName};

const CHILD_NAME_ENV: &str = "SKILLPORT_TEST_SINGLE_INSTANCE_NAME";
const CHILD_ARG_ENV: &str = "SKILLPORT_TEST_SINGLE_INSTANCE_ARG";
const RECV_TIMEOUT: Duration = Duration::from_secs(10);

/// A per-test name that cannot collide with an installed SkillPort (1.x or
/// 2.0) or with another test in this run.
fn unique_name(tag: &str) -> InstanceName {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    InstanceName::for_data_dir(
        &format!("skillport-test-{}-{tag}-{n}", std::process::id()),
        Path::new("unused"),
    )
}

fn argv(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

fn primary(name: &InstanceName) -> (super::PrimaryInstance, mpsc::Receiver<Vec<String>>) {
    let (tx, rx) = mpsc::channel();
    match acquire(name, move |argv| {
        let _ = tx.send(argv);
    })
    .expect("acquire primary")
    {
        Acquired::Primary(instance) => (instance, rx),
        Acquired::Secondary => panic!("the first acquire must be primary"),
    }
}

#[test]
fn names_are_stable_per_data_dir_and_differ_between_dirs() {
    let a = InstanceName::for_data_dir("com.example.app", Path::new(r"C:\Users\a\.skillsmanage"));
    let again =
        InstanceName::for_data_dir("com.example.app", Path::new(r"C:\Users\a\.skillsmanage"));
    let other = InstanceName::for_data_dir("com.example.app", Path::new(r"D:\isolated"));
    assert_eq!(a, again);
    assert_ne!(a, other);
    assert!(a.mutex().starts_with(r"Local\com.example.app."));
    assert!(a.pipe().starts_with("com.example.app."));
    assert!(!a.pipe().contains(['\\', '/']));
}

#[cfg(windows)]
#[test]
fn data_dir_case_does_not_split_the_instance_on_windows() {
    let lower = InstanceName::for_data_dir("app", Path::new(r"c:\users\a\.skillsmanage"));
    let upper = InstanceName::for_data_dir("app", Path::new(r"C:\Users\A\.SkillsManage"));
    assert_eq!(lower, upper);
}

#[test]
fn a_second_acquire_is_secondary_and_forwards_its_arguments() {
    let name = unique_name("inproc");
    let (_primary, received) = primary(&name);

    assert!(matches!(
        acquire(&name, |_| panic!("a secondary never listens")).expect("acquire again"),
        Acquired::Secondary
    ));
    let sent = argv(&["skillport.exe", "skillport://import?source=x"]);
    let receipt = forward(&name, &sent, Duration::from_secs(5)).expect("forward");

    assert_eq!(receipt.primary_pid, std::process::id());
    assert_eq!(
        received.recv_timeout(RECV_TIMEOUT).expect("forwarded"),
        sent
    );
}

#[test]
fn every_forward_is_delivered_in_order() {
    let name = unique_name("order");
    let (_primary, received) = primary(&name);
    for index in 0..3 {
        let sent = argv(&["skillport.exe", &format!("--n={index}")]);
        forward(&name, &sent, Duration::from_secs(5)).expect("forward");
        assert_eq!(
            received.recv_timeout(RECV_TIMEOUT).expect("forwarded"),
            sent
        );
    }
}

#[test]
fn forwarding_without_a_primary_times_out() {
    let name = unique_name("absent");
    assert!(matches!(
        forward(&name, &argv(&["skillport.exe"]), Duration::from_millis(200)),
        Err(ForwardError::Unreachable(_))
    ));
}

#[test]
fn an_oversized_frame_is_rejected_by_the_primary() {
    let name = unique_name("oversized");
    let (_primary, received) = primary(&name);
    let huge = "x".repeat(super::MAX_FRAME_BYTES + 1);
    assert!(forward(
        &name,
        &argv(&["skillport.exe", &huge]),
        Duration::from_secs(5)
    )
    .is_err());
    assert!(received.recv_timeout(Duration::from_millis(300)).is_err());
}

#[test]
fn dropping_the_primary_releases_the_instance() {
    let name = unique_name("release");
    let (first, _rx) = primary(&name);
    drop(first);
    let (_second, received) = primary(&name);
    let sent = argv(&["skillport.exe"]);
    forward(&name, &sent, Duration::from_secs(5)).expect("forward to the new primary");
    assert_eq!(
        received.recv_timeout(RECV_TIMEOUT).expect("forwarded"),
        sent
    );
}

/// Two real processes: this test binary re-runs itself as the second launch.
#[test]
fn a_second_process_is_secondary_and_forwards_to_the_first() {
    let name = unique_name("twoproc");
    let (_primary, received) = primary(&name);
    let uri = "skillport://import?source=https%3A%2F%2Fgithub.com%2Fowner%2Frepo";

    let output = Command::new(std::env::current_exe().expect("test binary"))
        .args([
            "--exact",
            "platform::single_instance::tests::second_process_entry",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD_NAME_ENV, name.seed())
        .env(CHILD_ARG_ENV, uri)
        .output()
        .expect("spawn second process");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "child failed: {stdout}");
    assert!(
        stdout.contains(&format!("forwarded-to={}", std::process::id())),
        "child output: {stdout}"
    );

    let forwarded = received.recv_timeout(RECV_TIMEOUT).expect("forwarded argv");
    assert_eq!(forwarded.len(), 2);
    assert_eq!(forwarded[1], uri);
}

/// Child half of the two-process test; a no-op in a normal test run.
#[test]
fn second_process_entry() {
    let (Ok(seed), Ok(uri)) = (std::env::var(CHILD_NAME_ENV), std::env::var(CHILD_ARG_ENV)) else {
        return;
    };
    let name = InstanceName::for_data_dir(&seed, Path::new("unused"));
    assert!(matches!(
        acquire(&name, |_| panic!("a secondary never listens")).expect("acquire"),
        Acquired::Secondary
    ));
    let receipt = forward(
        &name,
        &argv(&["skillport.exe", &uri]),
        Duration::from_secs(5),
    )
    .expect("forward");
    println!("forwarded-to={}", receipt.primary_pid);
}
