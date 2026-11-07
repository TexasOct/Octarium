use super::*;
use crate::LocalLaunch;

#[test]
fn an_external_endpoint_cannot_clear_the_persisted_crash_loop_guard() {
    let directory = tempfile::tempdir().unwrap();
    let socket = directory.path().join("business.sock");
    let _external = UnixListener::bind(&socket).unwrap();
    let mut supervisor = Supervisor {
        worker: None,
        snapshot: ManagementSnapshot::new(RuntimeState::CrashLoop, 4, 3, None),
        attempts: VecDeque::new(),
        config: Config {
            socket,
            launch: LocalLaunch::new("/missing", "/missing", directory.path(), directory.path()),
        },
        directory: directory.path().to_owned(),
    };
    supervisor.ensure().unwrap();
    assert_eq!(supervisor.snapshot.runtime(), RuntimeState::CrashLoop);
    assert_eq!(supervisor.snapshot.starts(), 3);
}
