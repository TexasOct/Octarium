use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
struct Fake {
    calls: AtomicUsize,
    fail: Option<FailureKind>,
}
impl Connector for Fake {
    type Connection = usize;
    fn connect(&self, _: &std::path::Path) -> Result<(usize, String), ManagementError> {
        let count = self.calls.fetch_add(1, Ordering::Relaxed);
        if let Some(kind) = self.fail {
            return Err(ManagementError::new(kind, "probe", "fixture refusal"));
        }
        Ok((
            count,
            if count == 0 {
                "backend-one"
            } else {
                "backend-two"
            }
            .into(),
        ))
    }
}
#[test]
fn attach_only_never_creates_management_state_or_starts_a_process() {
    let root = tempfile::tempdir().unwrap();
    let socket = root.path().join("missing/daemon.sock");
    let manager = DaemonManager::new(
        LocalProfile::attach(&socket),
        Fake {
            calls: AtomicUsize::new(0),
            fail: Some(FailureKind::Unavailable),
        },
    );
    assert_eq!(manager.observe().unwrap().runtime(), RuntimeState::Unknown);
    assert_eq!(
        manager.connect().unwrap_err().kind(),
        FailureKind::Unavailable
    );
    assert!(!root.path().join("missing").exists());
    assert!(
        manager
            .plan_change(ChangeIntent::Start)
            .blocked_reason()
            .is_some()
    );
}
#[test]
fn read_only_directory_validation_preserves_missing_paths_and_permissions() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("client");
    assert_eq!(
        validate_private_directory(&directory).unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );
    assert!(!directory.exists());
    std::fs::create_dir(&directory).unwrap();
    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o750)).unwrap();
    validate_private_directory(&directory).unwrap();
    assert_eq!(
        std::fs::metadata(&directory).unwrap().permissions().mode() & 0o777,
        0o750
    );
    let alias = root.path().join("alias");
    symlink(&directory, &alias).unwrap();
    assert_eq!(
        validate_private_directory(&alias).unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied
    );
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o777)).unwrap();
    assert_eq!(
        validate_private_directory(&directory).unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied
    );
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn authentication_and_compatibility_failures_never_start_or_create_files() {
    for kind in [
        FailureKind::Denied,
        FailureKind::Incompatible,
        FailureKind::WrongBackend,
    ] {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        let profile = LocalProfile::managed(
            root.path().join("daemon.sock"),
            LocalLaunch::new("/no/daemon", "/no/supervisor", &data, data.join("sessions")),
        );
        let manager = DaemonManager::new(
            profile,
            Fake {
                calls: AtomicUsize::new(0),
                fail: Some(kind),
            },
        );
        assert_eq!(manager.connect().unwrap_err().kind(), kind);
        assert!(!data.exists());
    }
}
#[test]
fn a_new_lane_must_not_rebind_an_existing_backend() {
    let manager = DaemonManager::new(
        LocalProfile::attach("/unused"),
        Fake {
            calls: AtomicUsize::new(0),
            fail: None,
        },
    );
    assert_eq!(manager.connect().unwrap(), 0);
    assert_eq!(
        manager.connect().unwrap_err().kind(),
        FailureKind::WrongBackend
    );
}
#[test]
fn saved_registration_pin_is_checked_by_a_fresh_manager_before_any_writes() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    for profile in [
        LocalProfile::attach(root.path().join("daemon.sock")),
        LocalProfile::managed(
            root.path().join("daemon.sock"),
            LocalLaunch::new("/no/daemon", "/no/supervisor", &data, data.join("sessions")),
        ),
    ] {
        let manager = DaemonManager::new(
            profile.with_expected_backend("not-backend-one"),
            Fake {
                calls: AtomicUsize::new(0),
                fail: None,
            },
        );
        assert_eq!(
            manager.connect().unwrap_err().kind(),
            FailureKind::WrongBackend
        );
        assert!(
            !data.exists(),
            "wrong identity grants no deployment write/start authority"
        );
    }
    let manager = DaemonManager::new(
        LocalProfile::attach("/unused").with_expected_backend("backend-one"),
        Fake {
            calls: AtomicUsize::new(0),
            fail: None,
        },
    );
    assert_eq!(manager.connect().unwrap(), 0);
    assert_eq!(
        manager.connect().unwrap_err().kind(),
        FailureKind::WrongBackend
    );
}

#[test]
fn update_and_stop_are_blocked_without_atomic_backend_drain() {
    let manager = DaemonManager::new(
        LocalProfile::attach("/unused"),
        Fake {
            calls: AtomicUsize::new(0),
            fail: None,
        },
    );
    for intent in [
        ChangeIntent::Stop,
        ChangeIntent::Update,
        ChangeIntent::Rollback,
    ] {
        let plan = manager.plan_change(intent);
        assert!(plan.blocked_reason().is_some());
        assert_eq!(
            manager.apply_change(&plan).unwrap_err().kind(),
            FailureKind::Unsupported
        );
    }
}
#[test]
fn a_managed_deployment_persists_only_the_store_binding() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let data = root.join("data");
    let launch = LocalLaunch::new("/no/daemon", "/no/supervisor", &data, data.join("sessions"));
    let profile = LocalProfile::managed(root.join("daemon.sock"), launch);
    let manager = DaemonManager::new(
        profile.clone(),
        Fake {
            calls: AtomicUsize::new(0),
            fail: None,
        },
    );
    assert_eq!(manager.connect().unwrap(), 0);
    let directory = profile.directory().unwrap();
    assert!(directory.join("backend.json").is_file());
    assert!(
        !directory.join("deployment.json").exists(),
        "no endpoint, executable or environment is written next to the user data"
    );
}
#[test]
fn storage_and_endpoint_are_not_launch_identity() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let data = root.join("data");
    let portable = LocalProfile::managed(
        root.join("daemon.sock"),
        LocalLaunch::new(
            "/no/daemon",
            "/no/supervisor",
            &data,
            // A tree copied to another host keeps its own paths; a moved session
            // root is not a reason to refuse starting.
            root.join("different-sessions"),
        ),
    );
    let manager = DaemonManager::new(
        portable,
        Fake {
            calls: AtomicUsize::new(0),
            fail: None,
        },
    );
    assert_eq!(manager.connect().unwrap(), 0);
}
#[test]
fn launching_drops_a_legacy_pin_before_spawning() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let data = root.join("data");
    let profile = LocalProfile::managed(
        root.join("daemon.sock"),
        LocalLaunch::new("/no/daemon", "/no/supervisor", &data, data.join("sessions")),
    );
    let directory = profile.directory().unwrap();
    std::fs::create_dir_all(&directory).unwrap();
    let legacy = directory.join("deployment.json");
    // What an earlier version wrote: absolute launch paths of another install.
    std::fs::write(
        &legacy,
        br#"{"socket":"/elsewhere/daemon.sock","launch":{"daemon":"/old/daemon","supervisor":"/old/supervisor","data":"/old/data","sessions":"/old/sessions","environment":{"PATH":"/old/bin"}}}"#,
    )
    .unwrap();
    let error = local::ensure(&profile).unwrap_err();
    assert_eq!(error.kind(), FailureKind::Startup);
    assert!(
        error.detail().starts_with("/no/supervisor"),
        "the recorded path is never reused: {}",
        error.detail()
    );
    assert!(!legacy.exists(), "host-specific launch state is not kept");
}
#[test]
fn lock_is_stable_exclusive_and_refuses_symlinks() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("lock");
    let lock = DeploymentLock::acquire(&path).unwrap();
    assert!(DeploymentLock::acquire(&path).is_err());
    drop(lock);
    assert!(path.is_file());
    let lock = DeploymentLock::acquire(&path).unwrap();
    drop(lock);
    let alias = root.path().join("alias");
    std::os::unix::fs::symlink(&path, &alias).unwrap();
    assert!(DeploymentLock::acquire(&alias).is_err());
}
#[test]
fn stop_local_asks_the_supervisor_and_refuses_attach_only_profiles() {
    use std::io::Read as _;
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let data = root.join("data");
    let launch = LocalLaunch::new("/no/daemon", "/no/supervisor", &data, data.join("sessions"));
    let profile = LocalProfile::managed(root.join("daemon.sock"), launch);
    let directory = profile.directory().unwrap();
    std::fs::create_dir_all(&directory).unwrap();
    let listener = std::os::unix::net::UnixListener::bind(directory.join("control.sock")).unwrap();

    stop_local(&profile).unwrap();
    // The request is written, not awaited: the caller quits right after it.
    let (mut stream, _) = listener.accept().unwrap();
    let mut request = String::new();
    stream.read_to_string(&mut request).unwrap();
    assert_eq!(request, "v1 stop");

    let attach = LocalProfile::attach("/unused");
    assert_eq!(
        stop_local(&attach).unwrap_err().kind(),
        FailureKind::Unsupported
    );
}

#[test]
fn shutdown_local_answers_at_once_when_nothing_runs() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let data = root.join("data");
    let launch = LocalLaunch::new("/no/daemon", "/no/supervisor", &data, data.join("sessions"));
    let profile = LocalProfile::managed(root.join("daemon.sock"), launch);
    std::fs::create_dir_all(profile.directory().unwrap()).unwrap();

    // No supervisor holds the deployment, no worker listens: done, not waited on.
    shutdown_local(&profile, std::time::Duration::from_millis(500)).unwrap();
    // An attach-only profile owns no process, and that is not an error.
    shutdown_local(
        &LocalProfile::attach("/unused"),
        std::time::Duration::from_millis(50),
    )
    .unwrap();
}

#[test]
fn shutdown_local_reports_a_deployment_that_never_leaves() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let data = root.join("data");
    let launch = LocalLaunch::new("/no/daemon", "/no/supervisor", &data, data.join("sessions"));
    let profile = LocalProfile::managed(root.join("daemon.sock"), launch);
    let directory = profile.directory().unwrap();
    std::fs::create_dir_all(&directory).unwrap();
    // A live supervisor: its deployment lock is held for as long as it runs.
    let _running = DeploymentLock::acquire(&directory.join("supervisor.lock")).unwrap();

    let error = shutdown_local(&profile, std::time::Duration::from_millis(150)).unwrap_err();
    assert_eq!(error.kind(), FailureKind::InvalidState);
}
