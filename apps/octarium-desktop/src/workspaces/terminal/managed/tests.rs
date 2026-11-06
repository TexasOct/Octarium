use std::sync::atomic::{AtomicBool, AtomicUsize};

use octarium_api::terminal_agents::{TerminalAgentKind, TerminalAgentLifecycle};
use octarium_domain::workspace::WorkspaceTerminalId;
use octarium_service::{LocalBackend, LocalBackendConfig, LocalBackendWorker};
use octarium_sessions::service::{RuntimeService, WorkerSpawner};
use octarium_store::{
    files::{FileServiceAdapter, WorkspaceService},
    persistence::paths_for_metadata_store,
    workspaces::WorkspaceRegistryAdapter,
};

use super::*;
use crate::workspaces::terminal::test_support::{self, Runtime, Stores, Trace};

struct Fixture {
    stores: Stores,
    _backend: LocalBackend,
    worker: LocalBackendWorker<Runtime>,
    reporter: TerminalAgentReporter,
}
fn fixture() -> Fixture {
    let stores = test_support::stores();
    let runtime = RuntimeService::with_runtime(
        octarium_service::allocate_service_id(stores.workspace.backend.clone()),
        Runtime {
            trace: Arc::new(Mutex::new(Trace::default())),
            stop_entered: None,
            stop_gate: None,
        },
        WorkerSpawner::queued(Arc::new(Mutex::new(Default::default()))),
        stores.directory.path().join("sessions"),
    );
    let files = FileServiceAdapter::new(
        WorkspaceService::for_workspace(&stores.root, stores.workspace.workspace.clone()).unwrap(),
        stores.workspace.clone(),
    );
    let paths = paths_for_metadata_store(&stores.store);
    let activation = octarium_store::persistence::load_activation(&paths)
        .unwrap()
        .unwrap();
    let registry = WorkspaceRegistryAdapter::open_published(
        paths,
        activation.generation,
        stores.workspace.backend.clone(),
    )
    .unwrap();
    let (backend, worker) = LocalBackend::new(
        LocalBackendConfig {
            backend_id: stores.workspace.backend.clone(),
            workspace: stores.workspace.clone(),
            capabilities: octarium_service::capabilities::desktop(),
            offline_reader: test_support::reader(),
        },
        runtime,
        files,
        registry,
    );
    let reporter = backend
        .admit_terminal_agent(
            WorkspaceTerminalId::parse("managed-test").unwrap(),
            TerminalAgentKind::ClaudeCode,
        )
        .unwrap();
    Fixture {
        stores,
        _backend: backend,
        worker,
        reporter,
    }
}

struct Prepared {
    executable: std::path::PathBuf,
    arguments: Vec<OsString>,
    drops: Arc<AtomicUsize>,
    drop_gate: Option<Arc<AtomicBool>>,
    panic: bool,
    configuration_panic: bool,
    fail: bool,
}
impl PreparedTerminalAgent for Prepared {
    fn executable(&self) -> &Path {
        &self.executable
    }
    fn arguments(&self) -> &[OsString] {
        &self.arguments
    }
    fn environment(&self) -> &[(OsString, OsString)] {
        &[]
    }
    fn supported(&self) -> bool {
        assert!(!self.configuration_panic, "injected configuration panic");
        true
    }
    fn drain(&mut self) -> Vec<Observation> {
        assert!(!self.panic, "injected observer panic");
        if std::mem::take(&mut self.fail) {
            vec![Observation::StartFailed]
        } else {
            Vec::new()
        }
    }
}
impl Drop for Prepared {
    fn drop(&mut self) {
        while self
            .drop_gate
            .as_ref()
            .is_some_and(|gate| !gate.load(Ordering::SeqCst))
        {
            thread::sleep(Duration::from_millis(1));
        }
        self.drops.fetch_add(1, Ordering::SeqCst);
    }
}
fn prepared(script: &str, drops: Arc<AtomicUsize>) -> Prepared {
    Prepared {
        executable: "/bin/sh".into(),
        arguments: vec!["-c".into(), script.into()],
        drops,
        drop_gate: None,
        panic: false,
        configuration_panic: false,
        fail: false,
    }
}
fn wait_until(mut predicate: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !predicate() {
        assert!(
            Instant::now() < deadline,
            "managed terminal cleanup did not settle"
        );
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn observer_admission_refusal_never_launches_a_child() {
    let mut fixture = fixture();
    let marker = fixture.stores.root.join("must-not-launch");
    let drops = Arc::new(AtomicUsize::new(0));
    let prepared = prepared(&format!("touch '{}'", marker.display()), drops.clone());
    let result = ManagedTerminalAgent::spawn_with_observer(
        &fixture.stores.root,
        fixture.reporter.clone(),
        || Ok(Box::new(prepared)),
        None,
        Default::default(),
        |_| Err(std::io::Error::other("observer admission refused")),
    );
    assert!(result.is_err());
    assert!(!marker.exists());
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    fixture.worker.pump();
    assert_eq!(
        fixture.reporter.snapshot().lifecycle,
        TerminalAgentLifecycle::StartFailed
    );
}

#[test]
fn configuration_panic_is_contained_before_child_launch() {
    let mut fixture = fixture();
    let marker = fixture.stores.root.join("configuration-must-not-launch");
    let drops = Arc::new(AtomicUsize::new(0));
    let mut prepared = prepared(&format!("touch '{}'", marker.display()), drops.clone());
    prepared.configuration_panic = true;
    let error = ManagedTerminalAgent::spawn(
        &fixture.stores.root,
        fixture.reporter.clone(),
        || Ok(Box::new(prepared)),
        None,
        Default::default(),
    )
    .err()
    .expect("configuration panic is a spawn failure");
    assert_eq!(error.to_string(), "terminal adapter configuration panicked");
    assert!(!marker.exists());
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    fixture.worker.pump();
    assert_eq!(
        fixture.reporter.snapshot().lifecycle,
        TerminalAgentLifecycle::StartFailed
    );
}

#[test]
fn failed_pty_launch_settles_observer_and_configuration_before_returning_error() {
    let mut fixture = fixture();
    let drops = Arc::new(AtomicUsize::new(0));
    let mut prepared = prepared("exit 0", drops.clone());
    prepared.executable = "/no-such-octarium-test-program".into();
    assert!(
        ManagedTerminalAgent::spawn(
            &fixture.stores.root,
            fixture.reporter.clone(),
            || Ok(Box::new(prepared)),
            None,
            Default::default()
        )
        .is_err()
    );
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    fixture.worker.pump();
    assert_eq!(
        fixture.reporter.snapshot().lifecycle,
        TerminalAgentLifecycle::StartFailed
    );
}

#[test]
fn original_shutdown_deadline_includes_observer_and_retains_configuration_on_timeout() {
    let mut fixture = fixture();
    let drops = Arc::new(AtomicUsize::new(0));
    let gate = Arc::new(AtomicBool::new(false));
    let mut prepared = prepared("exit 0", drops.clone());
    prepared.drop_gate = Some(gate.clone());
    let managed = ManagedTerminalAgent::spawn(
        &fixture.stores.root,
        fixture.reporter.clone(),
        || Ok(Box::new(prepared)),
        None,
        Default::default(),
    )
    .unwrap();
    wait_until(|| managed.runtime.cleanup_finished());
    let deadline = Instant::now() + Duration::from_millis(10);
    let result = managed.shutdown_until(deadline);
    let still_retained = drops.load(Ordering::SeqCst) == 0 && !managed.cleanup_finished();
    fixture.worker.pump();
    let not_exited = fixture.reporter.snapshot().lifecycle != TerminalAgentLifecycle::Exited;
    gate.store(true, Ordering::SeqCst);
    assert!(result.is_err());
    assert!(still_retained);
    assert!(not_exited);
    managed
        .shutdown_until(Instant::now() + Duration::from_secs(5))
        .unwrap();
    assert!(managed.cleanup_finished());
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    fixture.worker.pump();
    assert_eq!(
        fixture.reporter.snapshot().lifecycle,
        TerminalAgentLifecycle::Exited
    );
}

#[test]
fn decoder_panic_or_start_failure_stops_child_and_releases_original_adapter_after_cleanup() {
    for panic in [false, true] {
        let mut fixture = fixture();
        let drops = Arc::new(AtomicUsize::new(0));
        let mut prepared = prepared("exec sleep 30", drops.clone());
        prepared.panic = panic;
        prepared.fail = !panic;
        let managed = ManagedTerminalAgent::spawn(
            &fixture.stores.root,
            fixture.reporter.clone(),
            || Ok(Box::new(prepared)),
            None,
            Default::default(),
        )
        .unwrap();
        wait_until(|| managed.cleanup_finished());
        assert!(managed.runtime.cleanup_finished());
        assert_eq!(drops.load(Ordering::SeqCst), 1);
        fixture.worker.pump();
        // StartFailed is a terminal projection; later physical exit cannot
        // overwrite the original failure reported to the UI.
        assert_eq!(
            fixture.reporter.snapshot().lifecycle,
            TerminalAgentLifecycle::StartFailed
        );
    }
}

#[test]
fn dropping_view_handle_preserves_background_cleanup_custody() {
    let mut fixture = fixture();
    let drops = Arc::new(AtomicUsize::new(0));
    let prepared = prepared("exec sleep 30", drops.clone());
    let managed = ManagedTerminalAgent::spawn(
        &fixture.stores.root,
        fixture.reporter.clone(),
        || Ok(Box::new(prepared)),
        None,
        Default::default(),
    )
    .unwrap();
    let pty = managed.runtime.clone();
    drop(managed);
    wait_until(|| drops.load(Ordering::SeqCst) == 1);
    assert!(pty.cleanup_finished());
    fixture.worker.pump();
    assert_eq!(
        fixture.reporter.snapshot().lifecycle,
        TerminalAgentLifecycle::Exited
    );
}
