//! The app-level immutable model the worker publishes. Feature read models
//! (sessions, files, Git) come from their owners; this module only composes
//! them with the registry, selection and connection status.
use octarium_api::{ServiceId, WorkspaceKey, snapshots::RegistrySnapshot};
use octarium_domain::workspace::ProjectId;
use octarium_i18n::message::{MessageId, UiText, UiValue};
use octarium_ui_files::{browser::FilesView, git::reader::GitView, view::FilesModel};
use octarium_ui_sessions::{
    composer::state::ComposerModel, controller::mailbox::Watermarks, row::SessionRow,
};

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct WorkspaceRow {
    pub(crate) key: WorkspaceKey,
    pub(crate) title: String,
    pub(crate) project: String,
    pub(crate) project_id: ProjectId,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ProjectRow {
    pub(crate) id: ProjectId,
    pub(crate) title: String,
}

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
    pub(crate) status: Status,
    pub(crate) error: Option<String>,
    pub(crate) connected: bool,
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
    pub(crate) history:
        std::collections::HashMap<octarium_api::SessionKey, super::runtime::history::HistoryView>,
    pub(crate) session_tabs:
        std::collections::HashMap<octarium_api::SessionKey, super::tab_activity::NativeTab>,
    /// The App submission whose CreateSession request is still open.
    pub(crate) creating: Option<u64>,
    /// The latest created session and the submission that asked for it.
    pub(crate) created: Option<(u64, octarium_api::SessionKey)>,
    /// The latest submission the worker settled: refused, created or failed.
    pub(crate) creation_settled: u64,
}

impl Model {
    pub(crate) fn connecting(request: u64) -> Self {
        Self {
            request,
            watermarks: Watermarks::default(),
            service: None,
            registry_service: None,
            registry_request: None,
            status: Status::Connecting,
            error: None,
            connected: false,
            projects: Vec::new(),
            workspaces: Vec::new(),
            selected: None,
            files: Default::default(),
            active_file: None,
            files_composing: false,
            git: Default::default(),
            sessions: Vec::new(),
            sessions_dirty: Vec::new(),
            sessions_reset: false,
            history: Default::default(),
            session_tabs: Default::default(),
            creating: None,
            created: None,
            creation_settled: 0,
        }
    }

    pub(crate) fn registry(
        &mut self,
        backend: &octarium_api::BackendId,
        registry: &RegistrySnapshot,
    ) {
        self.projects = registry
            .projects
            .iter()
            .map(|project| ProjectRow {
                id: project.id.clone(),
                title: project.display_name.clone(),
            })
            .collect();
        // Keep registry project order, including empty projects. An unlisted
        // parent still gets a group, in first-workspace order, without inventing
        // a label-based identity or hiding a registered workspace.
        for workspace in &registry.workspaces {
            if !self
                .projects
                .iter()
                .any(|project| project.id == workspace.project_id)
            {
                self.projects.push(ProjectRow {
                    id: workspace.project_id.clone(),
                    title: workspace.project_id.as_path().display().to_string(),
                });
            }
        }
        self.workspaces = registry
            .workspaces
            .iter()
            .map(|workspace| WorkspaceRow {
                key: WorkspaceKey {
                    backend: backend.clone(),
                    workspace: workspace.id.clone(),
                },
                title: workspace.name.clone(),
                project_id: workspace.project_id.clone(),
                project: registry
                    .projects
                    .iter()
                    .find(|project| project.id == workspace.project_id)
                    .map(|project| project.display_name.clone())
                    .unwrap_or_else(|| workspace.project_id.as_path().display().to_string()),
            })
            .collect();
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

#[cfg(test)]
mod tests {
    use octarium_api::BackendId;
    use octarium_domain::workspace::{ProjectMetadata, WorkspaceDefinition, WorkspaceId};

    use super::*;

    fn project(path: &str, title: &str) -> ProjectMetadata {
        ProjectMetadata {
            id: ProjectId::from_persisted_path(std::path::Path::new(path)).unwrap(),
            display_name: title.into(),
            description: None,
        }
    }

    fn workspace(id: &str, project: &ProjectMetadata) -> WorkspaceDefinition {
        WorkspaceDefinition {
            id: WorkspaceId::parse(id).unwrap(),
            project_id: project.id.clone(),
            name: id.into(),
            session_ids: Vec::new(),
        }
    }

    #[test]
    fn registry_preserves_project_identity_order_empty_groups_and_exact_workspace_keys() {
        let first = project("/tmp/nav-first", "Same label");
        let second = project("/tmp/nav-second", "Same label");
        let empty = project("/tmp/nav-empty", "Empty");
        let registry = RegistrySnapshot {
            version: None,
            workspace_naming: Default::default(),
            projects: vec![second.clone(), empty.clone(), first.clone()],
            workspaces: vec![
                workspace("first-b", &first),
                workspace("second-a", &second),
                workspace("first-a", &first),
            ],
        };
        let backend = BackendId::parse("navigation-test").unwrap();
        let mut model = Model::connecting(0);
        model.registry(&backend, &registry);
        assert!(
            model
                .projects
                .iter()
                .map(|row| &row.id)
                .eq([&second.id, &empty.id, &first.id,])
        );
        assert_eq!(model.projects[0].title, model.projects[2].title);
        for (row, original) in model.workspaces.iter().zip(&registry.workspaces) {
            assert_eq!(row.project_id, original.project_id);
            assert_eq!(row.key.backend, backend);
            assert_eq!(row.key.workspace, original.id);
            assert_eq!(row.title, original.name);
            assert_eq!(row.project, "Same label");
        }
        // Reprojection cannot select a workspace or overwrite runtime rows.
        assert!(model.selected.is_none());
        assert!(model.sessions.is_empty());
    }

    #[test]
    fn registry_keeps_unlisted_parents_after_registered_projects_in_first_occurrence_order() {
        let registered = project("/tmp/nav-registered", "Registered");
        let unlisted_b = project("/tmp/nav-unlisted-b", "Ignored metadata");
        let unlisted_a = project("/tmp/nav-unlisted-a", "Ignored metadata");
        let mut model = Model::connecting(0);
        model.registry(
            &BackendId::parse("navigation-test").unwrap(),
            &RegistrySnapshot {
                version: None,
                workspace_naming: Default::default(),
                projects: vec![registered.clone()],
                workspaces: vec![
                    workspace("b-1", &unlisted_b),
                    workspace("a-1", &unlisted_a),
                    workspace("b-2", &unlisted_b),
                ],
            },
        );
        assert!(model.projects.iter().map(|row| &row.id).eq([
            &registered.id,
            &unlisted_b.id,
            &unlisted_a.id,
        ]));
        assert_eq!(model.projects[1].title, "/tmp/nav-unlisted-b");
        assert_eq!(model.workspaces[0].project, "/tmp/nav-unlisted-b");
        assert_eq!(model.projects.len(), 3);
    }
}
