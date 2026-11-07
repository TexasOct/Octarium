//! Background startup retains rollback input and the activated writer pair.
mod remote;
mod request_wait;
pub use remote::RemoteStartup;
#[cfg(feature = "legacy-test-support")]
mod legacy;
use std::time::{Duration, Instant};

#[cfg(all(test, feature = "legacy-test-support"))]
use legacy::available_session_id;
#[cfg(feature = "legacy-test-support")]
pub use legacy::{LocalStartup, LocalStartupRecovery};
use octarium_store::persistence::*;
use octarium_ui_app::ports::{StartupResources, StartupScope};

use crate::{app::persistence::LocalClientWriter, workspaces::LocalWorkspaces};

pub struct StartupWriters {
    #[cfg(feature = "legacy-test-support")]
    activated_store: Option<(SplitStorePaths, String)>,
    pub(crate) metadata: UiStateV3,
    #[cfg(feature = "legacy-test-support")]
    layout_authority: Option<(SplitStorePaths, String)>,
    backend_id: Option<octarium_api::BackendId>,
    pub legacy: Option<LocalClientWriter>,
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
        token: &crate::workspaces::WorkspaceAcquireToken,
        _occupied_catalog_ids: &std::collections::HashSet<octarium_domain::SessionId>,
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
        if owner.0.remote_client().is_some() {
            return remote::register_session(owner, key);
        }
        #[cfg(not(feature = "legacy-test-support"))]
        return Err("daemon workspace observation is unavailable".into());
        #[cfg(feature = "legacy-test-support")]
        self.register_local_session(owner, token, _occupied_catalog_ids)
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
            crate::app::persistence::OptionalMetadataWriter(self.legacy),
            deadline,
        )
    }
    /// Transfer both original workers once, using the same absolute deadline.
    pub fn begin_finalization(
        self,
        deadline: Instant,
    ) -> (
        Option<PersistenceFinalization>,
        Option<ClientPreferenceFinalization>,
    ) {
        use octarium_ui_app::ports::ClientWriterPort;
        let legacy = self
            .legacy
            .map(|writer| writer.begin_finalization(deadline));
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
    pub(crate) Option<crate::workspaces::OwnerAdmissionToken>,
);
mod navigation;
mod removal;
/// Captured identity only. Every operation revalidates against original resources.
#[derive(Clone)]
pub struct NativeSelectedDescriptor {
    workspace: octarium_api::WorkspaceKey,
    token: crate::workspaces::WorkspaceAcquireToken,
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
        if let Some(legacy) = &mut self.0.writer.legacy {
            legacy.0.schedule(candidate.clone())?;
        }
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
impl octarium_ui_app::client::WorkspaceCaptureWriter for StartupWriters {
    fn schedule_workspace_capture(
        &mut self,
        capture: octarium_ui_app::client::WorkspaceCapture,
    ) -> Result<u64, String> {
        if self.backend_id.is_none() || self.activated.is_none() {
            return Err("activated workspace layout owner is unavailable".into());
        }
        #[cfg(feature = "legacy-test-support")]
        if self.legacy.is_some() && self.layout_authority.is_none() {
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
        if let Some(legacy) = &mut self.legacy {
            legacy.0.schedule(candidate.clone())?;
        }
        self.metadata = candidate;
        Ok(revision)
    }
}

#[cfg(all(test, feature = "legacy-test-support"))]
mod tests;
