//! Production startup owns client preferences and daemon observations only.
//! No backend store, agent registry or runtime is composed in this path.
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use octarium_api::{
    BackendError, Command, CommandResult, Query, QueryResult, RequestPoll, WorkspaceKey,
};
use octarium_store::persistence::*;
use octarium_ui_app::ports::{StartupPort, StartupResources, StartupScope};

use super::{LocalStartupResources, LocalStartupView, StartupWriters};
use crate::{
    ClientControl,
    workspaces::{LocalWorkspaces, WorkspaceAcquirePoll},
};

pub struct RemoteStartup {
    profile: octarium_daemon_manager::LocalProfile,
    client_directory: PathBuf,
    logger: Option<octarium_logging::Logger>,
}
impl RemoteStartup {
    /// Capture configuration on the foreground; all connection/disk work runs
    /// later through StartupPort::resolve on the startup worker.
    pub fn from_environment(logger: Option<octarium_logging::Logger>) -> Self {
        let metadata = UiMetadataStore::default_path();
        let directory = std::env::var_os("OCTARIUM_CLIENT_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                metadata
                    .parent()
                    .unwrap_or_else(|| std::path::Path::new("."))
                    .join("client")
            });
        let paths = octarium_paths::UserPaths::discover();
        let companion = |variable: &str, name: &str| {
            std::env::var_os(variable)
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    std::env::current_exe()
                        .unwrap_or_else(|_| PathBuf::from("octarium-ui"))
                        .with_file_name(name)
                })
        };
        let launch = octarium_daemon_manager::LocalLaunch::new(
            companion("OCTARIUM_DAEMON_PATH", "octarium-daemon"),
            companion("OCTARIUM_SUPERVISOR_PATH", "octarium-supervisor"),
            paths.data(),
            paths.sessions(),
        )
        .capture_environment();
        Self {
            profile: octarium_daemon_manager::LocalProfile::managed(
                crate::default_socket_path(),
                launch,
            ),
            client_directory: directory,
            logger,
        }
    }
    /// Connect to an explicitly managed daemon. Never starts a process.
    pub fn connect_to(
        socket: PathBuf,
        client_directory: PathBuf,
        logger: Option<octarium_logging::Logger>,
    ) -> Self {
        Self {
            profile: octarium_daemon_manager::LocalProfile::attach(socket),
            client_directory,
            logger,
        }
    }
    fn control(&self) -> Result<ClientControl, String> {
        ClientControl::connect_profile(
            self.profile.clone(),
            "octarium-ui",
            env!("CARGO_PKG_VERSION"),
        )
        .map_err(|error| error.to_string())
    }
    fn resolve_connected(
        &self,
        request_id: u64,
        context: octarium_logging::LogContext,
    ) -> Result<LocalStartupResources, String> {
        let control = self.control()?;
        let owner = crate::workspaces::Owner::remote(control.clone()).map_err(|e| e.to_string())?;
        let backend_id = owner.backend_id().clone();
        let document_path = self.client_directory.join("client-state-v4.json");
        let seed = if document_path.try_exists().map_err(|e| e.to_string())? {
            None
        } else {
            let artifact: octarium_wire::WireClientImport = control
                .client()
                .call(
                    octarium_wire::OPERATION_CLIENT_IMPORT,
                    serde_json::json!({"schema": octarium_wire::WIRE_SCHEMA_VERSION}),
                )
                .map_err(|e| e.to_string())?;
            if artifact.schema != octarium_wire::WIRE_SCHEMA_VERSION
                || artifact.backend.to_api().map_err(|e| e.to_string())? != backend_id
                || artifact.format != octarium_wire::CLIENT_IMPORT_FORMAT
                || artifact.bytes.len() > octarium_wire::MAX_CLIENT_IMPORT_BYTES
            {
                return Err("Daemon returned an incompatible client migration artifact".into());
            }
            Some(
                serde_json::from_slice::<ClientStateV4>(&artifact.bytes).map_err(|e| {
                    format!(
                        "Invalid client migration artifact; existing data was not replaced: {e}"
                    )
                })?,
            )
        };
        let registry_control = control.clone();
        let authority_control = control.clone();
        let file_control = control.clone();
        let file_backend = backend_id.clone();
        let store =
            ClientPreferenceStore::remote(document_path, backend_id.clone(), seed, move || {
                registry_control
                    .registry()
                    .map_err(|e| e.to_string())?
                    .to_api()
                    .map_err(|e| e.to_string())
            })
            .map_err(|e| e.to_string())?
            .with_removal_authority(move || {
                authority_control
                    .registry_authority()
                    .map_err(|e| e.to_string())
            })
            .with_file_identity(move |workspace, file| {
                let key = octarium_api::WorkspaceKey {
                    backend: file_backend.clone(),
                    workspace: workspace.clone(),
                };
                let observation = file_control
                    .open_workspace_key(key)
                    .map_err(|e| e.to_string())?;
                let outcome = observation
                    .files()
                    .execute(octarium_wire::WireFileOperation::Resolve {
                        path: octarium_wire::WirePath::from_path(file.as_path())
                            .map_err(|e| e.to_string())?,
                    })
                    .map_err(|e| e.to_string())?
                    .map_err(|e| format!("daemon file identity: {e:?}"))?;
                let octarium_wire::WireFileValue::Resolved { path } = outcome else {
                    return Err("unexpected daemon file identity response".into());
                };
                let path = path.to_path_buf();
                if path.is_absolute() {
                    octarium_domain::workspace::WorkspaceFileId::from_absolute_path(path)
                } else {
                    octarium_domain::workspace::WorkspaceFileId::new(path)
                }
                .map_err(|e| e.to_string())
            });
        let document = store.load_document().map_err(|e| e.to_string())?;
        let registry = owner.registry().snapshot();
        let mut projection = BackendStateV1::new(document.generation.clone(), backend_id.clone());
        projection.projects = registry
            .projects
            .into_iter()
            .map(|p| (p.id.clone(), p))
            .collect();
        projection.workspaces = registry
            .workspaces
            .into_iter()
            .map(|w| (w.id.clone(), w))
            .collect();
        let mut metadata = client_view_from_published(&PublishedGeneration {
            generation: document.generation.clone(),
            backend_state: projection,
            client_state: document.clone(),
        });
        for workspace in metadata.workspaces.values() {
            let root = workspace.project_id.as_path();
            metadata
                .snapshots
                .entry(workspace.id.clone())
                .or_insert_with(|| {
                    octarium_store::workspaces::dock::WorkspaceSnapshot::for_workspace(
                        workspace.id.clone(),
                        root,
                    )
                });
        }
        metadata.validate().map_err(|e| e.to_string())?;
        let restored = metadata
            .snapshots
            .iter()
            .map(|(id, snapshot)| {
                (
                    id.clone(),
                    crate::loader::capture::restored_saved(snapshot, &metadata),
                )
            })
            .collect();
        let mut owner = LocalWorkspaces(owner);
        let mut selected = None;
        let mut workspace_error = None;
        if let Some(workspace) = metadata.active_workspace.clone() {
            let root = metadata
                .workspaces
                .get(&workspace)
                .ok_or("Selected workspace disappeared from daemon registry")?
                .project_id
                .as_path()
                .to_path_buf();
            let key = WorkspaceKey {
                backend: backend_id.clone(),
                workspace,
            };
            let token = owner
                .0
                .acquire_workspace(key.clone())
                .map_err(|e| e.to_string())?;
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                match owner.0.poll_workspace(&token).map_err(|e| e.to_string())? {
                    WorkspaceAcquirePoll::Ready { binding, handle } => {
                        selected = Some(StartupScope {
                            workspace: key,
                            token,
                            binding,
                            handle,
                            workspace_root: root,
                            session_root: None,
                        });
                        break;
                    }
                    WorkspaceAcquirePoll::Failed(error) => {
                        workspace_error = Some(error.to_string());
                        break;
                    }
                    WorkspaceAcquirePoll::Pending if Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(2))
                    }
                    WorkspaceAcquirePoll::Pending => {
                        workspace_error = Some(
                            "Daemon workspace acquisition timed out; no operation was replayed"
                                .into(),
                        );
                        break;
                    }
                }
            }
        }
        // Filesystem authority is acquired from the exact daemon workspace
        // lane by file_factory; startup does not open a local workspace root.
        let file_service = None;
        let mut coordinator = ClientPreferenceCoordinator::new(store);
        coordinator.set_logger(self.logger.clone());
        Ok(StartupResources {
            request_id,
            metadata: self.view(
                context,
                &metadata,
                restored,
                file_service,
                document.fonts,
                document.syntax_themes,
            ),
            owner: Some(owner),
            writer: StartupWriters {
                #[cfg(feature = "legacy-test-support")]
                activated_store: None,
                metadata,
                #[cfg(feature = "legacy-test-support")]
                layout_authority: None,
                backend_id: Some(backend_id),
                legacy: None,
                activated: Some(coordinator),
            },
            drafts: DraftStore::new(self.client_directory.join("drafts")),
            selected,
            workspace_error,
            backend_error: None,
        })
    }
    fn view(
        &self,
        context: octarium_logging::LogContext,
        metadata: &UiStateV3,
        restored: std::collections::HashMap<
            octarium_domain::workspace::WorkspaceId,
            octarium_ui_app::client::RestoredWorkspace,
        >,
        file_service: Option<octarium_store::files::WorkspaceService>,
        fonts: octarium_domain::settings::fonts::FontPreferences,
        syntax: octarium_domain::settings::syntax::SyntaxThemePreferences,
    ) -> LocalStartupView {
        LocalStartupView {
            logger: self.logger.clone(),
            log_context: context,
            syntax_directory: self.client_directory.join("syntax-resources"),
            file_service,
            file_delivery: Default::default(),
            restored,
            preferences: octarium_ui_app::client::StartupPreferences {
                preferences: octarium_ui_app::client::Preferences {
                    appearance: metadata.appearance,
                    theme_preset: metadata.theme_preset,
                    locale_override: metadata.locale_override.clone(),
                },
                fonts,
                syntax,
                diagnostic: None,
                metadata_changed: false,
            },
            workspaces: octarium_ui_app::client::StartupWorkspaces {
                projects: metadata.projects.values().cloned().collect(),
                workspaces: metadata.workspaces.values().cloned().collect(),
                navigation: octarium_ui_app::client::Navigation {
                    project_order: metadata.project_order.clone(),
                    workspace_order: metadata.workspace_order.clone(),
                    active_workspace: metadata.active_workspace.clone(),
                },
            },
        }
    }
}
impl StartupPort for RemoteStartup {
    type Resources = LocalStartupResources;
    fn resolve(self, request_id: u64) -> Self::Resources {
        let context = octarium_logging::LogScope::capture()
            .map(|scope| scope.context().clone())
            .unwrap_or_default();
        match self.resolve_connected(request_id, context.clone()) {
            Ok(resources) => resources,
            Err(error) => {
                let metadata = UiStateV3::default();
                StartupResources {
                    request_id,
                    metadata: self.view(
                        context,
                        &metadata,
                        Default::default(),
                        None,
                        Default::default(),
                        Default::default(),
                    ),
                    owner: None,
                    writer: StartupWriters {
                        #[cfg(feature = "legacy-test-support")]
                        activated_store: None,
                        metadata,
                        #[cfg(feature = "legacy-test-support")]
                        layout_authority: None,
                        backend_id: None,
                        legacy: None,
                        activated: None,
                    },
                    drafts: DraftStore::new(self.client_directory.join("drafts")),
                    selected: None,
                    workspace_error: None,
                    backend_error: Some(error),
                }
            }
        }
    }
}
/// Synchronous compatibility admission still uses a real daemon receipt. An
/// admitted mutation is never replayed, including a terminal Busy outcome.
pub(super) fn register_session(
    owner: &LocalWorkspaces,
    workspace: &WorkspaceKey,
) -> Result<octarium_domain::SessionSummary, String> {
    fn settled<T: Clone>(handle: octarium_api::RequestHandle<T>) -> Result<T, String> {
        match handle
            .wait_timeout(Duration::from_secs(30))
            .map_err(|e| e.to_string())?
        {
            RequestPoll::Ready(result) => result.map_err(|e| e.to_string()),
            RequestPoll::Pending => {
                Err("Session registration outcome is uncertain; no mutation was replayed".into())
            }
        }
    }
    let backend = owner
        .0
        .workspace_handle(workspace)
        .map_err(|e| e.to_string())?;
    let created = settled(
        backend
            .command(Command::CreateSessionInitialized {
                workspace: workspace.clone(),
                initial: Default::default(),
            })
            .map_err(|e| e.to_string())?,
    )?;
    let CommandResult::SessionCreated(key) = created else {
        return Err("Unexpected session admission receipt".into());
    };
    if &key.workspace != workspace {
        return Err("Session receipt belongs to another workspace".into());
    }
    match settled(
        backend
            .query(Query::Session {
                session: key.clone(),
            })
            .map_err(|e| e.to_string())?,
    )? {
        QueryResult::Session(snapshot) if snapshot.key == key => Ok(snapshot.summary),
        _ => Err(BackendError::new(
            octarium_api::ErrorCode::Rejected,
            "Unexpected session summary receipt",
        )
        .to_string()),
    }
}
