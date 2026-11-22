//! Window view model: an accepted worker publication plus local presentation.
//! Local navigation, editor state and errors do not mutate worker facts.
use octarium_api::{ServiceId, WorkspaceKey};
use octarium_i18n::message::{MessageId, UiText, UiValue};
use octarium_ui_files::{browser::FilesView, git::reader::GitView, view::FilesModel};
use octarium_ui_sessions::{
    composer::state::ComposerModel, controller::mailbox::Watermarks, row::SessionRow,
};

// Registry row contract for the existing draft and sidebar views.
pub(in crate::nsh) use crate::runtime::snapshot::{ProjectRow, WorkspaceRow};
use crate::runtime::{
    session::history::HistoryView,
    snapshot::{NativeTab, Snapshot, Status as ObservedStatus},
};

/// The connection fact the sidebar footer states. The UI renders it in the
/// current locale; the session count is read live from the model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Connecting,
    WorkerUnavailable,
    NoWorkspaces,
    SelectWorkspace,
    OpeningWorkspace,
    Observing,
    ObservationUnavailable,
    ProjectAdded(String),
}

impl Status {
    pub(crate) fn text(&self, sessions: usize) -> UiText {
        match self {
            Self::Connecting => UiText::message(MessageId::StatusConnecting),
            Self::WorkerUnavailable => UiText::message(MessageId::StatusWorkerUnavailable),
            Self::NoWorkspaces => UiText::message(MessageId::StatusNoWorkspaces),
            Self::SelectWorkspace => UiText::message(MessageId::StatusSelectWorkspace),
            Self::OpeningWorkspace => UiText::message(MessageId::StatusOpeningWorkspace),
            Self::Observing => UiText::message(MessageId::StatusObserving).with_arg(
                "count",
                UiValue::Unsigned(u64::try_from(sessions).unwrap_or(u64::MAX)),
            ),
            Self::ObservationUnavailable => {
                UiText::message(MessageId::StatusObservationUnavailable)
            }
            Self::ProjectAdded(name) => UiText::message(MessageId::StatusProjectAdded)
                .with_arg("name", UiValue::Text(name.clone())),
        }
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct Model {
    pub(crate) request: u64,
    /// Processing watermarks of the composer's submissions, from the session
    /// inbox. Processing, never success.
    pub(crate) watermarks: Watermarks,
    pub(crate) service: Option<octarium_api::ServiceId>,
    /// Control bootstrap authority for registry navigation, not observation IO.
    pub(crate) registry_service: Option<octarium_api::ServiceId>,
    pub(crate) registry_request: Option<u64>,
    pub(crate) member_activity: std::sync::Arc<
        std::collections::HashMap<WorkspaceKey, octarium_api::observe::summary::WorkspaceActivity>,
    >,
    pub(crate) registry_version: Option<octarium_api::snapshots::RegistryVersion>,
    pub(crate) archive: crate::runtime::archive::ArchiveView,
    pub(crate) status: Status,
    pub(crate) error: Option<String>,
    pub(crate) connected: bool,
    /// Last admitted handshake metadata; never grants connection authority.
    pub(crate) server_hostname: Option<String>,
    pub(crate) projects: Vec<ProjectRow>,
    pub(crate) workspaces: Vec<WorkspaceRow>,
    pub(crate) selected: Option<WorkspaceKey>,
    pub(crate) files: FilesView,
    pub(crate) active_file: Option<octarium_domain::workspace::WorkspaceFileId>,
    pub(crate) files_composing: bool,
    pub(crate) git: GitView,
    pub(crate) sessions: Vec<SessionRow>,
    /// Native session facts changed since the last publication. Only these
    /// rows rebuild their row and tab views; unchanged rows share their Arc.
    pub(crate) sessions_dirty: Vec<octarium_api::SessionKey>,
    /// The whole session scope was replaced (service or workspace), so every
    /// retained row and tab is stale regardless of its revision.
    pub(crate) sessions_reset: bool,
    pub(crate) history: std::collections::HashMap<octarium_api::SessionKey, HistoryView>,
    pub(crate) viewport_previews: crate::runtime::viewport_cache::Previews,
    pub(crate) viewport_handoffs: crate::runtime::viewport_cache::Handoffs,
    pub(crate) session_tabs: std::collections::HashMap<octarium_api::SessionKey, NativeTab>,
    /// The App submission whose CreateSession request is still open.
    pub(crate) creating: Option<u64>,
    /// The latest created session and the submission that asked for it.
    pub(crate) created: Option<(u64, octarium_api::SessionKey)>,
    /// The latest submission the worker settled: refused, created or failed.
    pub(crate) creation_settled: u64,
}

impl Model {
    pub(crate) fn observed_scope(&self) -> Option<(&ServiceId, &WorkspaceKey)> {
        self.service
            .as_ref()
            .zip(self.selected.as_ref())
            .filter(|_| self.connected)
    }

    /// Whether this projection still belongs to the captured workspace registry.
    pub(crate) fn matches_registry(&self, request: u64, service: &ServiceId) -> bool {
        self.connected
            && self.request == request
            && self.registry_request == Some(request)
            && self.registry_service.as_ref() == Some(service)
    }

    pub(crate) fn connecting(request: u64) -> Self {
        Snapshot::connecting(request).into()
    }
}

impl From<Snapshot> for Model {
    fn from(snapshot: Snapshot) -> Self {
        let Snapshot {
            request,
            watermarks,
            service,
            registry_service,
            registry_request,
            member_activity,
            registry_version,
            archive,
            status,
            error,
            connected,
            server_hostname,
            projects,
            workspaces,
            selected,
            files,
            git,
            sessions,
            sessions_dirty,
            sessions_reset,
            history,
            viewport_previews,
            viewport_handoffs,
            session_tabs,
            creating,
            created,
            creation_settled,
            ..
        } = snapshot;
        Self {
            request,
            watermarks,
            service,
            registry_service,
            registry_request,
            member_activity,
            registry_version,
            archive,
            status: status.into(),
            error,
            connected,
            server_hostname,
            projects,
            workspaces,
            selected,
            files,
            git,
            sessions,
            sessions_dirty,
            sessions_reset,
            history,
            viewport_previews,
            viewport_handoffs,
            session_tabs,
            creating,
            created,
            creation_settled,
            active_file: None,
            files_composing: false,
        }
    }
}

impl From<ObservedStatus> for Status {
    fn from(status: ObservedStatus) -> Self {
        match status {
            ObservedStatus::Connecting => Self::Connecting,
            ObservedStatus::NoWorkspaces => Self::NoWorkspaces,
            ObservedStatus::SelectWorkspace => Self::SelectWorkspace,
            ObservedStatus::OpeningWorkspace => Self::OpeningWorkspace,
            ObservedStatus::Observing => Self::Observing,
            ObservedStatus::ObservationUnavailable => Self::ObservationUnavailable,
            ObservedStatus::ProjectAdded(name) => Self::ProjectAdded(name),
        }
    }
}

/// The composer reads the same published model the app does.
impl ComposerModel for Model {
    fn request(&self) -> u64 {
        self.request
    }

    fn connected(&self) -> bool {
        self.connected
    }

    fn workspace(&self) -> Option<&WorkspaceKey> {
        self.selected.as_ref()
    }

    fn service(&self) -> Option<&ServiceId> {
        self.service.as_ref()
    }

    fn sessions(&self) -> &[SessionRow] {
        &self.sessions
    }

    fn permission_submission(&self) -> u64 {
        self.watermarks.permission
    }

    fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn set_error(&mut self, error: String) {
        self.error = Some(error);
    }
}

/// The Files panes read the same published model the app does.
impl FilesModel for Model {
    fn active_file(&self) -> Option<&octarium_domain::workspace::WorkspaceFileId> {
        self.active_file.as_ref()
    }
    fn files_composing(&self) -> bool {
        self.files_composing
    }
    fn request(&self) -> u64 {
        self.request
    }

    fn connected(&self) -> bool {
        self.connected
    }

    fn selected(&self) -> Option<&WorkspaceKey> {
        self.selected.as_ref()
    }

    fn files(&self) -> &FilesView {
        &self.files
    }

    fn git(&self) -> &GitView {
        &self.git
    }
}
