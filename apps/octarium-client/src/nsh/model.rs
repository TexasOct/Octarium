use std::sync::Arc;

use octarium_api::{
    SessionKey, WorkspaceKey,
    snapshots::{RegistrySnapshot, SessionSnapshot},
};
use octarium_domain::workspace::ProjectId;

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

#[derive(Clone, PartialEq)]
pub(crate) struct SessionRow {
    pub(crate) key: SessionKey,
    pub(crate) title: String,
    pub(crate) state: String,
    pub(crate) revision: u64,
    pub(crate) generation: Option<u64>,
    pub(crate) incarnation: Option<u64>,
    pub(crate) transcript: Arc<Vec<super::controller::session::transcript::TranscriptRow>>,
    pub(crate) composer: super::controller::draft::composer::ComposerView,
    pub(crate) completion: super::controller::completion::CompletionView,
    pub(crate) agent: super::controller::agent::picker::AgentView,
    pub(crate) session_settings: super::controller::agent::settings::SettingsView,
    pub(crate) subagents: super::controller::session::subagents::SubagentsView,
    pub(crate) stop: super::controller::queue::control::StopView,
    pub(crate) recovery_status: String,
    pub(crate) permissions: Vec<super::controller::permissions::PermissionView>,
    pub(crate) permission_timeout: Option<String>,
}

impl SessionRow {
    pub(crate) fn from_snapshot(
        snapshot: &SessionSnapshot,
        transcript: Arc<Vec<super::controller::session::transcript::TranscriptRow>>,
    ) -> Self {
        Self {
            key: snapshot.key.clone(),
            title: snapshot
                .summary
                .display_name_or("Untitled session")
                .to_owned(),
            state: snapshot.runtime.label().to_owned(),
            revision: snapshot.revision,
            generation: snapshot.generation,
            incarnation: snapshot.opening.as_ref().map(|opening| opening.incarnation),
            transcript,
            composer: super::controller::draft::composer::ComposerView::default(),
            completion: super::controller::completion::CompletionView::default(),
            agent: super::controller::agent::picker::AgentView::default(),
            session_settings: Default::default(),
            subagents: super::controller::session::subagents::project(snapshot),
            stop: super::controller::queue::control::StopView::default(),
            recovery_status: String::new(),
            permissions: Vec::new(),
            permission_timeout: snapshot.permission_timeout.as_ref().map(
                |(generation, request)| {
                    format!("Permission request {request} expired in generation {generation}.")
                },
            ),
        }
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct Model {
    pub(crate) request: u64,
    pub(crate) submission: u64,
    pub(crate) permission_submission: u64,
    pub(crate) stop_submission: u64,
    pub(crate) agent_submission: u64,
    pub(crate) settings_submission: u64,
    pub(crate) service: Option<octarium_api::ServiceId>,
    /// Control bootstrap authority for registry navigation, not observation IO.
    pub(crate) registry_service: Option<octarium_api::ServiceId>,
    pub(crate) registry_request: Option<u64>,
    pub(crate) status: String,
    pub(crate) error: Option<String>,
    pub(crate) connected: bool,
    pub(crate) projects: Vec<ProjectRow>,
    pub(crate) workspaces: Vec<WorkspaceRow>,
    pub(crate) selected: Option<WorkspaceKey>,
    pub(crate) files: super::controller::files::FilesView,
    pub(crate) git: super::controller::git::GitView,
    pub(crate) sessions: Vec<SessionRow>,
}

impl Model {
    pub(crate) fn connecting(request: u64) -> Self {
        Self {
            request,
            submission: 0,
            permission_submission: 0,
            stop_submission: 0,
            agent_submission: 0,
            settings_submission: 0,
            service: None,
            registry_service: None,
            registry_request: None,
            status: "Connecting to daemon…".into(),
            error: None,
            connected: false,
            projects: Vec::new(),
            workspaces: Vec::new(),
            selected: None,
            files: Default::default(),
            git: Default::default(),
            sessions: Vec::new(),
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
