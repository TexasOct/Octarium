//! Background startup retains rollback input and the activated writer pair.
mod request_wait;
use std::{
    num::NonZeroUsize,
    time::{Duration, Instant},
};

use octarium_host::{AppServices, LocalBackendOwner};
use octarium_store::persistence::*;
use octarium_ui_app::ports::{StartupPort, StartupResources, StartupScope};

use crate::{app::persistence::LocalClientWriter, workspaces::LocalWorkspaces};

pub struct LocalStartup(pub AppServices);
fn available_session_id(
    metadata: &UiStateV3,
    occupied: &std::collections::HashSet<octarium_domain::SessionId>,
    mut allocate: impl FnMut() -> octarium_domain::SessionId,
) -> octarium_domain::SessionId {
    loop {
        let id = allocate();
        if !occupied.contains(&id) && metadata.session_owner(&id).is_none() {
            return id;
        }
    }
}
/// Memory-only one-shot resolver input; stores and policy are captured before
/// foreground publication, without constructing another persistence worker.
pub struct LocalStartupRecovery {
    logger: Option<octarium_logging::Logger>,
    metadata_store: UiMetadataStore,
    session_root_override: Option<std::path::PathBuf>,
    runtime_dependencies: octarium_host::RuntimeDependencies,
}
impl LocalStartupRecovery {
    pub fn from_services(services: &AppServices) -> Self {
        Self {
            logger: services.runtime_dependencies.logger().cloned(),
            metadata_store: services.metadata_store.clone(),
            session_root_override: services.session_root_override.clone(),
            runtime_dependencies: services.runtime_dependencies.clone(),
        }
    }
}
struct ResolverState {
    metadata_store: UiMetadataStore,
    draft_store: DraftStore,
    persistence: PersistenceCoordinator,
    session_root_override: Option<std::path::PathBuf>,
    runtime_dependencies: octarium_host::RuntimeDependencies,
}
impl octarium_ui_app::ports::StartupRecovery for LocalStartupRecovery {
    type Resources = LocalStartupResources;
    fn resolve_repaired(self, resources: Self::Resources) -> Self::Resources {
        if resources.owner.is_some()
            || octarium_host::read_adopted_split(&self.metadata_store, &resources.drafts).is_err()
        {
            if let Some(logger) = &self.logger {
                logger.emit(
                    &crate::instrumentation::RECOVERY_RESULT,
                    &resources.metadata.log_context,
                    |f| {
                        f.boolean("owner_before", resources.owner.is_some());
                        f.boolean("owner_after", resources.owner.is_some());
                        f.boolean("skipped", true);
                    },
                );
            }
            return resources;
        }
        let original_context = resources.metadata.log_context.clone();
        let StartupResources {
            request_id,
            writer,
            drafts,
            ..
        } = resources;
        let state = ResolverState {
            metadata_store: self.metadata_store,
            draft_store: drafts,
            persistence: writer.legacy.0,
            session_root_override: self.session_root_override,
            runtime_dependencies: self.runtime_dependencies,
        };
        let resolve =
            || resolve_native(state, request_id, writer.activated, writer.activated_store);
        let resources = if let Some(logger) = &self.logger {
            octarium_logging::LogScope::new(logger.clone(), original_context).run(resolve)
        } else {
            resolve()
        };
        if let Some(logger) = &self.logger {
            logger.emit(
                &crate::instrumentation::RECOVERY_RESULT,
                &resources.metadata.log_context,
                |f| {
                    f.boolean("owner_before", false);
                    f.boolean("owner_after", resources.owner.is_some());
                    f.boolean("skipped", false);
                },
            );
        }
        resources
    }
}
pub struct StartupWriters {
    activated_store: Option<(SplitStorePaths, String)>,
    pub(crate) metadata: UiStateV3,
    layout_authority: Option<(SplitStorePaths, String)>,
    backend_id: Option<octarium_api::BackendId>,
    pub legacy: LocalClientWriter,
    pub activated: Option<ClientPreferenceCoordinator>,
}
impl octarium_ui_app::persistence::PairedCloseWriters for StartupWriters {
    fn retire_until(
        self,
        executor: gpui_kit::BackgroundExecutor,
        deadline: Instant,
    ) -> std::sync::mpsc::Receiver<octarium_ui_app::persistence::CloseFlushOutcome> {
        self.retire_close_writers(executor, deadline)
    }
}
impl StartupWriters {
    /// Admit the original candidate workflow before the application inserts or
    /// opens a catalog resource. This schedules writes; it is not a disk receipt.
    pub fn register_new_session(
        &mut self,
        owner: &LocalWorkspaces,
        token: &octarium_host::WorkspaceAcquireToken,
        occupied_catalog_ids: &std::collections::HashSet<octarium_domain::SessionId>,
    ) -> Result<octarium_domain::SessionSummary, String> {
        let key = token.workspace();
        if !owner.0.workspace_tokens().contains(token)
            || self.backend_id.as_ref() != Some(&key.backend)
        {
            return Err("workspace acquisition is no longer current".into());
        }
        owner
            .0
            .workspace_handle(key)
            .map_err(|error| error.to_string())?;
        if self
            .layout_authority
            .as_ref()
            .is_none_or(|(paths, generation)| {
                generation != owner.0.generation()
                    || paths.client_state_path(generation)
                        != owner.0.paths().client_state_path(owner.0.generation())
            })
        {
            return Err("activated workspace layout owner is unavailable".into());
        }
        let root = self
            .metadata
            .snapshots
            .get(&key.workspace)
            .ok_or("workspace snapshot is unavailable")?
            .workspace_root
            .clone();
        let id = available_session_id(
            &self.metadata,
            occupied_catalog_ids,
            octarium_domain::SessionId::new_provisional,
        );
        let mut candidate = self.metadata.clone();
        candidate
            .assign_session(&key.workspace, id.clone())
            .map_err(|error| error.to_string())?;
        candidate.validate().map_err(|error| error.to_string())?;
        self.activated
            .as_mut()
            .ok_or("activated client workspace writer is unavailable")?
            .schedule_navigation(ClientNavigation {
                backend_id: key.backend.clone(),
                project_order: candidate.project_order.clone(),
                workspace_order: candidate.workspace_order.clone(),
                active_workspace: candidate.active_workspace.clone().map(|workspace| {
                    octarium_api::WorkspaceKey {
                        backend: key.backend.clone(),
                        workspace,
                    }
                }),
            })?;
        self.legacy.0.schedule(candidate.clone())?;
        self.metadata = candidate;
        Ok(octarium_domain::SessionSummary {
            id,
            session_file: None,
            workspace_root: root,
            name: None,
            name_display: None,
            first_message: None,
            last_activity: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            runtime_state: Default::default(),
            unread_activity: false,
        })
    }
    pub fn retire_close_writers(
        self,
        executor: gpui_kit::BackgroundExecutor,
        deadline: Instant,
    ) -> std::sync::mpsc::Receiver<octarium_ui_app::persistence::CloseFlushOutcome> {
        octarium_ui_app::persistence::retire_close_writers(
            executor,
            self.activated
                .map(crate::app::persistence::LocalPreferenceWriter),
            self.legacy,
            deadline,
        )
    }
    /// Transfer both original workers once, using the same absolute deadline.
    pub fn begin_finalization(
        self,
        deadline: Instant,
    ) -> (
        PersistenceFinalization,
        Option<ClientPreferenceFinalization>,
    ) {
        use octarium_ui_app::ports::ClientWriterPort;
        let legacy = self.legacy.begin_finalization(deadline);
        let activated = self
            .activated
            .map(|writer| writer.begin_finalization(deadline));
        (legacy, activated)
    }
}

pub type LocalStartupResources =
    StartupResources<LocalStartupView, LocalWorkspaces, StartupWriters, DraftStore>;
/// Owns the original resource bundle without exposing mutable inner authority.
pub struct NativeStartupResources(
    pub(crate) LocalStartupResources,
    pub(crate) Option<NativeSelectedDescriptor>,
    pub(crate) Option<octarium_host::OwnerAdmissionToken>,
);
mod navigation;
mod removal;
/// Captured identity only. Every operation revalidates against original resources.
#[derive(Clone)]
pub struct NativeSelectedDescriptor {
    workspace: octarium_api::WorkspaceKey,
    token: octarium_host::WorkspaceAcquireToken,
    root: std::path::PathBuf,
}
impl NativeStartupResources {
    pub fn selected_descriptor(&self) -> Result<Option<NativeSelectedDescriptor>, String> {
        let Some(scope) = &self.0.selected else {
            return Ok(None);
        };
        self.file_factory(&scope.workspace)?;
        Ok(Some(NativeSelectedDescriptor {
            workspace: scope.workspace.clone(),
            token: scope.token.clone(),
            root: scope.workspace_root.clone(),
        }))
    }
}
impl NativeSelectedDescriptor {
    pub fn workspace_root(&self) -> &std::path::Path {
        &self.root
    }
    pub fn workspace(&self) -> &octarium_api::WorkspaceKey {
        &self.workspace
    }
    pub(crate) fn validate(&self, resources: &NativeStartupResources) -> Result<(), String> {
        if !resources.0.selected.as_ref().is_some_and(|scope| {
            scope.workspace == self.workspace
                && scope.token == self.token
                && scope.workspace_root == self.root
        }) {
            return Err("selected descriptor disagrees with current acquisition".into());
        }
        resources.file_factory(&self.workspace)?;
        Ok(())
    }
    pub fn file_factory(
        &self,
        resources: &NativeStartupResources,
    ) -> Result<crate::files::LocalFileFactory, String> {
        self.validate(resources)?;
        resources.file_factory(&self.workspace)
    }
    pub fn directory_service(
        &self,
        resources: &NativeStartupResources,
    ) -> Result<octarium_ui_files::WorkspaceService, String> {
        self.validate(resources)?;
        resources.directory_service(&self.workspace)
    }
    pub fn terminal_factory(
        &self,
        resources: &NativeStartupResources,
        terminal: &octarium_domain::workspace::WorkspaceTerminalId,
    ) -> Result<crate::workspaces::ScopedTerminalFactory, String> {
        self.validate(resources)?;
        resources.terminal_factory(&self.workspace, terminal.clone())
    }
}
impl octarium_ui_app::client::SessionRegistration for NativeStartupResources {
    fn adopt_registered_session(
        &mut self,
        workspace: &octarium_api::WorkspaceKey,
        summary: &octarium_domain::SessionSummary,
    ) -> Result<(), String> {
        let scope = self
            .0
            .selected
            .as_ref()
            .ok_or("No selected workspace acquisition")?;
        if &scope.workspace != workspace || scope.workspace_root != summary.workspace_root {
            return Err("Session admission scope changed".into());
        }
        let mut candidate = self.0.writer.metadata.clone();
        match candidate.session_owner(&summary.id) {
            Some(owner) if owner != &workspace.workspace => {
                return Err("Session belongs to another workspace".into());
            }
            Some(_) => {}
            None => candidate
                .assign_session(&workspace.workspace, summary.id.clone())
                .map_err(|error| error.to_string())?,
        }
        candidate.validate().map_err(|error| error.to_string())?;
        self.0.writer.legacy.0.schedule(candidate.clone())?;
        self.0.writer.metadata = candidate;
        Ok(())
    }
    fn begin_register_new_session(
        &mut self,
        workspace: &octarium_api::WorkspaceKey,
        _occupied: &[octarium_domain::SessionId],
        initial: Option<octarium_api::commands::SessionInitialState>,
    ) -> Result<octarium_ui_app::client::SessionRegistrationRead, String> {
        let scope = self
            .0
            .selected
            .as_ref()
            .ok_or("No selected workspace acquisition")?;
        if &scope.workspace != workspace {
            return Err("workspace acquisition is no longer current".into());
        }
        let owner = self
            .0
            .owner
            .as_ref()
            .ok_or("Backend owner is unavailable")?;
        let backend = owner
            .0
            .workspace_handle(workspace)
            .map_err(|error| error.to_string())?;
        let workspace = workspace.clone();
        let service = backend.identity();
        let command = octarium_api::Command::CreateSessionInitialized {
            workspace: workspace.clone(),
            initial: initial.unwrap_or_default(),
        };
        Ok(Box::pin(async move {
            let handle = backend
                .command(command)
                .map_err(|error| error.to_string())?;
            if handle.id().service != service {
                return Err("Session registration receipt belongs to another service".into());
            }
            let octarium_api::RequestPoll::Ready(result) = handle
                .wait_timeout(std::time::Duration::from_secs(30))
                .map_err(|error| error.to_string())?
            else {
                return Err("Session registration outcome is uncertain; no tab was opened".into());
            };
            let octarium_api::CommandResult::SessionCreated(session) =
                result.map_err(|error| error.to_string())?
            else {
                return Err("Unexpected session registration receipt".into());
            };
            if session.workspace != workspace {
                return Err("Session registration belongs to another workspace".into());
            }
            let query = backend
                .query(octarium_api::Query::Session {
                    session: session.clone(),
                })
                .map_err(|error| error.to_string())?;
            let octarium_api::RequestPoll::Ready(result) = query
                .wait_timeout(std::time::Duration::from_secs(30))
                .map_err(|error| error.to_string())?
            else {
                return Err("Session summary read timed out".into());
            };
            match result.map_err(|error| error.to_string())? {
                octarium_api::QueryResult::Session(snapshot) if snapshot.key == session => {
                    Ok(snapshot.summary)
                }
                _ => Err("Unexpected session summary receipt".into()),
            }
        }))
    }
    fn register_new_session(
        &mut self,
        workspace: &octarium_api::WorkspaceKey,
        occupied: &[octarium_domain::SessionId],
    ) -> Result<octarium_domain::SessionSummary, String> {
        NativeStartupResources::register_new_session(self, workspace, occupied)
    }
}
impl NativeStartupResources {
    pub fn new(resources: LocalStartupResources) -> Self {
        let mut native = Self(resources, None, None);
        match native.selected_descriptor() {
            Ok(descriptor) => native.1 = descriptor,
            Err(error) => native.0.metadata.preferences.diagnostic = Some(error),
        }
        native
    }
    pub fn into_resources(self) -> LocalStartupResources {
        self.0
    }
    pub fn register_new_session(
        &mut self,
        workspace: &octarium_api::WorkspaceKey,
        occupied: &[octarium_domain::SessionId],
    ) -> Result<octarium_domain::SessionSummary, String> {
        let scope = self
            .0
            .selected
            .as_ref()
            .ok_or("No selected workspace acquisition")?;
        if &scope.workspace != workspace {
            return Err("workspace acquisition is no longer current".into());
        }
        let owner = self
            .0
            .owner
            .as_ref()
            .ok_or("Backend owner is unavailable")?;
        self.0
            .writer
            .register_new_session(owner, &scope.token, &occupied.iter().cloned().collect())
    }
    pub fn workspace_root(&self) -> Option<&std::path::Path> {
        self.0
            .selected
            .as_ref()
            .map(|scope| scope.workspace_root.as_path())
    }
}
pub struct LocalStartupView {
    pub(crate) logger: Option<octarium_logging::Logger>,
    pub(crate) log_context: octarium_logging::LogContext,
    syntax_directory: std::path::PathBuf,
    pub(crate) file_service: Option<octarium_store::files::WorkspaceService>,
    pub(crate) file_delivery: crate::files::drafts::delivery::DraftDelivery,
    restored: std::collections::HashMap<
        octarium_domain::workspace::WorkspaceId,
        octarium_ui_app::client::RestoredWorkspace,
    >,
    preferences: octarium_ui_app::client::StartupPreferences,
    workspaces: octarium_ui_app::client::StartupWorkspaces,
}
impl octarium_ui_app::client::StartupView for LocalStartupView {
    fn syntax_resource_directory(&self) -> Option<std::path::PathBuf> {
        Some(self.syntax_directory.clone())
    }
    fn restored_workspace(
        &self,
        workspace: &octarium_domain::workspace::WorkspaceId,
    ) -> Option<&octarium_ui_app::client::RestoredWorkspace> {
        self.restored.get(workspace)
    }
    fn preferences(&self) -> &octarium_ui_app::client::StartupPreferences {
        &self.preferences
    }
    fn workspaces(&self) -> &octarium_ui_app::client::StartupWorkspaces {
        &self.workspaces
    }
}

impl octarium_ui_app::client::ClientWriteEvents for StartupWriters {
    fn drain_client_events(&mut self) -> Vec<octarium_ui_app::client::ClientWriteEvent> {
        use octarium_ui_app::client::ClientWriteEvent;
        let mut events = Vec::new();
        if let Some(writer) = &self.activated {
            while let Some(event) = writer.try_recv() {
                events.push(match event {
                    PersistenceEvent::Persisted { revision, .. } => {
                        ClientWriteEvent::Persisted { revision }
                    }
                    PersistenceEvent::Failed {
                        revision, error, ..
                    } => ClientWriteEvent::Failed { revision, error },
                });
            }
        }
        events
    }
}
impl StartupPort for LocalStartup {
    type Resources = LocalStartupResources;
    fn resolve(self, request_id: u64) -> Self::Resources {
        let services = self.0;
        resolve_native(
            ResolverState {
                metadata_store: services.metadata_store,
                draft_store: services.draft_store,
                persistence: services.persistence,
                session_root_override: services.session_root_override,
                runtime_dependencies: services.runtime_dependencies,
            },
            request_id,
            None,
            None,
        )
    }
}
fn resolve_native(
    services: ResolverState,
    request_id: u64,
    retained_activated: Option<ClientPreferenceCoordinator>,
    retained_store: Option<(SplitStorePaths, String)>,
) -> LocalStartupResources {
    let logger = services.runtime_dependencies.logger().cloned();
    let log_context = octarium_logging::LogScope::capture()
        .map(|scope| scope.context().clone())
        .unwrap_or_default();
    let syntax_directory = paths_for_metadata_store(&services.metadata_store)
        .root()
        .join("syntax-resources");
    let activated = octarium_host::activate_for_desktop_with_logger(
        &services.metadata_store,
        &services.draft_store,
        logger.as_ref(),
    );
    let mut backend_error = activated.as_ref().err().map(ToString::to_string);
    let startup_fonts = activated
        .as_ref()
        .map(|adopted| adopted.published.client_state.fonts.clone())
        .unwrap_or_default();
    let startup_syntax = activated
        .as_ref()
        .map(|adopted| adopted.published.client_state.syntax_themes.clone())
        .unwrap_or_default();
    let restore = |workset: &octarium_domain::workspace::WorkspaceDefinition,
                   project: &octarium_domain::workspace::ProjectMetadata| {
        octarium_store::files::WorkspaceService::for_workspace(
            project.id.as_path(),
            workset.id.clone(),
        )
    };
    let restored = match &activated {
        Ok(adopted) => services.metadata_store.load_workspace_from(
            client_view_from_published(&adopted.published),
            false,
            None,
            restore,
        ),
        Err(_) => services.metadata_store.load_workspace_with(restore),
    };
    let mut workspace_error = None;
    let mut file_service = None;
    let root = match restored.selected {
        SelectedWorkspaceRestore::Restored { resolver, .. } => {
            let root = resolver.root().to_path_buf();
            file_service = Some(resolver);
            Some(root)
        }
        SelectedWorkspaceRestore::Unavailable {
            workspace_id,
            error,
        } => {
            workspace_error = Some(format!("Workspace {workspace_id} is unavailable: {error}"));
            None
        }
        SelectedWorkspaceRestore::ResolverMismatch {
            selected_workspace,
            resolver_workspace,
        } => {
            workspace_error = Some(format!(
                "Workspace {selected_workspace} was not restored because the available service belongs to {resolver_workspace}"
            ));
            None
        }
        _ => None,
    };
    let restored_readback = root
        .as_ref()
        .and(restored.load.metadata.active_workspace.as_ref())
        .and_then(|id| restored.load.metadata.snapshots.get(id))
        .map(|snapshot| {
            (
                snapshot.workspace_id.clone(),
                crate::loader::capture::restored_saved(snapshot, &restored.load.metadata),
            )
        })
        .into_iter()
        .collect();
    let writer_authority = retained_store.or_else(|| {
        activated.as_ref().ok().map(|adopted| {
            (
                paths_for_metadata_store(&services.metadata_store),
                adopted.generation.clone(),
            )
        })
    });
    let mut writer = StartupWriters {
        activated_store: writer_authority.clone(),
        metadata: restored.load.metadata.clone(),
        layout_authority: None,
        backend_id: None,
        legacy: LocalClientWriter(services.persistence),
        activated: retained_activated.or_else(|| {
            activated.as_ref().ok().map(|adopted| {
                ClientPreferenceCoordinator::new(ClientPreferenceStore::new(
                    paths_for_metadata_store(&services.metadata_store),
                    &adopted.generation,
                ))
            })
        }),
    };
    writer.legacy.0.set_logger(logger.clone());
    if let Some(activated) = &mut writer.activated {
        activated.set_logger(logger.clone());
    }
    let mut owner = activated.ok().and_then(|_| {
        match LocalBackendOwner::open(
            &services.metadata_store,
            &services.draft_store,
            services.session_root_override.clone(),
            services.runtime_dependencies,
            NonZeroUsize::new(64).unwrap(),
        ) {
            Ok(owner) => Some(LocalWorkspaces(owner)),
            Err(error) => {
                backend_error = Some(error.to_string());
                None
            }
        }
    });
    let mut selected = None;
    if let (Some(activated), Some(owner)) = (&mut writer.activated, &owner) {
        activated.set_snapshot_registry(owner.0.registry());
    }
    writer.backend_id = owner.as_ref().map(|owner| owner.0.backend_id().clone());
    writer.layout_authority = owner.as_ref().and_then(|owner| {
        writer_authority.filter(|(paths, generation)| {
            generation == owner.0.generation()
                && paths.client_state_path(generation)
                    == owner.0.paths().client_state_path(owner.0.generation())
        })
    });
    if let (Some(owner), Some(root), Some(workspace)) = (
        &mut owner,
        root,
        restored.load.metadata.active_workspace.clone(),
    ) {
        let workspace = octarium_api::WorkspaceKey {
            backend: owner.0.backend_id().clone(),
            workspace,
        };
        let result = owner
            .0
            .acquire_workspace(workspace.clone())
            .and_then(|token| {
                let deadline = Instant::now() + Duration::from_secs(5);
                loop {
                    match owner.0.poll_workspace(&token)? {
                        octarium_host::WorkspaceAcquirePoll::Ready { binding, handle } => {
                            break Ok((token, binding, handle));
                        }
                        octarium_host::WorkspaceAcquirePoll::Failed(error) => {
                            break Err(error);
                        }
                        _ if Instant::now() >= deadline => {
                            break Err(octarium_api::BackendError::new(
                                octarium_api::ErrorCode::DeadlineExceeded,
                                "workspace acquisition timed out",
                            ));
                        }
                        _ => std::thread::sleep(Duration::from_millis(2)),
                    }
                }
            });
        match result {
            Ok((token, binding, handle)) => match owner.0.session_storage_root(&root) {
                Ok(session_root) => {
                    selected = Some(StartupScope {
                        workspace,
                        token,
                        binding,
                        handle,
                        workspace_root: root,
                        session_root,
                    })
                }
                Err(error) => backend_error = Some(error.to_string()),
            },
            Err(error) => backend_error = Some(error.to_string()),
        }
    }
    if let Some(logger) = &logger {
        logger.emit(
            &crate::instrumentation::STARTUP_RESOLVED,
            &log_context,
            |f| {
                f.boolean("owner_present", owner.is_some());
                f.boolean("selection_present", selected.is_some());
                f.boolean(
                    "error_present",
                    backend_error.is_some() || workspace_error.is_some(),
                );
                f.unsigned(
                    "project_count",
                    restored.load.metadata.projects.len() as u64,
                );
                f.unsigned(
                    "workspace_count",
                    restored.load.metadata.workspaces.len() as u64,
                );
                f.boolean("metadata_changed", restored.load.metadata_changed);
            },
        );
    }
    StartupResources {
        request_id,
        metadata: LocalStartupView {
            logger: logger.clone(),
            log_context: log_context.clone(),
            syntax_directory,
            file_service: file_service.map(|service| service.with_logger(logger.clone())),
            file_delivery: Default::default(),
            restored: restored_readback,
            preferences: octarium_ui_app::client::StartupPreferences {
                preferences: octarium_ui_app::client::Preferences {
                    appearance: restored.load.metadata.appearance,
                    theme_preset: restored.load.metadata.theme_preset,
                    locale_override: restored.load.metadata.locale_override.clone(),
                },
                fonts: startup_fonts,
                syntax: startup_syntax,
                diagnostic: restored
                    .load
                    .diagnostic
                    .as_ref()
                    .map(|diagnostic| diagnostic.message.clone()),
                metadata_changed: restored.load.metadata_changed,
            },
            workspaces: octarium_ui_app::client::StartupWorkspaces {
                projects: restored.load.metadata.projects.values().cloned().collect(),
                workspaces: restored
                    .load
                    .metadata
                    .workspaces
                    .values()
                    .cloned()
                    .collect(),
                navigation: octarium_ui_app::client::Navigation {
                    project_order: restored.load.metadata.project_order.clone(),
                    workspace_order: restored.load.metadata.workspace_order.clone(),
                    active_workspace: restored.load.metadata.active_workspace.clone(),
                },
            },
        },
        owner,
        writer,
        drafts: services.draft_store,
        selected,
        workspace_error,
        backend_error,
    }
}

impl octarium_ui_app::client::WorkspaceCaptureWriter for StartupWriters {
    fn schedule_workspace_capture(
        &mut self,
        capture: octarium_ui_app::client::WorkspaceCapture,
    ) -> Result<u64, String> {
        if self.layout_authority.is_none() || self.backend_id.is_none() {
            return Err("activated workspace layout owner is unavailable".into());
        }
        let snapshot = crate::loader::capture::capture(&self.metadata, capture)?;
        let owned = self
            .metadata
            .workspaces
            .get(&snapshot.workspace_id)
            .ok_or("workspace snapshot has no registered owner")?
            .session_ids
            .clone();
        let mut candidate = self.metadata.clone();
        candidate
            .update_snapshot(snapshot.clone())
            .map_err(|error| error.to_string())?;
        candidate.validate().map_err(|error| error.to_string())?;
        let revision = self
            .activated
            .as_mut()
            .ok_or("activated client workspace writer is unavailable")?
            .schedule_workspace_snapshot(snapshot, owned)?;
        self.metadata = candidate;
        Ok(revision)
    }
}

impl octarium_ui_app::client::ClientPreferencesWriter for StartupWriters {
    fn schedule_preferences(
        &mut self,
        preferences: octarium_ui_app::client::Preferences,
    ) -> Result<u64, String> {
        self.activated
            .as_mut()
            .ok_or("Client preference writer is unavailable")?
            .schedule(ClientPreferences::new(
                preferences.appearance,
                preferences.theme_preset,
                preferences.locale_override,
            ))
    }
    fn schedule_fonts(
        &mut self,
        fonts: octarium_domain::settings::fonts::FontPreferences,
    ) -> Result<u64, String> {
        self.activated
            .as_mut()
            .ok_or("Activated font writer is unavailable")?
            .schedule_fonts(fonts)
    }
    fn schedule_syntax_theme(
        &mut self,
        patch: octarium_domain::settings::syntax::SyntaxThemePatch,
    ) -> Result<u64, String> {
        self.activated
            .as_mut()
            .ok_or("Client preference writer is unavailable")?
            .schedule_syntax_theme(patch)
    }
    fn schedule_navigation(
        &mut self,
        navigation: octarium_ui_app::client::Navigation,
    ) -> Result<u64, String> {
        let backend_id = self
            .backend_id
            .clone()
            .ok_or("Backend owner is unavailable")?;
        let mut candidate = self.metadata.clone();
        candidate.project_order = navigation.project_order.clone();
        candidate.workspace_order = navigation.workspace_order.clone();
        candidate
            .select_workspace(navigation.active_workspace.clone())
            .map_err(|e| e.to_string())?;
        let revision = self
            .activated
            .as_mut()
            .ok_or("Client preference writer is unavailable")?
            .schedule_navigation(ClientNavigation {
                active_workspace: navigation.active_workspace.map(|workspace| {
                    octarium_api::WorkspaceKey {
                        backend: backend_id.clone(),
                        workspace,
                    }
                }),
                backend_id,
                project_order: navigation.project_order,
                workspace_order: navigation.workspace_order,
            })?;
        self.legacy.0.schedule(candidate.clone())?;
        self.metadata = candidate;
        Ok(revision)
    }
}

#[cfg(test)]
mod tests;
