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
fn managed_fast_path_persists_the_captured_configuration() {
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
    assert!(
        profile
            .directory()
            .unwrap()
            .join("deployment.json")
            .is_file()
    );
    let different = LocalProfile::managed(
        root.join("daemon.sock"),
        LocalLaunch::new(
            "/no/daemon",
            "/no/supervisor",
            &data,
            root.join("different-sessions"),
        ),
    );
    let manager = DaemonManager::new(
        different,
        Fake {
            calls: AtomicUsize::new(0),
            fail: None,
        },
    );
    assert_eq!(
        manager.connect().unwrap_err().kind(),
        FailureKind::InvalidState
    );
}
#[test]
fn later_clients_use_the_pinned_launch_without_reconfiguring_the_deployment() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    let data = root.join("data");
    let original = LocalProfile::managed(
        root.join("daemon.sock"),
        LocalLaunch::new(
            "/original/daemon",
            "/original/supervisor",
            &data,
            data.join("sessions"),
        )
        .with_environment([("PATH".into(), "/original/bin".into())].into()),
    );
    let connect = |profile| {
        DaemonManager::new(
            profile,
            Fake {
                calls: AtomicUsize::new(0),
                fail: None,
            },
        )
        .connect()
    };
    connect(original.clone()).unwrap();
    let path = original.directory().unwrap().join("deployment.json");
    let before = std::fs::read(&path).unwrap();
    let later = LocalProfile::managed(
        root.join("daemon.sock"),
        LocalLaunch::new(
            "/new/daemon",
            "/new/supervisor",
            &data,
            data.join("sessions"),
        )
        .with_environment(
            [
                ("PATH".into(), "/new/bin".into()),
                ("TMPDIR".into(), "/new/tmp".into()),
            ]
            .into(),
        ),
    );
    connect(later.clone()).expect("client launch context is not deployment identity");
    assert_eq!(
        std::fs::read(&path).unwrap(),
        before,
        "no implicit deployment update"
    );
    assert_eq!(
        local::deployment_config(&later).unwrap(),
        local::config(&original).unwrap(),
        "restart keeps the original captured launch"
    );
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
