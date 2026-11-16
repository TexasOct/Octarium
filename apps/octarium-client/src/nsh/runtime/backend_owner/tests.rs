use super::*;

mod managed;

struct DaemonGuard(Option<crate::LocalDaemon>);
impl Drop for DaemonGuard {
    fn drop(&mut self) {
        if let Some(daemon) = self.0.take() {
            daemon.shutdown();
        }
    }
}

#[test]
fn backend_owner_replacement_and_failure_leave_another_backend_usable() {
    let program = std::env::var_os("OCTARIUM_TEST_DAEMON")
        .expect("run through scripts/test_client_daemon.py -- <test command>");
    let directory = tempfile::Builder::new()
        .prefix("owners-")
        .tempdir_in("/tmp")
        .unwrap();
    let socket_a = directory.path().join("a.sock");
    let socket_b = directory.path().join("b.sock");
    let mut daemon_a = DaemonGuard(Some(
        crate::LocalDaemon::start(
            program.clone(),
            &socket_a,
            directory.path().join("data-a"),
            None,
            "owner-test",
            "test",
        )
        .unwrap(),
    ));
    let _daemon_b = DaemonGuard(Some(
        crate::LocalDaemon::start(
            program,
            &socket_b,
            directory.path().join("data-b"),
            None,
            "owner-test",
            "test",
        )
        .unwrap(),
    ));
    let mut a = BackendOwner::new(
        octarium_daemon_manager::LocalProfile::attach(socket_a),
        directory.path().join("client"),
    );
    let mut b = BackendOwner::new(
        octarium_daemon_manager::LocalProfile::attach(socket_b),
        directory.path().join("client"),
    );
    let (_, service_a) = a
        .connect()
        .unwrap_or_else(|error| panic!("{}", error.detail));
    let (_, service_b) = b
        .connect()
        .unwrap_or_else(|error| panic!("{}", error.detail));
    assert_ne!(service_a.backend, service_b.backend);
    let original_a = a.control().unwrap().client().clone();
    a.disconnect();
    assert!(a.control().is_err());
    assert!(
        original_a.closed_reason().is_none(),
        "replacement never revokes an original receipt lane"
    );
    assert_eq!(b.control().unwrap().daemon_service_id().unwrap(), service_b);
    b.control().unwrap().registry_snapshot().unwrap();
    let (_, rebound) = a
        .connect()
        .unwrap_or_else(|error| panic!("{}", error.detail));
    assert_eq!(rebound, service_a);
    assert!(
        !Arc::ptr_eq(&original_a, a.control().unwrap().client()),
        "explicit reconnect acquires a new lane"
    );
    daemon_a.0.take().unwrap().shutdown();
    assert!(a.control().unwrap().registry_snapshot().is_err());
    assert!(
        a.connect().is_err(),
        "attach-only failure never starts a daemon"
    );
    assert!(
        a.control().is_err(),
        "a failed replacement installs no stale authority"
    );
    b.control().unwrap().registry_snapshot().unwrap();
    assert_eq!(b.control().unwrap().daemon_service_id().unwrap(), service_b);
}
