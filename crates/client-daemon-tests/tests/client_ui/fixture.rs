use std::{
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use octarium_client::{
    ClientControl,
    files::FileAccess,
    startup::{LocalStartupResources, RemoteStartup},
};
use octarium_domain::workspace::{ProjectId, ProjectMetadata, WorkspaceDefinition, WorkspaceId};
use octarium_store::{
    persistence::{UiMetadataStore, UiStateV3},
    workspaces::dock::WorkspaceSnapshot,
};
use octarium_ui_app::ports::StartupPort;

use crate::support::TestDaemon;

/// Drop the exact daemon before its disposable data; capabilities never outlive
/// their process owner accidentally on an assertion failure.
pub(super) struct ClientFixture {
    observations: std::cell::RefCell<Vec<octarium_client::RemoteWorkspace>>,
    _daemon: Option<TestDaemon>,
    directory: tempfile::TempDir,
    pub control: ClientControl,
}
impl ClientFixture {
    pub fn new(state: &UiStateV3) -> Self {
        Self::configured(state, |_| {})
    }
    pub fn configured(state: &UiStateV3, configure: impl FnOnce(&mut Command)) -> Self {
        Self::seeded(state, |_| {}, configure)
    }
    pub fn seeded(
        state: &UiStateV3,
        prepare: impl FnOnce(&Path),
        configure: impl FnOnce(&mut Command),
    ) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let data = directory.path().join("data");
        UiMetadataStore::new(data.join("ui-metadata.json"))
            .save(state)
            .unwrap();
        prepare(&data);
        let socket = directory.path().join("daemon.sock");
        let mut command = Command::new(crate::binaries::daemon_binary());
        command
            .arg("--listen")
            .arg(&socket)
            .env("OCTARIUM_UI_DATA_DIR", &data)
            .env("OCTARIUM_SESSION_DIR", data.join("sessions"))
            .env("OCTARIUM_DAEMON_FIXTURE_AGENT", "1");
        configure(&mut command);
        let mut daemon = TestDaemon::spawn(command);
        let deadline = Instant::now() + Duration::from_secs(10);
        let control = loop {
            if let Some(status) = daemon.try_wait().expect("daemon status") {
                panic!("daemon exited: {status}: {}", daemon.diagnostics());
            }
            if let Ok(control) = ClientControl::connect_socket(&socket, "client-ui-test", "0.0.0") {
                break control;
            }
            assert!(Instant::now() < deadline, "daemon did not become ready");
            thread::sleep(Duration::from_millis(5));
        };
        Self {
            observations: Default::default(),
            _daemon: Some(daemon),
            directory,
            control,
        }
    }
    pub fn restart(&mut self, configure: impl FnOnce(&mut Command)) {
        self.observations.get_mut().clear();
        drop(self._daemon.take());
        let socket = self.directory.path().join("daemon.sock");
        let _ = std::fs::remove_file(&socket);
        let data = self.directory.path().join("data");
        let mut command = Command::new(crate::binaries::daemon_binary());
        command
            .arg("--listen")
            .arg(&socket)
            .env("OCTARIUM_UI_DATA_DIR", &data)
            .env("OCTARIUM_SESSION_DIR", data.join("sessions"))
            .env("OCTARIUM_DAEMON_FIXTURE_AGENT", "1");
        configure(&mut command);
        let mut daemon = TestDaemon::spawn(command);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(status) = daemon.try_wait().unwrap() {
                panic!(
                    "restarted daemon exited: {status}: {}",
                    daemon.diagnostics()
                );
            }
            if let Ok(control) = ClientControl::connect_socket(&socket, "client-ui-test", "0.0.0") {
                self.control = control;
                self._daemon = Some(daemon);
                return;
            }
            assert!(
                Instant::now() < deadline,
                "restarted daemon did not become ready"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }
    pub fn workspace(root: &Path, workspace: &WorkspaceId) -> Self {
        let root = root.canonicalize().unwrap();
        let project = ProjectId::from_persisted_path(&root).unwrap();
        let mut state = UiStateV3::default();
        state.projects.insert(
            project.clone(),
            ProjectMetadata {
                id: project.clone(),
                display_name: "Fixture".into(),
                description: None,
            },
        );
        state.project_order.push(project.clone());
        state.workspaces.insert(
            workspace.clone(),
            WorkspaceDefinition {
                id: workspace.clone(),
                project_id: project,
                name: "Fixture".into(),
                session_ids: vec![],
            },
        );
        state.workspace_order.push(workspace.clone());
        state.active_workspace = Some(workspace.clone());
        state.snapshots.insert(
            workspace.clone(),
            WorkspaceSnapshot::for_workspace(workspace.clone(), &root),
        );
        Self::new(&state)
    }
    pub fn client_directory(&self) -> std::path::PathBuf {
        self.directory.path().join("client")
    }
    pub fn resources(&self, request_id: u64) -> LocalStartupResources {
        let resources = RemoteStartup::connect_to(
            self.directory.path().join("daemon.sock"),
            self.client_directory(),
            None,
        )
        .resolve(request_id);
        assert!(
            resources.backend_error.is_none(),
            "{:?}",
            resources.backend_error
        );
        assert!(
            resources.workspace_error.is_none(),
            "{:?}",
            resources.workspace_error
        );
        assert!(resources.writer.legacy.is_none());
        resources
    }
    pub fn client_store(&self) -> octarium_store::persistence::ClientPreferenceStore {
        let control = self.control.clone();
        let backend = control.registry_authority().unwrap().backend_id;
        octarium_store::persistence::ClientPreferenceStore::remote(
            self.client_directory().join("client-state-v4.json"),
            backend,
            None,
            move || {
                control
                    .registry()
                    .map_err(|e| e.to_string())?
                    .to_api()
                    .map_err(|e| e.to_string())
            },
        )
        .unwrap()
    }
    pub fn files(&self, workspace: &WorkspaceId) -> FileAccess {
        let authority = self.control.registry_authority().unwrap();
        let root = authority.workspaces[workspace]
            .project_id
            .as_path()
            .to_path_buf();
        let key = octarium_api::WorkspaceKey {
            backend: authority.backend_id,
            workspace: workspace.clone(),
        };
        let observation = self.control.open_workspace_key(key).unwrap();
        let files = observation.files();
        self.observations.borrow_mut().push(observation);
        FileAccess::Daemon {
            files,
            root,
            logger: None,
        }
    }
}
