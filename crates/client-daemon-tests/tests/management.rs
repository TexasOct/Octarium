//! Real local lifecycle acceptance. Prebuild the independent supervisor with:
//! cargo build -p octarium-supervisor --locked --offline
//! cargo nextest run -p octarium-daemon --test management --run-ignored only
//!
//! Test wrappers retain Child handles and accept shutdown over private pipes.
//! Neither production PID files nor bare PIDs authorize test cleanup.
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use octarium_client::ClientControl;
use octarium_daemon_manager::{LocalLaunch, LocalProfile, ManagementSnapshot, RuntimeState};
use octarium_wire::{WirePath, WireWorkspaceDefinition};

#[path = "support/binaries.rs"]
mod binaries;

struct Harness {
    // Must outlive wrappers and their listening sockets.
    directory: tempfile::TempDir,
    controls: mpsc::Receiver<(u8, UnixStream)>,
    peers: Vec<(u8, UnixStream)>,
    stopping: Arc<AtomicBool>,
    listener: Option<thread::JoinHandle<()>>,
    profile: LocalProfile,
}
impl Harness {
    fn new(missing_worker: bool) -> Self {
        let directory = tempfile::Builder::new()
            .prefix("ocm-")
            .tempdir_in("/tmp")
            .unwrap();
        let root = directory.path();
        let control = root.join("test.sock");
        let listener = UnixListener::bind(&control).unwrap();
        listener.set_nonblocking(true).unwrap();
        let (tx, controls) = mpsc::channel();
        let stopping = Arc::new(AtomicBool::new(false));
        let done = stopping.clone();
        let listener = thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        stream.set_nonblocking(false).unwrap();
                        stream
                            .set_read_timeout(Some(Duration::from_secs(2)))
                            .unwrap();
                        let mut role = [0];
                        if stream.read_exact(&mut role).is_ok() {
                            let _ = tx.send((role[0], stream));
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10))
                    }
                    Err(_) => break,
                }
            }
        });
        let daemon = crate::binaries::daemon_binary();
        let supervisor = std::env::var_os("OCTARIUM_TEST_SUPERVISOR")
            .map(PathBuf::from)
            .unwrap_or_else(|| daemon.with_file_name("octarium-supervisor"));
        assert!(
            supervisor.is_file(),
            "build octarium-supervisor first, or set OCTARIUM_TEST_SUPERVISOR"
        );
        // The wrappers hold their exact children and reap them before exiting.
        // Crash requests stop only the worker wrapper's owned daemon child.
        let script = r#"#!/usr/bin/env python3
import os, socket, subprocess, sys
s = socket.socket(socket.AF_UNIX)
s.connect(os.environ['OCTARIUM_TEST_CONTROL'])
role = b'S' if os.path.basename(sys.argv[0]) == 'supervisor' else b'W'
s.sendall(role)
program = os.environ['OCTARIUM_TEST_REAL_SUPERVISOR' if role == b'S' else 'OCTARIUM_TEST_REAL_DAEMON']
p = None
try:
    p = subprocess.Popen([program] + sys.argv[1:])
    s.settimeout(0.05)
    while p.poll() is None:
        try:
            command = s.recv(1)
        except socket.timeout:
            continue
        if command in (b'', b'X', b'C'):
            p.kill()
            p.wait()
            if command == b'C':
                print('controlled worker crash', file=sys.stderr, flush=True)
            break
finally:
    if p is not None:
        if p.poll() is None:
            p.kill()
        p.wait()
    s.close()
"#;
        for name in ["supervisor", "worker"] {
            let path = root.join(name);
            fs::write(&path, script).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let mut environment = BTreeMap::new();
        environment.insert("PATH".into(), std::env::var("PATH").unwrap());
        environment.insert("HOME".into(), root.display().to_string());
        environment.insert("OCTARIUM_DAEMON_FIXTURE_AGENT".into(), "1".into());
        environment.insert(
            "OCTARIUM_TEST_CONTROL".into(),
            control.display().to_string(),
        );
        environment.insert(
            "OCTARIUM_TEST_REAL_SUPERVISOR".into(),
            supervisor.display().to_string(),
        );
        environment.insert(
            "OCTARIUM_TEST_REAL_DAEMON".into(),
            daemon.display().to_string(),
        );
        let data = root.join("data");
        let launch = LocalLaunch::new(
            if missing_worker {
                root.join("missing-worker")
            } else {
                root.join("worker")
            },
            root.join("supervisor"),
            &data,
            root.join("sessions"),
        )
        .with_environment(environment);
        let profile = LocalProfile::managed(root.join("daemon.sock"), launch)
            .with_timeout(Duration::from_secs(10));
        Self {
            directory,
            controls,
            peers: Vec::new(),
            stopping,
            listener: Some(listener),
            profile,
        }
    }
    fn connect(&self) -> Result<ClientControl, octarium_client::RemoteError> {
        ClientControl::connect_profile(self.profile.clone(), "management-test", "0")
    }
    fn collect(&mut self) {
        self.peers.extend(self.controls.try_iter());
    }
    fn command(&mut self, role: u8, command: u8) {
        self.collect();
        let (_, stream) = self
            .peers
            .iter_mut()
            .rev()
            .find(|(kind, _)| *kind == role)
            .expect("owned wrapper control");
        stream.write_all(&[command]).unwrap();
        let mut byte = [0];
        assert_eq!(
            stream.read(&mut byte).unwrap(),
            0,
            "wrapper reaps its child before closing"
        );
    }
    fn status(&self) -> ManagementSnapshot {
        serde_json::from_slice(
            &fs::read(self.directory.path().join("data/manager/local/status.json")).unwrap(),
        )
        .unwrap()
    }
    fn await_status(&self, condition: impl Fn(&ManagementSnapshot) -> bool) -> ManagementSnapshot {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let snapshot = self.status();
            if condition(&snapshot) {
                return snapshot;
            }
            assert!(
                Instant::now() < deadline,
                "management status did not converge: {snapshot:?}"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
}
impl Drop for Harness {
    fn drop(&mut self) {
        self.collect();
        // Stop workers before supervisors, including after assertion failure.
        for role in *b"WS" {
            for (kind, stream) in &mut self.peers {
                if *kind == role {
                    let _ = stream.write_all(b"X");
                    let mut byte = [0];
                    let _ = stream.read(&mut byte);
                }
            }
        }
        self.stopping.store(true, Ordering::Relaxed);
        if let Some(listener) = self.listener.take() {
            let _ = listener.join();
        }
    }
}

#[test]
#[ignore = "requires the separately built octarium-supervisor binary"]
fn managed_lanes_recover_stale_endpoints_and_keep_one_backend_without_replay() {
    let mut harness = Harness::new(false);
    // A refused socket exists; path.exists() must not disable managed startup.
    drop(UnixListener::bind(harness.profile.socket()).unwrap());
    let controls = thread::scope(|scope| {
        let profile = &harness.profile;
        let handles: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(move || {
                    ClientControl::connect_profile(profile.clone(), "management-test", "0")
                        .expect("concurrent managed connect")
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(
        harness.status().starts(),
        1,
        "all starters share one supervisor/worker"
    );
    let control = controls[0].clone();
    let original_backend = control.client().server().backend_id.clone();
    let original_epoch = control.client().server().epoch;
    let project = harness.directory.path().join("project");
    fs::create_dir(&project).unwrap();
    let project = project.canonicalize().unwrap();
    control.register_project(&project, "Managed", None).unwrap();
    let registration = control
        .register_workspace(WireWorkspaceDefinition {
            id: "managed-workspace".into(),
            project: WirePath::from_path(&project).unwrap(),
            name: "Managed workspace".into(),
            sessions: Vec::new(),
        })
        .unwrap();
    let key = registration.workspace.to_api().unwrap();
    let workspace = control.open_workspace_key(key.clone()).unwrap();
    let service = workspace.backend().identity();
    drop(controls);
    assert_eq!(
        harness.status().runtime(),
        RuntimeState::Running,
        "dropping UI connections does not stop execution"
    );
    harness.command(b'W', b'C');
    let failed = harness.await_status(|status| status.runtime() == RuntimeState::Failed);
    assert!(
        failed.detail().unwrap().contains("controlled worker crash"),
        "bounded stderr diagnosis is retained: {failed:?}"
    );
    // A NEW control call is reconnected, not a replay of a failed mutation.
    let deadline = Instant::now() + Duration::from_secs(5);
    while control.client().closed_reason().is_none() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(control.registry().unwrap().projects.len(), 1);
    let replacement = workspace.replacement().unwrap();
    assert_eq!(replacement.key(), &key);
    assert_ne!(replacement.backend().identity(), service);
    let stale_cancel = replacement
        .backend()
        .cancel(&octarium_api::RequestId {
            service,
            sequence: 1,
        })
        .unwrap_err();
    assert_eq!(
        stale_cancel.code,
        octarium_api::ErrorCode::StaleService,
        "old observer identities must not cancel same-numbered work in a new service"
    );
    let fresh = harness.connect().unwrap();
    assert_eq!(fresh.client().server().backend_id, original_backend);
    assert_ne!(fresh.client().server().epoch, original_epoch);
    assert_eq!(harness.status().starts(), 2);
    assert_eq!(
        control.registry().unwrap().workspaces.len(),
        1,
        "registrations were not replayed"
    );
}

#[test]
#[ignore = "requires the separately built octarium-supervisor binary"]
fn crash_budget_survives_supervisor_restart_and_invalid_management_requests() {
    let mut harness = Harness::new(true);
    for _ in 0..4 {
        assert!(harness.connect().is_err());
    }
    assert_eq!(harness.status().runtime(), RuntimeState::CrashLoop);
    assert_eq!(harness.status().starts(), 3);
    let endpoint = harness
        .directory
        .path()
        .join("data/manager/local/control.sock");
    let mut stream = UnixStream::connect(&endpoint).unwrap();
    stream.write_all(b"invalid request").unwrap();
    stream.shutdown(std::net::Shutdown::Write).unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    assert!(bytes.is_empty());
    harness.command(b'S', b'X');
    assert!(harness.connect().is_err());
    assert_eq!(harness.status().runtime(), RuntimeState::CrashLoop);
    assert_eq!(
        harness.status().starts(),
        3,
        "supervisor restart must not reset persisted start budget"
    );
}
