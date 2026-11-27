use super::*;
use crate::LocalLaunch;

fn supervisor(
    directory: &Path,
    snapshot: ManagementSnapshot,
    attempts: VecDeque<u64>,
) -> Supervisor {
    Supervisor {
        worker: None,
        snapshot,
        attempts,
        config: Config {
            socket: directory.join("business.sock"),
            launch: LocalLaunch::new("/missing", "/missing", directory, directory),
        },
        directory: directory.to_owned(),
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

#[test]
fn an_external_endpoint_is_never_adopted_and_never_clears_a_live_budget() {
    let directory = tempfile::tempdir().unwrap();
    let _external = UnixListener::bind(directory.path().join("business.sock")).unwrap();
    let stamp = now();
    let mut supervisor = supervisor(
        directory.path(),
        ManagementSnapshot::new(RuntimeState::CrashLoop, 4, 3, None),
        VecDeque::from([stamp, stamp, stamp]),
    );
    supervisor.ensure().unwrap();
    assert_eq!(supervisor.snapshot.runtime(), RuntimeState::CrashLoop);
    assert_eq!(supervisor.snapshot.starts(), 3);
}

#[test]
fn an_expired_budget_allows_one_more_start() {
    let directory = tempfile::tempdir().unwrap();
    // Three failures long ago: the persisted verdict must not outlive the window
    // it describes, or a single bad launch would block every later version.
    let mut supervisor = supervisor(
        directory.path(),
        ManagementSnapshot::new(RuntimeState::CrashLoop, 4, 3, None),
        VecDeque::from([0, 0, 0]),
    );
    supervisor.ensure().unwrap();
    assert_eq!(supervisor.snapshot.starts(), 4);
    assert_eq!(
        supervisor.snapshot.runtime(),
        RuntimeState::Failed,
        "the one allowed attempt reports why it failed"
    );
}
